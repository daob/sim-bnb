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

/// The harness around one backend.
pub struct Narrator<B: NarratorBackend> {
    backend: B,
    store: TextStore,
    queue: Vec<NarrationRequest>,
    inflight: BTreeMap<NarrationId, (NarrationRequest, u8)>,
    /// Max jobs in flight at once.
    pub max_inflight: usize,
}

impl<B: NarratorBackend> Narrator<B> {
    /// A narrator with an empty store.
    pub fn new(backend: B) -> Self {
        Narrator {
            backend,
            store: TextStore::default(),
            queue: Vec::new(),
            inflight: BTreeMap::new(),
            max_inflight: 2,
        }
    }

    /// Restore from a saved store.
    pub fn with_store(backend: B, store: TextStore) -> Self {
        let mut n = Narrator::new(backend);
        n.store = store;
        n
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
            self.queue.push(req);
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

    /// Pump: submit queued jobs by priority, collect and validate results.
    /// Call once per frame.
    pub fn poll(&mut self) {
        // Highest priority first, then earliest due; stable for equal keys.
        self.queue
            .sort_by(|a, b| b.priority.cmp(&a.priority).then(a.due.cmp(&b.due)));
        while self.inflight.len() < self.max_inflight && !self.queue.is_empty() {
            let req = self.queue.remove(0);
            if self.store.texts.get(&req.id).is_some_and(|t| t.seen) {
                continue;
            }
            self.backend.submit(job_for(&req, 0));
            self.inflight.insert(req.id, (req, 0));
        }
        let model = match self.backend.status() {
            BackendStatus::Ready { model } | BackendStatus::Busy { model } => model,
            _ => "unknown".into(),
        };
        for res in self.backend.poll() {
            let Some((req, attempt)) = self.inflight.remove(&res.id) else {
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
                None if attempt == 0 => {
                    self.backend.submit(job_for(&req, 1));
                    self.inflight.insert(req.id, (req, 1));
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

    #[test]
    fn invalid_model_text_falls_back_after_retry() {
        let mut n = Narrator::new(Fake(vec![], "not json".into()));
        n.request(review_req(1));
        for _ in 0..4 {
            n.poll();
        }
        assert_eq!(n.text(NarrationId(1)).unwrap().source, Source::Template);
    }
}
