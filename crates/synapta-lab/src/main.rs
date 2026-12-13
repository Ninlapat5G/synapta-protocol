//! `synapta-lab` — opens the Synapta Lab web page.
//!
//! ```text
//! synapta-lab [--port 7878] [--listen <ip>]... [--no-tailscale]
//!             [--dissemination flood|anti-entropy] [--sync-interval-ms 1000] [--sync-batch 0]
//!             [--shared-connection|--separate-connections]
//! ```
//! Listens on 127.0.0.1 and, when Tailscale is up, this machine's Tailscale address. `--listen`
//! replaces that list; only loopback and Tailscale addresses are accepted (`listen.rs`).
//! The nodes themselves only ever use loopback addresses (127.1.x.y).

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use synapta_core::config::{DiscoverySection, Dissemination};
use synapta_lab::api::Api;
use synapta_lab::{http, listen, Lab};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

/// Hundreds of nodes in one process allocate and free millions of small objects a second (frames,
/// trace events) from every thread. Windows' default heap serialised that: a ring of 100 never
/// finished connecting, with most runtime threads waiting on the heap lock (measured). mimalloc
/// keeps per-thread heaps; with it the same ring connects in about a second.
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

const DEFAULT_PORT: u16 = 7878;
const USAGE: &str = "usage: synapta-lab [--port 7878] [--listen <ip>]... [--no-tailscale] [--state-dir <path>] [--network-node <node-data-dir>] [--dissemination flood|anti-entropy] [--sync-interval-ms 1000] [--sync-batch 0] [--shared-connection|--separate-connections]";

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn,synapta_lab=info".into()),
        )
        .init();
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let network_node = if let Some(index) = args.iter().position(|a| a == "--network-node") {
        args.remove(index);
        if index >= args.len() || args[index].starts_with("--") {
            eprintln!("synapta-lab: --network-node needs a data directory\n{USAGE}");
            return ExitCode::FAILURE;
        }
        Some(PathBuf::from(args.remove(index)))
    } else {
        None
    };
    let state_dir = if let Some(index) = args.iter().position(|a| a == "--state-dir") {
        args.remove(index);
        if index >= args.len() || args[index].starts_with("--") {
            eprintln!("synapta-lab: --state-dir needs a path\n{USAGE}");
            return ExitCode::FAILURE;
        }
        PathBuf::from(args.remove(index))
    } else {
        match std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|p| p.to_owned()))
        {
            Some(path) => path,
            None => {
                eprintln!("synapta-lab: cannot find executable directory");
                return ExitCode::FAILURE;
            }
        }
    };
    let dissemination = match dissemination(&mut args) {
        Ok(dissemination) => dissemination,
        Err(message) => {
            eprintln!("synapta-lab: {message}\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    let addresses = match addresses(args) {
        Ok(addresses) => addresses,
        Err(message) => {
            eprintln!("synapta-lab: {message}\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(worker_threads())
        .enable_all()
        .build()
        .expect("tokio runtime");
    match runtime.block_on(run(addresses, state_dir, dissemination, network_node)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("synapta-lab: {message}");
            ExitCode::FAILURE
        }
    }
}

/// Four runtime threads per core instead of one. With a ring of 100 the workers all reported busy
/// while the process used about 14% of the machine: they were waiting, not computing (cause not
/// found yet, see docs/web-sandbox-plan.md). One thread per core then left the ring short of
/// links on most runs; four per core connected it within a second (measured on 16 cores).
fn worker_threads() -> usize {
    4 * std::thread::available_parallelism().map_or(4, |n| n.get())
}

/// EXPERIMENTAL discovery policy for every node (see `discovery` in the node config).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Discovery {
    mode: Dissemination,
    sync_interval_ms: u64,
    /// 0 = no bound.
    sync_batch: usize,
    shared_connection: bool,
}

/// Removes the experimental discovery flags from `args`.
fn dissemination(args: &mut Vec<String>) -> Result<Discovery, String> {
    let separate = args.iter().any(|arg| arg == "--separate-connections");
    if separate && args.iter().any(|arg| arg == "--shared-connection") {
        return Err("--separate-connections conflicts with --shared-connection".into());
    }
    args.retain(|arg| !matches!(arg.as_str(), "--shared-connection" | "--separate-connections"));
    let mut take = |flag: &str| -> Result<Option<String>, String> {
        let Some(i) = args.iter().position(|a| a == flag) else {
            return Ok(None);
        };
        args.remove(i);
        if i >= args.len() {
            return Err(format!("{flag} needs a value"));
        }
        Ok(Some(args.remove(i)))
    };
    let mode = match take("--dissemination")?.as_deref() {
        None | Some("flood") => Dissemination::Flood,
        Some("anti-entropy") => Dissemination::AntiEntropy,
        Some(other) => return Err(format!("bad --dissemination {other:?} (flood or anti-entropy)")),
    };
    let interval = match take("--sync-interval-ms")? {
        None => DiscoverySection::default().sync_interval_ms,
        Some(v) => match v.parse() {
            Ok(ms) if ms > 0 => ms,
            _ => return Err(format!("bad --sync-interval-ms {v:?}")),
        },
    };
    let batch = match take("--sync-batch")? {
        None => 0,
        Some(v) => v.parse().map_err(|_| format!("bad --sync-batch {v:?}"))?,
    };
    if batch > 0 && mode == Dissemination::Flood {
        return Err("--sync-batch needs --dissemination anti-entropy".into());
    }
    Ok(Discovery {
        mode,
        sync_interval_ms: interval,
        sync_batch: batch,
        shared_connection: !separate,
    })
}

/// Reads the command line into the addresses to listen on, every one checked.
fn addresses(mut args: Vec<String>) -> Result<Vec<SocketAddr>, String> {
    let mut take_value = |flag: &str| -> Result<Vec<String>, String> {
        let mut values = Vec::new();
        while let Some(i) = args.iter().position(|a| a == flag) {
            args.remove(i);
            if i >= args.len() {
                return Err(format!("{flag} needs a value"));
            }
            values.push(args.remove(i));
        }
        Ok(values)
    };
    let port = match take_value("--port")?.pop() {
        Some(p) => p.parse().map_err(|_| format!("bad port {p:?}"))?,
        None => DEFAULT_PORT,
    };
    let explicit: Vec<IpAddr> = take_value("--listen")?
        .iter()
        .map(|ip| ip.parse().map_err(|_| format!("bad address {ip:?}")))
        .collect::<Result<_, _>>()?;
    let no_tailscale = args.iter().any(|a| a == "--no-tailscale");
    args.retain(|a| a != "--no-tailscale");
    if !args.is_empty() {
        return Err(format!("unknown arguments {args:?}"));
    }

    let ips = if !explicit.is_empty() {
        explicit
    } else {
        let mut ips = vec![listen::LOOPBACK];
        match (no_tailscale, listen::tailscale_ip()) {
            (true, _) => {}
            (false, Some(ip)) => ips.push(ip),
            (false, None) => eprintln!("synapta-lab: Tailscale not found or not up; loopback only"),
        }
        ips
    };
    for ip in &ips {
        listen::check(*ip)?;
    }
    Ok(ips.into_iter().map(|ip| SocketAddr::new(ip, port)).collect())
}

async fn run(
    addresses: Vec<SocketAddr>,
    state_dir: PathBuf,
    discovery: Discovery,
    network_node: Option<PathBuf>,
) -> Result<(), String> {
    let Discovery {
        mode,
        sync_interval_ms,
        sync_batch,
        shared_connection,
    } = discovery;
    let mut listeners = Vec::new();
    for address in &addresses {
        listeners.push(
            TcpListener::bind(address)
                .await
                .map_err(|e| format!("listen on {address}: {e}"))?,
        );
    }
    let port = listeners[0].local_addr().map_err(|e| e.to_string())?.port();
    let lab = Lab::new().map_err(|e| format!("temp dir: {e}"))?;
    let lab = Arc::new(
        lab.with_dissemination(mode, sync_interval_ms)
            .with_sync_batch(sync_batch)
            .with_shared_connection(shared_connection),
    );
    if mode != Dissemination::Flood {
        eprintln!(
            "synapta-lab: EXPERIMENTAL dissemination {mode:?}, sync every {sync_interval_ms} ms, batch {sync_batch} (0 = unbounded)"
        );
    }
    let api = Api::with_network_node(lab.clone(), network_node);
    let shutdown = CancellationToken::new();
    let design = synapta_lab::design_file::start(lab.clone(), api.clone(), state_dir.clone(), shutdown.clone())
        .await
        .map_err(|e| format!("load topology: {e}"))?;
    let journal = synapta_lab::journal::start(lab.clone(), api.clone(), state_dir, port, shutdown.clone())
        .await
        .map_err(|e| format!("start journal: {e}"))?;
    let mut servers = Vec::new();
    for listener in listeners {
        println!(
            "Synapta Lab: http://{}/",
            listener.local_addr().map_err(|e| e.to_string())?
        );
        servers.push(tokio::spawn(http::serve(listener, api.clone(), shutdown.clone())));
    }
    tokio::signal::ctrl_c().await.map_err(|e| e.to_string())?;
    println!("stopping...");
    // Let the topology debounce and journal complete before cancelling their tasks.
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    shutdown.cancel();
    for server in servers {
        let _ = server.await;
    }
    let _ = design.await;
    let _ = journal.await;
    lab.shutdown().await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLOOD: Discovery = Discovery {
        mode: Dissemination::Flood,
        sync_interval_ms: 1_000,
        sync_batch: 0,
        shared_connection: true,
    };

    #[test]
    fn dissemination_flags_are_parsed_and_removed() {
        let mut args: Vec<String> = [
            "--port",
            "1",
            "--dissemination",
            "anti-entropy",
            "--sync-interval-ms",
            "250",
            "--sync-batch",
            "64",
            "--shared-connection",
        ]
        .map(String::from)
        .into();
        let expected = Discovery {
            mode: Dissemination::AntiEntropy,
            sync_interval_ms: 250,
            sync_batch: 64,
            shared_connection: true,
        };
        assert_eq!(dissemination(&mut args), Ok(expected));
        assert_eq!(args, ["--port", "1"]);
        assert_eq!(dissemination(&mut Vec::new()), Ok(FLOOD));
        let mut separate = vec!["--separate-connections".into()];
        assert_eq!(
            dissemination(&mut separate),
            Ok(Discovery {
                shared_connection: false,
                ..FLOOD
            })
        );
        assert!(separate.is_empty());
        for bad in [
            &["--dissemination", "push"][..],
            &["--sync-interval-ms", "0"],
            &["--dissemination"],
            &["--sync-batch", "64"],
            &["--dissemination", "anti-entropy", "--sync-batch", "-1"],
            &["--shared-connection", "--separate-connections"],
        ] {
            assert!(
                dissemination(&mut bad.iter().map(|s| s.to_string()).collect()).is_err(),
                "{bad:?}"
            );
        }
    }

    #[tokio::test]
    async fn busy_port_does_not_rotate_trace() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let dir = tempfile::tempdir().unwrap();
        let trace = dir.path().join("lab-trace.jsonl");
        std::fs::write(&trace, b"existing trace").unwrap();
        assert!(
            run(vec![listener.local_addr().unwrap()], dir.path().into(), FLOOD, None)
                .await
                .is_err()
        );
        assert_eq!(std::fs::read(trace).unwrap(), b"existing trace");
        assert!(!dir.path().join("lab-trace.1.jsonl").exists());
    }
}
