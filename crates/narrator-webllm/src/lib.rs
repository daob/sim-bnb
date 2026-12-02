//! # narrator-webllm
//!
//! A [`NarratorBackend`] that talks to WebLLM running in a Web Worker (ticket NAR-2).
//!
//! Plan:
//! * `web/narrator-worker.js` loads WebLLM 0.2.89 (pinned, as in `spike/llm-bench`) and the
//!   chosen model (Qwen3 1.7B default, Qwen3 0.6B small tier), strips empty `<think>` blocks,
//!   and answers `{id, system, user, schema, max_tokens, temperature, seed}` messages with
//!   `{id, raw}` using JSON-schema mode.
//! * This crate posts jobs with `wasm-bindgen`/`web-sys` and buffers replies for `poll`.
//! * Device tier: no WebGPU → [`BackendStatus::Unavailable`] and the game stays on templates.
//!
//! On non-wasm targets it compiles to a backend that is always unavailable, so the
//! workspace builds and tests natively.

use narrator::{BackendStatus, NarrationJob, NarrationResult, NarratorBackend};

/// Model choices (architecture §6, spike results).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelTier {
    /// Qwen3 0.6B, about 330 MB.
    Small,
    /// Qwen3 1.7B, about 930 MB (default).
    Standard,
}

impl ModelTier {
    /// WebLLM model id.
    pub fn model_id(self) -> &'static str {
        match self {
            ModelTier::Small => "Qwen3-0.6B-q4f16_1-MLC",
            ModelTier::Standard => "Qwen3-1.7B-q4f16_1-MLC",
        }
    }
}

/// The WebLLM backend. Foundation stub: always unavailable until NAR-2.
#[derive(Debug, Clone)]
pub struct WebLlmBackend {
    /// Chosen tier.
    pub tier: ModelTier,
}

impl Default for WebLlmBackend {
    fn default() -> Self {
        WebLlmBackend {
            tier: ModelTier::Standard,
        }
    }
}

impl NarratorBackend for WebLlmBackend {
    fn submit(&mut self, _job: NarrationJob) {}
    fn poll(&mut self) -> Vec<NarrationResult> {
        Vec::new()
    }
    fn status(&self) -> BackendStatus {
        BackendStatus::Unavailable
    }
}
