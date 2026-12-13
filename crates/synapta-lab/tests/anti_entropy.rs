//! EXPERIMENTAL anti-entropy dissemination (`--dissemination anti-entropy`): with no advert
//! flood, nodes still learn routes across rings, see a cable cut in the middle of the path,
//! and recover when it is plugged back in. Also with bounded catch-up (`--sync-batch`) at a bound
//! so small that every catch-up takes several syncs.

use std::time::Duration;

use serde_json::json;
use synapta_core::config::Dissemination;
use synapta_core::{NodeHandle, NodeId};
use synapta_lab::{Lab, NodeSetup};

const WAIT: Duration = Duration::from_secs(15);
const SYNC_MS: u64 = 200;

fn id(s: &str) -> NodeId {
    NodeId::new(s).unwrap()
}

fn node(name: &str, rings: &[&str], capabilities: &[&str]) -> NodeSetup {
    serde_json::from_value(json!({
        "id": name,
        "rings": rings,
        "capabilities": capabilities.iter().map(|c| json!({ "name": c })).collect::<Vec<_>>(),
    }))
    .unwrap()
}

async fn route_to_d(a: &NodeHandle, wanted: bool) -> bool {
    let probe = a.clone();
    a.wait_until(WAIT, |_| {
        probe.explain("math.add", Some(&id("node-d"))).selected.is_some() == wanted
    })
    .await
}

fn sent_count(lab: &Lab, method: &str) -> usize {
    lab.recorder()
        .after(0, usize::MAX)
        .events
        .iter()
        .filter(|e| {
            let event = serde_json::to_value(&e.event).unwrap();
            event["kind"] == "sent" && event["frame"]["method"] == method
        })
        .count()
}

#[tokio::test]
async fn adverts_spread_by_sync_across_rings_through_a_cut_and_back() {
    cross_ring_cut_and_back(0, false).await;
}

#[tokio::test]
async fn bounded_catch_up_still_converges_through_a_cut_and_back() {
    // One advert per exchange and direction: every catch-up takes several syncs.
    cross_ring_cut_and_back(1, false).await;
}

#[tokio::test]
async fn shared_connections_relay_through_a_cut_and_back() {
    cross_ring_cut_and_back(1, true).await;
}

async fn cross_ring_cut_and_back(sync_batch: usize, shared_connection: bool) {
    let lab = Lab::new()
        .unwrap()
        .with_dissemination(Dissemination::AntiEntropy, SYNC_MS)
        .with_sync_batch(sync_batch)
        .with_shared_connection(shared_connection);
    // A chain of rings: node-a reaches node-d only through node-b and node-c (3 hops).
    // node-e and node-f only add adverts node-a must also catch up on.
    lab.add_node(node("node-a", &["r1"], &[])).await.unwrap();
    lab.add_node(node("node-b", &["r1", "r2"], &[])).await.unwrap();
    lab.add_node(node("node-c", &["r2", "r3"], &[])).await.unwrap();
    lab.add_node(node("node-d", &["r3"], &["math.add"])).await.unwrap();
    lab.add_node(node("node-e", &["r3"], &[])).await.unwrap();
    lab.add_node(node("node-f", &["r3"], &[])).await.unwrap();
    let a = lab.node(&id("node-a")).await.unwrap();
    let others = ["node-b", "node-c", "node-d", "node-e", "node-f"];
    let learned = a.wait_until(WAIT, |s| others.iter().all(|o| s.peer(o).is_some())).await;
    assert!(learned, "node-a did not learn every node");

    assert!(route_to_d(&a, true).await, "{:?}", a.explain("math.add", None));
    let sum = a.invoke("math.add", json!({ "a": 19, "b": 23 }), None).await.unwrap();
    assert_eq!(sum.value.executed_by, id("node-d"));
    assert_eq!(sum.value.output["sum"], 42);
    assert_eq!(sum.routing.candidates[0].hops, 3);

    // Syncs keep running after the first one on each directed link.
    let syncs = sent_count(&lab, "adverts.sync");
    tokio::time::sleep(Duration::from_millis(SYNC_MS * 5)).await;
    assert!(
        sent_count(&lab, "adverts.sync") >= syncs + 6,
        "periodic sync is not running"
    );

    // Unplug node-c from r2: node-a keeps its link but must learn, by sync only, that the
    // path to node-d is gone.
    lab.set_rings(&id("node-c"), vec!["r3".into()]).await.unwrap();
    assert!(route_to_d(&a, false).await, "cut not learned");
    let failed = a.invoke("math.add", json!({ "a": 19, "b": 23 }), None).await;
    assert!(failed.is_err());

    lab.set_rings(&id("node-c"), vec!["r2".into(), "r3".into()])
        .await
        .unwrap();
    assert!(route_to_d(&a, true).await, "repair not learned");
    let sum = a.invoke("math.add", json!({ "a": 19, "b": 23 }), None).await.unwrap();
    assert_eq!(sum.value.output["sum"], 42);
    lab.shutdown().await;
}
