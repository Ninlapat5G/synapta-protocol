//! Persistence and incremental application of the lab topology.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use crate::api::Api;
use crate::lab::{Lab, NodeSetup};
use crate::scenarios::MAX_NODES;

pub const FILE: &str = "lab-topology.json";

#[derive(Serialize, Deserialize)]
struct Topology {
    nodes: Vec<NodeSetup>,
    #[serde(default)]
    layout: Value,
}

fn parse(bytes: &[u8]) -> Result<Topology, String> {
    let topology: Topology = serde_json::from_slice(bytes).map_err(|e| format!("bad JSON body: {e}"))?;
    if topology.nodes.len() > MAX_NODES {
        return Err(format!("topology exceeds {MAX_NODES} nodes"));
    }
    let mut ids = BTreeSet::new();
    for node in &topology.nodes {
        if !ids.insert(node.id.clone()) {
            return Err(format!("duplicate node {}", node.id));
        }
    }
    Ok(topology)
}

async fn apply(lab: &Lab, api: &Api, topology: Topology) -> Result<(), Value> {
    let old: BTreeMap<_, _> = lab.setups().await.into_iter().map(|n| (n.id.clone(), n)).collect();
    let new: BTreeMap<_, _> = topology.nodes.into_iter().map(|n| (n.id.clone(), n)).collect();
    let mut failed = Vec::new();
    for id in old.keys().filter(|id| !new.contains_key(*id)) {
        if let Err(error) = lab.remove_node(id).await {
            failed.push(json!({"id": id, "error": error}));
        }
    }
    for (id, node) in new {
        let result = match old.get(&id) {
            None => lab.add_node(node).await,
            Some(previous) if previous != &node => lab.update_node(node).await,
            Some(_) => Ok(()),
        };
        if let Err(error) = result {
            failed.push(json!({"id": id, "error": error}));
        }
    }
    api.set_layout_from_file(topology.layout);
    if failed.is_empty() {
        Ok(())
    } else {
        Err(json!({"at":crate::journal::timestamp(), "message":"some nodes could not be applied", "failed":failed}))
    }
}

fn report(api: &Api, error: impl ToString) {
    let message = error.to_string();
    if api.design_error().as_ref().and_then(|e| e["message"].as_str()) != Some(message.as_str()) {
        api.set_design_error(Some(json!({"at": crate::journal::timestamp(), "message": message})));
    }
}

/// Replace a file with a fully written temporary file on the same filesystem.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    tmp.write_all(bytes)?;
    tmp.flush()?;
    let mut tmp = tmp;
    for attempt in 0..3 {
        match tmp.persist(path) {
            Ok(_) => return Ok(()),
            Err(error) if attempt < 2 => {
                tmp = error.file;
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(error) => return Err(error.error),
        }
    }
    unreachable!()
}

/// Load before opening HTTP. Invalid startup files are preserved under a new name.
pub async fn start(
    lab: Arc<Lab>,
    api: Arc<Api>,
    dir: PathBuf,
    stop: CancellationToken,
) -> std::io::Result<tokio::task::JoinHandle<()>> {
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(FILE);
    let mut accepted = None;
    match std::fs::read(&path) {
        Ok(bytes) if !bytes.is_empty() => match parse(&bytes) {
            Ok(topology) => {
                match apply(&lab, &api, topology).await {
                    Ok(()) => {
                        api.mark_design_applied();
                        api.set_design_error(None);
                    }
                    Err(error) => api.set_design_error(Some(error)),
                }
                accepted = Some(bytes);
            }
            Err(error) => {
                report(&api, error);
                let mut backup = path.with_file_name(format!("{FILE}.bad-{}", crate::journal::unique_id()));
                while backup.exists() {
                    backup.set_extension(format!("bad-{}", crate::journal::unique_id()));
                }
                std::fs::rename(&path, backup)?;
            }
        },
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let mut changes = lab.design_changes();
    Ok(tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_millis(500));
        let mut candidate: Option<Vec<u8>> = None;
        let mut pending = false;
        let mut changed_at = std::time::Instant::now();
        loop {
            tokio::select! {
                _ = stop.cancelled() => break,
                changed = changes.changed() => { if changed.is_err() { break; } pending = true; changed_at = std::time::Instant::now(); },
                _ = tick.tick() => {
                    let disk = match std::fs::read(&path) {
                        Ok(bytes) if !bytes.is_empty() => Some(bytes),
                        Ok(_) => None,
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                        Err(error) => { report(&api, error); continue; }
                    };
                    if let Some(bytes) = disk.as_ref().filter(|bytes| Some(*bytes) != accepted.as_ref()) {
                        if candidate.as_ref() != Some(bytes) { candidate = Some(bytes.clone()); continue; }
                        match parse(bytes) {
                            Ok(topology) => {
                                match apply(&lab, &api, topology).await {
                                    Ok(()) => { api.mark_design_applied(); api.set_design_error(None); },
                                    Err(error) => api.set_design_error(Some(error)),
                                }
                                accepted = Some(bytes.clone());
                                candidate = None;
                                changes.borrow_and_update();
                                pending = false;
                            }
                            Err(error) => { report(&api, error); }
                        }
                        continue;
                    }
                    if candidate.is_some() && disk.is_some() && disk.as_ref() == accepted.as_ref() {
                        api.set_design_error(None);
                    }
                    candidate = None;
                    if !pending { continue; }
                    if changed_at.elapsed() < Duration::from_millis(300) { continue; }
                    // Missing or empty existing files may be in the middle of an external write.
                    if disk.is_none() && (accepted.is_some() || path.exists()) { continue; }
                    let nodes = lab.setups().await;
                    let ids: BTreeSet<_> = nodes.iter().map(|n| n.id.to_string()).collect();
                    let mut layout = api.layout();
                    if let Some(positions) = layout.get_mut("nodes").and_then(Value::as_object_mut) {
                        positions.retain(|id, _| ids.contains(id));
                    }
                    let bytes = match serde_json::to_vec_pretty(&Topology { nodes, layout }) {
                        Ok(bytes) => bytes,
                        Err(error) => { report(&api, error); continue; }
                    };
                    if accepted.as_ref() == Some(&bytes) { pending = false; continue; }
                    // Recheck immediately before replacement to avoid overwriting a detected edit.
                    if std::fs::read(&path).ok().filter(|b| !b.is_empty()) != disk { continue; }
                    let target = path.clone();
                    let data = bytes.clone();
                    match tokio::task::spawn_blocking(move || atomic_write(&target, &data)).await {
                        Ok(Ok(())) => { accepted = Some(bytes); pending = false; api.mark_design_applied(); }
                        Ok(Err(error)) => report(&api, error),
                        Err(error) => report(&api, error),
                    }
                }
            }
        }
    }))
}
