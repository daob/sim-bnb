//! # narrator
//!
//! Turns the simulation's [`NarrationRequest`]s into text. The simulation decides every fact;
//! this crate only writes words, and nothing here can change game state.
//!
//! Flow for each request (architecture §5.3):
//! 1. A template text is stored immediately, so the game always has words.
//! 2. If a model backend is ready, a [`NarrationJob`] is built from the card
//!    ([`prompt`], [`schema`]) and submitted.
//! 3. The result is parsed and checked by [`validate`]. On failure, one retry at lower
//!    temperature with another seed; then the template stays.
//! 4. Accepted model text replaces the template only if the player has not seen it yet.
//!
//! Backends implement [`NarratorBackend`]. [`TemplateBackend`] is always available; the
//! WebLLM backend lives in `narrator-webllm`.

pub mod harness;
pub mod lexicon;
pub mod prompt;
pub mod schema;
pub mod templates;
pub mod validate;

pub use harness::Narrator;
use serde::{Deserialize, Serialize};
use sim_core::ids::NarrationId;
pub use sim_core::narration::{NarrationCard, NarrationRequest};

/// Generated or template text for one request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NarrationText {
    /// Title, subject or headline, where the kind has one.
    pub title: Option<String>,
    /// Main text.
    pub body: String,
}

/// Where a text came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    /// A hand-written template.
    Template,
    /// A model, by id (e.g. `"Qwen3-1.7B-q4f16_1-MLC"`).
    Model(String),
}

/// One job for a backend: everything it needs, nothing it could misuse.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NarrationJob {
    /// Request id.
    pub id: NarrationId,
    /// System message (fixed per kind, ~80 tokens).
    pub system: String,
    /// User message: the guest card as short lines (~100 tokens).
    pub user: String,
    /// JSON schema for grammar-constrained decoding.
    pub schema: serde_json::Value,
    /// Output token cap.
    pub max_tokens: u32,
    /// Sampling temperature.
    pub temperature: f32,
    /// Sampling seed.
    pub seed: u64,
}

/// A backend's answer: the raw JSON text, or an error.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NarrationResult {
    /// Request id.
    pub id: NarrationId,
    /// Raw model output (JSON) or an error message.
    pub raw: Result<String, String>,
}

/// Backend availability.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BackendStatus {
    /// No model (no WebGPU, or the player said no). Templates only.
    Unavailable,
    /// Downloading or loading weights, 0–100.
    Loading {
        /// Progress percentage.
        pct: u8,
    },
    /// Ready.
    Ready {
        /// Model id.
        model: String,
    },
    /// Ready but working; more jobs will queue.
    Busy {
        /// Model id.
        model: String,
    },
}

/// A text generator. Non-blocking: `submit` enqueues, `poll` returns finished jobs.
pub trait NarratorBackend {
    /// Enqueue a job.
    fn submit(&mut self, job: NarrationJob);
    /// Finished jobs since the last poll.
    fn poll(&mut self) -> Vec<NarrationResult>;
    /// Current status.
    fn status(&self) -> BackendStatus;
}

/// The always-available backend: no model. The harness already stores templates, so this
/// backend never receives jobs; it exists so the game can run with "AI guests" off.
#[derive(Debug, Default, Clone)]
pub struct TemplateBackend;

impl NarratorBackend for TemplateBackend {
    fn submit(&mut self, _job: NarrationJob) {}
    fn poll(&mut self) -> Vec<NarrationResult> {
        Vec::new()
    }
    fn status(&self) -> BackendStatus {
        BackendStatus::Unavailable
    }
}
