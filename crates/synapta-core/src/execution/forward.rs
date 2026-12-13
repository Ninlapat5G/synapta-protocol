//! Hands a job to a program on this machine over HTTP, for `[[capabilities]] forward = {...}`.
//! The program (for SynaptaOS, its node) does the work and decides what a caller may do; this
//! node only carries the job. Only loopback `http://` URLs are accepted, so a forwarded job can
//! never leave the machine from here.
//!
//! The request is `POST <url>` with `{"job_id", "caller", "capability", "input"}` and, when the
//! config names one, `Authorization: Bearer <token>`. A 2xx answer's JSON body is the job's
//! output; any other answer fails the job with the body's `error` text.

use std::net::SocketAddr;

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use super::{CapabilitySpec, Executor, JobContext};
use crate::config::ForwardConfig;
use crate::error::{ErrorBody, ErrorCode};
use crate::BoxFuture;

/// Job outputs are small JSON; a larger answer is refused rather than buffered.
const MAX_ANSWER_BYTES: u64 = 4 * 1024 * 1024;

pub struct Forward {
    name: String,
    description: String,
    target: Target,
    token: Option<String>,
}

impl Forward {
    /// Reads the token from the environment now, so a missing one stops the node at start
    /// instead of failing every job later.
    pub fn new(name: &str, config: &ForwardConfig) -> Result<Self, String> {
        let target = Target::parse(&config.url).map_err(|e| format!("capability {name:?}: {e}"))?;
        let token = match &config.token_env {
            Some(var) => Some(
                std::env::var(var)
                    .map_err(|_| format!("capability {name:?}: environment variable {var} is not set"))?,
            ),
            None => None,
        };
        let description = if config.description.is_empty() {
            format!("Runs on this machine's {} program.", target.addr)
        } else {
            config.description.clone()
        };
        Ok(Self {
            name: name.to_string(),
            description,
            target,
            token,
        })
    }
}

impl Executor for Forward {
    fn spec(&self) -> CapabilitySpec {
        CapabilitySpec {
            name: self.name.clone().into(),
            description: self.description.clone().into(),
            input_schema: json!({"type": "object", "description": "Passed to the program as it is."}),
            output_schema: json!({"type": "object", "description": "The program's answer."}),
        }
    }

    fn execute(&self, ctx: JobContext, input: Value) -> BoxFuture<'static, Result<Value, ErrorBody>> {
        let body = json!({
            "job_id": ctx.job_id,
            "caller": ctx.caller,
            "capability": self.name,
            "input": input,
        })
        .to_string();
        let target = self.target.clone();
        let token = self.token.clone();
        Box::pin(async move {
            tokio::select! {
                _ = ctx.cancel.cancelled() => Err(ErrorBody::new(ErrorCode::Cancelled, "job cancelled")),
                answer = post(&target, token.as_deref(), &body) => answer,
            }
        })
    }
}

/// Where a forwarded job goes: a loopback address and a path.
#[derive(Debug, Clone)]
pub struct Target {
    addr: SocketAddr,
    path: String,
}

impl Target {
    pub fn parse(url: &str) -> Result<Self, String> {
        let rest = url.strip_prefix("http://").ok_or("must start with http://")?;
        let (host, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, "/"),
        };
        let addr: SocketAddr = host.parse().map_err(|_| format!("{host:?} is not an ip:port"))?;
        if !addr.ip().is_loopback() {
            return Err(format!("{} is not a loopback address", addr.ip()));
        }
        Ok(Self {
            addr,
            path: path.to_string(),
        })
    }
}

async fn post(target: &Target, token: Option<&str>, body: &str) -> Result<Value, ErrorBody> {
    let fail = |message: String| ErrorBody::new(ErrorCode::ExecutionFailed, message);
    let mut stream = TcpStream::connect(target.addr)
        .await
        .map_err(|e| fail(format!("cannot reach {}: {e}", target.addr)))?;
    let auth = token
        .map(|t| format!("Authorization: Bearer {t}\r\n"))
        .unwrap_or_default();
    let head = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{auth}Connection: close\r\n\r\n",
        target.path,
        target.addr,
        body.len()
    );
    let write = async {
        stream.write_all(head.as_bytes()).await?;
        stream.write_all(body.as_bytes()).await
    };
    write.await.map_err(|e| fail(format!("sending the job failed: {e}")))?;
    let mut answer = Vec::new();
    (&mut stream)
        .take(MAX_ANSWER_BYTES + 1)
        .read_to_end(&mut answer)
        .await
        .map_err(|e| fail(format!("reading the answer failed: {e}")))?;
    if answer.len() as u64 > MAX_ANSWER_BYTES {
        return Err(fail(format!("the answer is over {MAX_ANSWER_BYTES} bytes")));
    }
    let (status, value) = parse_answer(&answer).map_err(fail)?;
    if (200..300).contains(&status) {
        return Ok(value);
    }
    let message = value
        .get("error")
        .and_then(Value::as_str)
        .map_or_else(|| format!("the program answered HTTP {status}"), String::from);
    Err(fail(message))
}

/// Status and JSON body of a complete HTTP/1.1 answer (plain or chunked; the connection closed).
fn parse_answer(answer: &[u8]) -> Result<(u16, Value), String> {
    let mut headers = [httparse::EMPTY_HEADER; 32];
    let mut response = httparse::Response::new(&mut headers);
    let start = match response.parse(answer) {
        Ok(httparse::Status::Complete(n)) => n,
        _ => return Err("the program's answer is not HTTP".into()),
    };
    let status = response.code.unwrap_or(0);
    let chunked = response.headers.iter().any(|h| {
        h.name.eq_ignore_ascii_case("transfer-encoding")
            && String::from_utf8_lossy(h.value)
                .to_ascii_lowercase()
                .contains("chunked")
    });
    let body = if chunked {
        dechunk(&answer[start..])?
    } else {
        answer[start..].to_vec()
    };
    let value = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&body).map_err(|e| format!("the program's answer is not JSON: {e}"))?
    };
    Ok((status, value))
}

fn dechunk(mut body: &[u8]) -> Result<Vec<u8>, String> {
    let bad = || "malformed chunked answer".to_string();
    let mut out = Vec::new();
    loop {
        let line_end = body.windows(2).position(|w| w == b"\r\n").ok_or_else(bad)?;
        let size_text = std::str::from_utf8(&body[..line_end]).map_err(|_| bad())?;
        let size_text = size_text.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_text, 16).map_err(|_| bad())?;
        body = &body[line_end + 2..];
        if size == 0 {
            return Ok(out);
        }
        if body.len() < size + 2 {
            return Err(bad());
        }
        out.extend_from_slice(&body[..size]);
        body = &body[size + 2..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[test]
    fn only_loopback_http_is_accepted() {
        assert!(Target::parse("http://127.0.0.1:7610/api/jobs/run").is_ok());
        assert!(Target::parse("http://[::1]:7610/run").is_ok());
        assert!(Target::parse("http://100.64.0.2:7610/run").is_err());
        assert!(Target::parse("https://127.0.0.1:7610/run").is_err());
        assert!(Target::parse("http://localhost:7610/run").is_err());
    }

    #[test]
    fn reads_plain_and_chunked_answers() {
        let plain = b"HTTP/1.1 200 OK\r\ncontent-length: 11\r\n\r\n{\"ok\":true}";
        assert_eq!(parse_answer(plain).unwrap(), (200, json!({"ok": true})));
        let chunked = b"HTTP/1.1 403 Forbidden\r\ntransfer-encoding: chunked\r\n\r\n5\r\n{\"err\r\n9\r\nor\":\"no\"}\r\n0\r\n\r\n";
        assert_eq!(parse_answer(chunked).unwrap(), (403, json!({"error": "no"})));
    }

    /// One answer from a stand-in program, and what it was sent.
    async fn serve_once(answer: &'static str) -> (SocketAddr, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let task = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = vec![0u8; 8192];
            let n = socket.read(&mut request).await.unwrap();
            socket.write_all(answer.as_bytes()).await.unwrap();
            String::from_utf8_lossy(&request[..n]).to_string()
        });
        (addr, task)
    }

    #[tokio::test]
    async fn the_program_answers_the_job() {
        let (addr, sent) = serve_once("HTTP/1.1 200 OK\r\ncontent-length: 13\r\n\r\n{\"answer\":42}").await;
        let target = Target::parse(&format!("http://{addr}/api/jobs/run")).unwrap();
        let output = post(&target, Some("secret"), "{\"input\":1}").await.unwrap();
        assert_eq!(output, json!({"answer": 42}));
        let request = sent.await.unwrap();
        assert!(request.starts_with("POST /api/jobs/run HTTP/1.1"));
        assert!(request.contains("Authorization: Bearer secret"));
    }

    #[tokio::test]
    async fn a_refusal_fails_the_job_with_the_programs_reason() {
        let (addr, _) =
            serve_once("HTTP/1.1 403 Forbidden\r\ncontent-length: 27\r\n\r\n{\"error\":\"owner said no\"}  ").await;
        let target = Target::parse(&format!("http://{addr}/run")).unwrap();
        let error = post(&target, None, "{}").await.unwrap_err();
        assert_eq!(error.code, ErrorCode::ExecutionFailed);
        assert_eq!(error.message, "owner said no");
    }
}
