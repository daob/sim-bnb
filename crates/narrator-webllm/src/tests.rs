//! Backend tests with a fake worker link, driven through the real `narrator` harness.

use super::*;
use narrator::{Narrator, Source};
use sim_core::domain::guests::{Archetype, Lang};
use sim_core::domain::stay::FactTag;
use sim_core::ids::{BookingId, GuestId};
use sim_core::narration::{GuestFacts, NarrationCard, NarrationRequest, Priority, ScoreBand};
use sim_core::time::Tick;
use std::sync::{Arc, Mutex};

const GOOD: &str = r#"{"title":"Quiet work trip","body":"Fast wifi made work easy, though the walls are a bit thin. Ilse would stay again."}"#;

#[derive(Default)]
struct Shared {
    sent: Vec<String>,
    inbox: Vec<String>,
    dropped: bool,
}

/// A worker stand-in: records what the backend posts, replays scripted replies.
#[derive(Clone, Default)]
struct Fake(Arc<Mutex<Shared>>);

impl Fake {
    fn reply(&self, json: &str) {
        self.0.lock().expect("lock").inbox.push(json.into());
    }
    fn sent(&self) -> Vec<serde_json::Value> {
        let s = self.0.lock().expect("lock");
        s.sent
            .iter()
            .map(|m| serde_json::from_str(m).expect("json"))
            .collect()
    }
    fn sent_types(&self) -> Vec<String> {
        self.sent()
            .iter()
            .map(|v| v["type"].as_str().unwrap_or("").to_string())
            .collect()
    }
    fn dropped(&self) -> bool {
        self.0.lock().expect("lock").dropped
    }
}

struct FakeLink(Fake);

impl Link for FakeLink {
    fn post(&mut self, msg: &str) {
        (self.0).0.lock().expect("lock").sent.push(msg.into());
    }
    fn drain(&mut self) -> Vec<String> {
        std::mem::take(&mut (self.0).0.lock().expect("lock").inbox)
    }
}

impl Drop for FakeLink {
    fn drop(&mut self) {
        (self.0).0.lock().expect("lock").dropped = true;
    }
}

fn review_req(id: u32) -> NarrationRequest {
    NarrationRequest {
        id: NarrationId(id),
        card: NarrationCard::Review {
            guest: GuestFacts {
                guest: GuestId(1),
                first_name: "Ilse".into(),
                archetype: Archetype::Business,
                lang: Lang::En,
                party: 1,
                wishlist: vec![],
            },
            booking: BookingId(2),
            nights: 2,
            room: "attic".into(),
            band: ScoreBand::Good,
            tags: vec![FactTag::FastWifi, FactTag::ThinWalls],
        },
        priority: Priority::Soon,
        requested: Tick(0),
        due: Tick(100),
    }
}

const GPU_GOOD: &str =
    r#"{"type":"gpu","webgpu":true,"f16":true,"max_storage_buffer_mb":2048,"device_memory_gb":8}"#;

/// A narrator whose backend has loaded `model` through the fake worker.
fn ready_narrator(fake: &Fake) -> Narrator<WebLlmBackend> {
    let mut n = Narrator::new(WebLlmBackend::default());
    n.backend_mut()
        .enable_with_link(Box::new(FakeLink(fake.clone())));
    fake.reply(GPU_GOOD);
    n.poll();
    fake.reply(r#"{"type":"ready","model":"Qwen3-1.7B-q4f16_1-MLC"}"#);
    n.poll();
    n
}

#[test]
fn native_enable_reports_unavailable_and_templates_stay() {
    let mut n = Narrator::new(WebLlmBackend::default());
    assert_eq!(n.backend().phase(), &Phase::Off);
    n.backend_mut().enable();
    assert!(n.backend().is_enabled());
    assert!(matches!(n.backend().phase(), Phase::Unavailable { .. }));
    assert_eq!(n.backend().status(), BackendStatus::Unavailable);
    n.request(review_req(1));
    n.poll();
    assert_eq!(
        n.text(NarrationId(1)).expect("text").source,
        Source::Template
    );
}

#[test]
fn detect_load_generate_through_the_harness() {
    let fake = Fake::default();
    let mut n = Narrator::new(WebLlmBackend::default());
    n.backend_mut()
        .enable_with_link(Box::new(FakeLink(fake.clone())));
    assert_eq!(fake.sent_types(), ["detect"]);
    assert_eq!(n.backend().status(), BackendStatus::Loading { pct: 0 });

    fake.reply(GPU_GOOD);
    n.poll();
    assert_eq!(fake.sent()[1]["model"], "Qwen3-1.7B-q4f16_1-MLC");
    assert_eq!(n.backend().tier(), Some(ModelTier::Standard));

    // A request during the download keeps its template and waits in the harness queue.
    n.request(review_req(1));
    fake.reply(r#"{"type":"progress","pct":42.7,"text":"Fetching param cache[3/20]"}"#);
    n.poll();
    assert_eq!(n.backend().status(), BackendStatus::Loading { pct: 42 });
    assert_eq!(
        fake.sent_types(),
        ["detect", "load"],
        "no jobs before ready"
    );

    fake.reply(r#"{"type":"ready","model":"Qwen3-1.7B-q4f16_1-MLC"}"#);
    n.poll(); // backend becomes ready
    n.poll(); // harness submits
    let job = fake.sent().last().cloned().expect("job");
    assert_eq!(job["type"], "job");
    assert_eq!(job["id"], 1);
    assert!(job["schema"].is_object());
    assert!(matches!(n.backend().status(), BackendStatus::Busy { .. }));

    // Qwen3's empty think block is stripped before validation.
    let raw = serde_json::to_string(&format!("<think>\n\n</think>\n\n{GOOD}")).expect("json");
    fake.reply(&format!(
        r#"{{"type":"result","id":1,"raw":{raw},"ms":1500}}"#
    ));
    n.poll();
    let t = n.text(NarrationId(1)).expect("text");
    assert_eq!(t.source, Source::Model("Qwen3-1.7B-q4f16_1-MLC".into()));
    let s = n.backend().stats();
    assert_eq!((s.jobs, s.replies, s.errors), (1, 1, 0));
    assert!((s.avg_s() - 1.5).abs() < 1e-9);
    assert!(matches!(n.backend().status(), BackendStatus::Ready { .. }));
}

#[test]
fn no_webgpu_falls_back_to_templates_and_stops_the_worker() {
    let fake = Fake::default();
    let mut n = Narrator::new(WebLlmBackend::default());
    n.backend_mut()
        .enable_with_link(Box::new(FakeLink(fake.clone())));
    fake.reply(r#"{"type":"gpu","webgpu":false,"reason":"no WebGPU"}"#);
    n.poll();
    assert_eq!(
        n.backend().phase(),
        &Phase::Unavailable {
            reason: "no WebGPU".into()
        }
    );
    assert!(fake.dropped(), "worker terminated");
    assert!(
        n.backend().is_enabled(),
        "switch stays where the player put it"
    );
    n.request(review_req(3));
    n.poll();
    assert_eq!(
        n.text(NarrationId(3)).expect("text").source,
        Source::Template
    );
}

#[test]
fn tier_override_and_f32_weights() {
    let fake = Fake::default();
    let mut b = WebLlmBackend {
        tier_override: Some(ModelTier::Small),
        ..WebLlmBackend::default()
    };
    b.enable_with_link(Box::new(FakeLink(fake.clone())));
    fake.reply(r#"{"type":"gpu","webgpu":true,"f16":false,"max_storage_buffer_mb":4096}"#);
    b.poll();
    assert_eq!(fake.sent()[1]["model"], "Qwen3-0.6B-q4f32_1-MLC");
}

#[test]
fn worker_failure_mid_job_keeps_the_template() {
    let fake = Fake::default();
    let mut n = ready_narrator(&fake);
    n.request(review_req(5));
    n.poll();
    assert_eq!(n.backend().inflight(), 1);
    fake.reply(r#"{"type":"failed","reason":"narrator worker error: device lost"}"#);
    for _ in 0..3 {
        n.poll();
    }
    assert_eq!(
        n.text(NarrationId(5)).expect("text").source,
        Source::Template
    );
    assert_eq!(n.backend().inflight(), 0);
    assert_eq!(n.backend().stats().errors, 1);
    assert!(fake.dropped());
}

#[test]
fn error_reply_is_retried_once_by_the_harness() {
    let fake = Fake::default();
    let mut n = ready_narrator(&fake);
    n.request(review_req(6));
    n.poll();
    fake.reply(r#"{"type":"result","id":6,"error":"oom","ms":20}"#);
    n.poll(); // error collected, retry queued
    n.poll(); // retry submitted
    let jobs: Vec<_> = fake
        .sent()
        .into_iter()
        .filter(|v| v["type"] == "job")
        .collect();
    assert_eq!(jobs.len(), 2);
    assert_ne!(jobs[0]["seed"], jobs[1]["seed"], "retry uses another seed");
    let s = n.backend().stats();
    assert_eq!((s.jobs, s.submissions, s.errors), (1, 2, 1));
}

#[test]
fn pause_is_sent_once_per_change() {
    let fake = Fake::default();
    let mut n = ready_narrator(&fake);
    n.backend_mut().set_paused(true);
    n.backend_mut().set_paused(true);
    n.backend_mut().set_paused(false);
    assert_eq!(fake.sent_types(), ["detect", "load", "pause", "resume"]);
}

#[test]
fn disable_stops_and_fails_inflight() {
    let fake = Fake::default();
    let mut n = ready_narrator(&fake);
    n.request(review_req(8));
    n.poll();
    n.backend_mut().disable();
    assert!(fake.dropped());
    assert_eq!(n.backend().phase(), &Phase::Off);
    assert_eq!(n.backend().status(), BackendStatus::Unavailable);
    n.poll();
    assert_eq!(
        n.text(NarrationId(8)).expect("text").source,
        Source::Template
    );
    // A late reply from the dead worker is ignored.
    assert!(n.backend_mut().poll().is_empty());
}

#[test]
fn stray_and_malformed_messages_are_ignored() {
    let fake = Fake::default();
    let mut n = ready_narrator(&fake);
    fake.reply(r#"{"type":"result","id":99,"raw":"{}","ms":5}"#);
    fake.reply("garbage");
    fake.reply(r#"{"type":"progress","pct":10}"#);
    n.poll();
    assert!(matches!(n.backend().phase(), Phase::Ready { .. }));
    assert_eq!(n.backend().stats(), &JobStats::default());
}
