//! The narrator harness: queue, retry, validation, fallback and the text store.

use crate::{
    BackendStatus, NarrationJob, NarrationRequest, NarrationText, NarratorBackend, Source, prompt,
    schema, templates, validate,
};
use serde::{Deserialize, Serialize};
use sim_core::ids::NarrationId;
use std::collections::BTreeMap;

/// A stored text and whether the player has seen it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Narrated {
    /// The text.
    pub text: NarrationText,
    /// Where it came from.
    pub source: Source,
    /// Shown to the player (then it is never replaced).
    pub seen: bool,
}

/// Saved narrator state: all texts by request id. Goes into the save file, so a loaded game
/// never re-runs the model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct TextStore {
    /// Texts by id.
    pub texts: BTreeMap<NarrationId, Narrated>,
}

struct Inflight {
    req: NarrationRequest,
    attempt: u8,
    since: u64,
}

/// The harness around one backend.
pub struct Narrator<B: NarratorBackend> {
    backend: B,
    store: TextStore,
    queue: Vec<(NarrationRequest, u8)>,
    inflight: BTreeMap<NarrationId, Inflight>,
    polls: u64,
    /// Max jobs in flight at once.
    pub max_inflight: usize,
    /// Polls after which an unanswered job is given up (template stays).
    pub job_timeout_polls: u64,
}

impl<B: NarratorBackend> Narrator<B> {
    /// A narrator with an empty store.
    pub fn new(backend: B) -> Self {
        Narrator {
            backend,
            store: TextStore::default(),
            queue: Vec::new(),
            inflight: BTreeMap::new(),
            polls: 0,
            max_inflight: 2,
            job_timeout_polls: 60 * 30,
        }
    }

    /// Restore from a saved store.
    pub fn with_store(backend: B, store: TextStore) -> Self {
        let mut n = Narrator::new(backend);
        n.store = store;
        n
    }

    /// Switch to a loaded game's store (SAV-1), keeping the backend (and a loaded model).
    /// Queued and in-flight work belonged to the previous game and is dropped.
    pub fn restore(&mut self, store: TextStore) {
        self.store = store;
        self.queue.clear();
        self.inflight.clear();
    }

    /// The backend.
    pub fn backend(&self) -> &B {
        &self.backend
    }

    /// Mutable backend (to change settings or start downloads).
    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }

    /// The text store (for saving).
    pub fn store(&self) -> &TextStore {
        &self.store
    }

    /// Accept a request: store the template text now, queue model work if possible.
    pub fn request(&mut self, req: NarrationRequest) {
        if self.store.texts.contains_key(&req.id) {
            return;
        }
        let text = templates::render(&req.card, req.id.0 as u64);
        self.store.texts.insert(
            req.id,
            Narrated {
                text,
                source: Source::Template,
                seen: false,
            },
        );
        if !matches!(self.backend.status(), BackendStatus::Unavailable) {
            self.queue.push((req, 0));
        }
    }

    /// Text for an id, if any.
    pub fn text(&self, id: NarrationId) -> Option<&Narrated> {
        self.store.texts.get(&id)
    }

    /// Mark a text as seen: it will no longer be replaced.
    pub fn mark_seen(&mut self, id: NarrationId) {
        if let Some(t) = self.store.texts.get_mut(&id) {
            t.seen = true;
        }
    }

    fn is_seen(&self, id: NarrationId) -> bool {
        self.store.texts.get(&id).is_some_and(|t| t.seen)
    }

    /// Pump: give up on stale jobs, submit queued jobs by priority (only when the backend is
    /// ready), collect and validate results. Call once per frame.
    pub fn poll(&mut self) {
        self.polls += 1;
        let now = self.polls;
        let timeout = self.job_timeout_polls;
        self.inflight.retain(|_, j| now - j.since < timeout);

        let model = match self.backend.status() {
            BackendStatus::Ready { model } | BackendStatus::Busy { model } => Some(model),
            _ => None,
        };
        if model.is_some() {
            // Retries first, then highest priority, then earliest due.
            self.queue.sort_by(|a, b| {
                b.1.cmp(&a.1)
                    .then(b.0.priority.cmp(&a.0.priority))
                    .then(a.0.due.cmp(&b.0.due))
            });
            while self.inflight.len() < self.max_inflight && !self.queue.is_empty() {
                let (req, attempt) = self.queue.remove(0);
                if self.is_seen(req.id) {
                    continue;
                }
                self.backend.submit(job_for(&req, attempt));
                self.inflight.insert(
                    req.id,
                    Inflight {
                        req,
                        attempt,
                        since: now,
                    },
                );
            }
        }
        let model = model.unwrap_or_else(|| "unknown".into());
        for res in self.backend.poll() {
            let Some(Inflight { req, attempt, .. }) = self.inflight.remove(&res.id) else {
                continue;
            };
            let accepted = res
                .raw
                .ok()
                .and_then(|raw| validate::parse_and_check(&req.card, &raw).ok());
            match accepted {
                Some(text) => {
                    if let Some(slot) = self.store.texts.get_mut(&req.id)
                        && !slot.seen
                    {
                        slot.text = text;
                        slot.source = Source::Model(model.clone());
                    }
                }
                None if attempt == 0 && !self.is_seen(req.id) => {
                    // Retry goes back through the queue so it respects max_inflight.
                    self.queue.push((req, 1));
                }
                None => {} // keep the template
            }
        }
    }
}

/// Build the job for a request; attempt 1 is the lower-temperature retry with a new seed.
pub fn job_for(req: &NarrationRequest, attempt: u8) -> NarrationJob {
    let (system, user) = prompt::build(&req.card);
    NarrationJob {
        id: req.id,
        system,
        user,
        schema: schema::for_card(&req.card),
        max_tokens: 120,
        temperature: if attempt == 0 { 0.7 } else { 0.4 },
        seed: req.id.0 as u64 * 2 + attempt as u64,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NarrationResult, TemplateBackend};
    use sim_core::domain::guests::{Archetype, Lang};
    use sim_core::domain::stay::FactTag;
    use sim_core::ids::{BookingId, GuestId};
    use sim_core::narration::{GuestFacts, NarrationCard, Priority, ScoreBand};
    use sim_core::time::Tick;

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

    #[test]
    fn template_text_is_always_there() {
        let mut n = Narrator::new(TemplateBackend);
        n.request(review_req(5));
        n.poll();
        let t = n.text(NarrationId(5)).expect("text");
        assert_eq!(t.source, Source::Template);
        assert!(!t.text.body.is_empty());
    }

    /// A fake backend that returns a fixed answer.
    struct Fake(Vec<NarrationResult>, String);
    impl NarratorBackend for Fake {
        fn submit(&mut self, job: NarrationJob) {
            self.0.push(NarrationResult {
                id: job.id,
                raw: Ok(self.1.clone()),
            });
        }
        fn poll(&mut self) -> Vec<NarrationResult> {
            std::mem::take(&mut self.0)
        }
        fn status(&self) -> BackendStatus {
            BackendStatus::Ready {
                model: "fake".into(),
            }
        }
    }

    #[test]
    fn valid_model_text_replaces_unseen_template() {
        let good = r#"{"title":"Quiet work trip","body":"Fast wifi made work easy, though the walls are a bit thin. Ilse would stay again."}"#;
        let mut n = Narrator::new(Fake(vec![], good.into()));
        n.request(review_req(1));
        n.poll(); // submit
        n.poll(); // collect
        assert_eq!(
            n.text(NarrationId(1)).unwrap().source,
            Source::Model("fake".into())
        );
    }

    /// A backend that accepts jobs and never answers.
    struct Silent(usize);
    impl NarratorBackend for Silent {
        fn submit(&mut self, _job: NarrationJob) {
            self.0 += 1;
        }
        fn poll(&mut self) -> Vec<NarrationResult> {
            Vec::new()
        }
        fn status(&self) -> BackendStatus {
            BackendStatus::Ready {
                model: "silent".into(),
            }
        }
    }

    #[test]
    fn unanswered_jobs_time_out_and_free_slots() {
        let mut n = Narrator::new(Silent(0));
        n.job_timeout_polls = 3;
        for id in 1..=4 {
            n.request(review_req(id));
        }
        n.poll();
        assert_eq!(n.backend().0, 2, "max_inflight caps submissions");
        for _ in 0..4 {
            n.poll();
        }
        assert_eq!(n.backend().0, 4, "slots freed after timeout");
    }

    #[test]
    fn invalid_model_text_falls_back_after_retry() {
        let mut n = Narrator::new(Fake(vec![], "not json".into()));
        n.request(review_req(1));
        for _ in 0..4 {
            n.poll();
        }
        assert_eq!(n.text(NarrationId(1)).unwrap().source, Source::Template);
    }

    #[test]
    fn restore_swaps_the_store_and_drops_old_work() {
        let mut n = Narrator::new(Silent(0));
        n.request(review_req(1));
        n.request(review_req(2));
        n.request(review_req(3));
        n.poll();
        let mut saved = TextStore::default();
        saved
            .texts
            .insert(NarrationId(9), n.text(NarrationId(1)).unwrap().clone());
        n.restore(saved.clone());
        assert_eq!(n.store(), &saved);
        n.poll();
        assert_eq!(n.backend().0, 2, "the queued third job was dropped");
        n.request(review_req(4));
        n.poll();
        assert_eq!(n.backend().0, 3, "in-flight slots were freed");
    }
}
