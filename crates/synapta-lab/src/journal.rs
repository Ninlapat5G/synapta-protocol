//! File journal for recorded events and the current lab status.
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use crate::{api::Api, design_file, Lab};

const TRACE_LIMIT: u64 = 50 * 1024 * 1024;

pub fn unique_id() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
}

/// UTC ISO 8601 timestamp without an additional date/time dependency.
pub fn timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let days = secs / 86400;
    let z = days + 719468;
    let era = z / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let y = y + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        secs % 86400 / 3600,
        secs % 3600 / 60,
        secs % 60
    )
}

fn rotate(dir: &Path) -> io::Result<()> {
    let path = dir.join("lab-trace.jsonl");
    let backup = dir.join("lab-trace.1.jsonl");
    if path.exists() {
        if backup.exists() {
            std::fs::remove_file(&backup)?;
        }
        std::fs::rename(path, backup)?;
    }
    Ok(())
}

fn append(dir: &Path, lines: Vec<Vec<u8>>, limit: u64) -> io::Result<()> {
    let path = dir.join("lab-trace.jsonl");
    let file = std::fs::OpenOptions::new().create(true).append(true).open(&path)?;
    let mut len = file.metadata()?.len();
    let mut file = std::io::BufWriter::new(file);
    for line in lines {
        if len > 0 && len + line.len() as u64 + 1 > limit {
            file.flush()?;
            drop(file);
            rotate(dir)?;
            file = std::io::BufWriter::new(std::fs::OpenOptions::new().create(true).append(true).open(&path)?);
            len = 0;
        }
        file.write_all(&line)?;
        file.write_all(b"\n")?;
        len += line.len() as u64 + 1;
    }
    file.flush()
}

pub async fn start(
    lab: Arc<Lab>,
    api: Arc<Api>,
    dir: PathBuf,
    port: u16,
    stop: CancellationToken,
) -> io::Result<tokio::task::JoinHandle<()>> {
    std::fs::create_dir_all(&dir)?;
    rotate(&dir)?;
    std::fs::File::create(dir.join("lab-trace.jsonl"))?;
    let run_id = format!("{}-{}-{}", timestamp(), std::process::id(), unique_id());
    let mut design_changes = lab.design_changes();
    Ok(tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_millis(200));
        let mut last = 0;
        let mut clears = lab.recorder().clears();
        let mut dropped = lab.recorder().dropped();
        let mut last_status: Option<Value> = None;
        let mut status_tick = 0;
        let mut last_change = None;
        let mut stop_after = None;
        loop {
            let stopping = tokio::select! { _ = stop.cancelled() => true, _ = tick.tick() => false };
            if stopping && stop_after.is_none() {
                stop_after = Some(lab.recorder().last_seq());
            }
            if design_changes.has_changed().unwrap_or(false) {
                design_changes.borrow_and_update();
                last_change = Some(std::time::Instant::now());
            }
            // Starting a large topology is the recorder's busiest period. Let nodes settle;
            // `after` reports any buffer gap once the journal resumes.
            if !stopping && last_change.is_some_and(|at| at.elapsed() < Duration::from_secs(1)) {
                continue;
            }
            let page = lab.recorder().after(last, 5000);
            let new_clears = lab.recorder().clears();
            let new_dropped = lab.recorder().dropped();
            let mut lines = Vec::new();
            if page.skipped {
                lines.push(json!({"run_id":run_id,"kind":"gap","after":last,"resumed_at":page.events[0].seq}));
            }
            if new_clears != clears {
                lines.push(json!({"run_id":run_id,"kind":"cleared","count":new_clears-clears}));
            }
            if new_dropped != dropped {
                lines.push(json!({"run_id":run_id,"kind":"queue_dropped","count":new_dropped-dropped}));
            }
            if !lines.is_empty() || !page.events.is_empty() {
                let target = dir.clone();
                let events = page.events;
                let this_run = run_id.clone();
                match tokio::task::spawn_blocking(move || {
                    #[derive(serde::Serialize)]
                    struct Entry<'a> {
                        run_id: &'a str,
                        #[serde(flatten)]
                        event: &'a crate::recorder::Recorded,
                    }
                    let mut encoded: Vec<Vec<u8>> =
                        lines.iter().map(|line| serde_json::to_vec(line).unwrap()).collect();
                    encoded.extend(events.iter().map(|event| {
                        serde_json::to_vec(&Entry {
                            run_id: &this_run,
                            event,
                        })
                        .unwrap()
                    }));
                    append(&target, encoded, TRACE_LIMIT)
                })
                .await
                {
                    Ok(Ok(())) => {
                        last = page.last;
                        clears = new_clears;
                        dropped = new_dropped;
                    }
                    other => {
                        tracing::error!(?other, "writing lab trace failed");
                        if stopping {
                            break;
                        }
                        continue;
                    }
                }
            }
            status_tick += 1;
            if stopping && last >= stop_after.unwrap_or_default() {
                break;
            }
            if stopping && lab.recorder().after(last, 1).events.is_empty() {
                break;
            }
            if stopping {
                continue;
            }
            if status_tick < 5 {
                continue;
            }
            status_tick = 0;
            let status = json!({
                "run_id":run_id, "version":synapta_core::protocol::SOFTWARE_VERSION, "port":port,
                "design":{"file":design_file::FILE,"applied_at":api.design_applied_at(),"error":api.design_error()},
                "nodes":api.journal_nodes().await,
                "open_sim_connections":lab.network().open_connection_count(),
                "trace":{"file":"lab-trace.jsonl","last_seq":last}
            });
            if last_status.as_ref() == Some(&status) {
                continue;
            }
            let mut output = status.clone();
            output["updated_at"] = json!(timestamp());
            let bytes = serde_json::to_vec_pretty(&output).unwrap();
            let path = dir.join("lab-status.json");
            match tokio::task::spawn_blocking(move || design_file::atomic_write(&path, &bytes)).await {
                Ok(Ok(())) => last_status = Some(status),
                other => tracing::error!(?other, "writing lab status failed"),
            }
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trace_rotates_without_splitting_lines() {
        let dir = tempfile::tempdir().unwrap();
        append(dir.path(), vec![b"first".to_vec(), b"second".to_vec()], 8).unwrap();
        assert_eq!(std::fs::read(dir.path().join("lab-trace.1.jsonl")).unwrap(), b"first\n");
        assert_eq!(std::fs::read(dir.path().join("lab-trace.jsonl")).unwrap(), b"second\n");
    }

    #[tokio::test]
    async fn overflow_is_recorded_as_a_gap() {
        use synapta_core::trace::{TraceEvent, TraceKind};
        use synapta_core::NodeId;

        let lab = Arc::new(Lab::new().unwrap());
        let sink = lab.recorder_sink();
        for n in 0..200_010 {
            sink(TraceEvent {
                at_us: n,
                node: NodeId::new("a").unwrap(),
                peer: NodeId::new("b").unwrap(),
                kind: TraceKind::LinkUp,
            });
        }
        tokio::time::timeout(Duration::from_secs(10), async {
            while lab.recorder().after(0, 1).events.first().is_none_or(|e| e.seq == 1) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let stop = CancellationToken::new();
        let task = start(lab.clone(), Api::new(lab), dir.path().into(), 7878, stop.clone())
            .await
            .unwrap();
        let path = dir.path().join("lab-trace.jsonl");
        tokio::time::timeout(Duration::from_secs(5), async {
            while !std::fs::read_to_string(&path)
                .unwrap_or_default()
                .contains("\"kind\":\"gap\"")
            {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        stop.cancel();
        task.await.unwrap();
    }

    #[tokio::test]
    async fn shutdown_drains_all_filed_pages() {
        use synapta_core::trace::{TraceEvent, TraceKind};
        use synapta_core::NodeId;

        let lab = Arc::new(Lab::new().unwrap());
        let sink = lab.recorder_sink();
        for n in 0..12_000 {
            sink(TraceEvent {
                at_us: n,
                node: NodeId::new("a").unwrap(),
                peer: NodeId::new("b").unwrap(),
                kind: TraceKind::LinkUp,
            });
        }
        tokio::time::timeout(Duration::from_secs(10), async {
            while lab.recorder().last_seq() < 12_000 {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let stop = CancellationToken::new();
        let task = start(lab.clone(), Api::new(lab), dir.path().into(), 7878, stop.clone())
            .await
            .unwrap();
        stop.cancel();
        task.await.unwrap();
        let trace = std::fs::read_to_string(dir.path().join("lab-trace.jsonl")).unwrap();
        assert_eq!(trace.lines().count(), 12_000);
        assert!(trace.lines().last().unwrap().contains("\"seq\":12000"));
    }
}
