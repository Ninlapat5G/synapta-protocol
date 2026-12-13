use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use synapta_core::NodeId;
use synapta_lab::{api::Api, design_file, journal, Lab, NodeSetup};
use tokio_util::sync::CancellationToken;

async fn wait_for(mut condition: impl FnMut() -> bool) {
    for _ in 0..40 {
        if condition() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("timed out waiting for file sync");
}

#[tokio::test]
async fn topology_is_persisted_applied_incrementally_and_recovers_from_errors() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(design_file::FILE);
    let lab = Arc::new(Lab::new().unwrap());
    let api = Api::new(lab.clone());
    let stop = CancellationToken::new();
    let task = design_file::start(lab.clone(), api.clone(), dir.path().into(), stop.clone())
        .await
        .unwrap();
    let id = NodeId::new("node-a").unwrap();
    lab.add_node(NodeSetup::new(id.clone())).await.unwrap();
    wait_for(|| path.exists()).await;
    let old_address = lab.node(&id).await.unwrap().listen_addr();
    let initial = std::fs::read(&path).unwrap();
    let written_at = std::fs::metadata(&path).unwrap().modified().unwrap();
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), written_at);
    assert!(!initial.starts_with(&[0xef, 0xbb, 0xbf]));
    let mut topology: serde_json::Value = serde_json::from_slice(&initial).unwrap();
    topology["nodes"].as_array_mut().unwrap().push(json!({"id":"node-b"}));
    std::fs::write(&path, serde_json::to_vec(&topology).unwrap()).unwrap();
    let second = NodeId::new("node-b").unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while lab.node(&second).await.is_none() {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(lab.node(&id).await.unwrap().listen_addr(), old_address);
    std::fs::write(&path, b"{").unwrap();
    wait_for(|| api.design_error().is_some()).await;
    assert!(lab.node(&id).await.is_some());
    std::fs::write(&path, serde_json::to_vec(&topology).unwrap()).unwrap();
    wait_for(|| api.design_error().is_none()).await;
    std::fs::write(&path, b"").unwrap();
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(lab.node(&id).await.is_some());
    stop.cancel();
    task.await.unwrap();
    lab.shutdown().await;
}

#[tokio::test]
async fn startup_preserves_bad_file_and_restores_valid_topology() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(design_file::FILE);
    std::fs::write(&path, b"invalid").unwrap();
    let lab = Arc::new(Lab::new().unwrap());
    let api = Api::new(lab.clone());
    let stop = CancellationToken::new();
    let task = design_file::start(lab.clone(), api.clone(), dir.path().into(), stop.clone())
        .await
        .unwrap();
    assert!(api.design_error().is_some());
    assert!(!path.exists());
    let backup = std::fs::read_dir(dir.path()).unwrap().next().unwrap().unwrap().path();
    assert_eq!(std::fs::read(backup).unwrap(), b"invalid");
    stop.cancel();
    task.await.unwrap();

    std::fs::write(&path, br#"{"nodes":[{"id":"restored"}]}"#).unwrap();
    let api = Api::new(lab.clone());
    let stop = CancellationToken::new();
    let task = design_file::start(lab.clone(), api, dir.path().into(), stop.clone())
        .await
        .unwrap();
    assert!(lab.node(&NodeId::new("restored").unwrap()).await.is_some());
    stop.cancel();
    task.await.unwrap();
    lab.shutdown().await;
}

#[tokio::test]
async fn duplicate_and_oversized_topologies_are_rejected_before_changes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(design_file::FILE);
    let lab = Arc::new(Lab::new().unwrap());
    let api = Api::new(lab.clone());
    let stop = CancellationToken::new();
    let task = design_file::start(lab.clone(), api.clone(), dir.path().into(), stop.clone())
        .await
        .unwrap();
    let id = NodeId::new("keep").unwrap();
    lab.add_node(NodeSetup::new(id.clone())).await.unwrap();
    wait_for(|| path.exists()).await;
    std::fs::write(&path, br#"{"nodes":[{"id":"same"},{"id":"same"}]}"#).unwrap();
    wait_for(|| api.design_error().is_some()).await;
    assert!(lab.node(&id).await.is_some());
    let nodes: Vec<_> = (0..5001).map(|n| json!({"id":format!("node-{n}")})).collect();
    std::fs::write(&path, serde_json::to_vec(&json!({"nodes":nodes})).unwrap()).unwrap();
    wait_for(|| {
        api.design_error()
            .is_some_and(|e| e["message"].as_str().unwrap_or("").contains("5000"))
    })
    .await;
    assert!(lab.node(&id).await.is_some());
    std::fs::write(&path, br#"{"nodes":[]}"#).unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while lab.node(&id).await.is_some() {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap();
    assert!(api.design_error().is_none());
    stop.cancel();
    task.await.unwrap();
    lab.shutdown().await;
}

#[tokio::test]
async fn journal_writes_events_status_and_clear_marker() {
    let dir = tempfile::tempdir().unwrap();
    let lab = Arc::new(Lab::new().unwrap());
    let api = Api::new(lab.clone());
    let stop = CancellationToken::new();
    let task = journal::start(lab.clone(), api.clone(), dir.path().into(), 7878, stop.clone())
        .await
        .unwrap();
    for name in ["a", "b"] {
        let mut setup = NodeSetup::new(NodeId::new(name).unwrap());
        setup.rings.push("one".into());
        lab.add_node(setup).await.unwrap();
    }
    let trace = dir.path().join("lab-trace.jsonl");
    let status = dir.path().join("lab-status.json");
    wait_for(|| std::fs::read_to_string(&trace).is_ok_and(|s| s.contains("\"seq\""))).await;
    wait_for(|| status.exists()).await;
    let snapshot: serde_json::Value = serde_json::from_slice(&std::fs::read(&status).unwrap()).unwrap();
    assert_eq!(snapshot["port"], 7878);
    assert_eq!(snapshot["nodes"].as_array().unwrap().len(), 2);
    assert!(snapshot["run_id"].is_string());
    lab.recorder().clear();
    wait_for(|| std::fs::read_to_string(&trace).is_ok_and(|s| s.contains("\"cleared\""))).await;
    stop.cancel();
    task.await.unwrap();
    lab.shutdown().await;
}

#[tokio::test]
async fn unchanged_status_is_not_rewritten() {
    let dir = tempfile::tempdir().unwrap();
    let lab = Arc::new(Lab::new().unwrap());
    let api = Api::new(lab.clone());
    let stop = CancellationToken::new();
    let task = journal::start(lab, api, dir.path().into(), 7878, stop.clone())
        .await
        .unwrap();
    let path = dir.path().join("lab-status.json");
    wait_for(|| path.exists()).await;
    let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(modified, std::fs::metadata(&path).unwrap().modified().unwrap());
    stop.cancel();
    task.await.unwrap();
}

#[tokio::test]
async fn file_ring_changes_keep_node_running_but_configuration_changes_restart_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(design_file::FILE);
    let lab = Arc::new(Lab::new().unwrap());
    let api = Api::new(lab.clone());
    let stop = CancellationToken::new();
    let task = design_file::start(lab.clone(), api, dir.path().into(), stop.clone())
        .await
        .unwrap();
    let id = NodeId::new("node-a").unwrap();
    let mut setup = NodeSetup::new(id.clone());
    setup.capabilities.push(synapta_lab::CapabilitySetup {
        name: "math.add".into(),
        allow: vec!["*".into()],
    });
    lab.add_node(setup.clone()).await.unwrap();
    wait_for(|| path.exists()).await;
    lab.node(&id)
        .await
        .unwrap()
        .invoke("math.add", json!({"a":1,"b":2}), None)
        .await
        .unwrap();
    assert!(lab.nodes().await[0].jobs_run > 0);
    setup.rings.push("ring-a".into());
    std::fs::write(&path, serde_json::to_vec(&json!({"nodes":[setup]})).unwrap()).unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while lab.setups().await[0].rings.is_empty() {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap();
    assert!(lab.nodes().await[0].jobs_run > 0);
    setup.name = "changed".into();
    std::fs::write(&path, serde_json::to_vec(&json!({"nodes":[setup]})).unwrap()).unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while lab.setups().await[0].name != "changed" {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(lab.nodes().await[0].jobs_run, 0);
    stop.cancel();
    task.await.unwrap();
    lab.shutdown().await;
}

#[tokio::test]
async fn partially_written_file_recovers_when_completed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(design_file::FILE);
    let lab = Arc::new(Lab::new().unwrap());
    let api = Api::new(lab.clone());
    let stop = CancellationToken::new();
    let task = design_file::start(lab.clone(), api.clone(), dir.path().into(), stop.clone())
        .await
        .unwrap();
    std::fs::write(&path, br#"{"nodes":[{"id":"new"}"#).unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    std::fs::write(&path, br#"{"nodes":[{"id":"new"}]}"#).unwrap();
    let id = NodeId::new("new").unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while lab.node(&id).await.is_none() {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap();
    assert!(api.design_error().is_none());
    stop.cancel();
    task.await.unwrap();
    lab.shutdown().await;
}
