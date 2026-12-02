//! Messages between the game and `web/narrator-worker.js`.
//!
//! Both directions are JSON strings with a `"type"` tag, so the protocol is plain serde and
//! tested natively. The worker ignores types it does not know; so does [`FromWorker::parse`].

use serde::{Deserialize, Serialize};

/// Game → worker.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToWorker {
    /// Check for WebGPU and report a [`FromWorker::Gpu`]. Loads nothing.
    Detect,
    /// Load WebLLM (pinned CDN build) and this model; reports progress, then ready or failed.
    Load {
        /// WebLLM model id, e.g. `"Qwen3-1.7B-q4f16_1-MLC"`.
        model: String,
    },
    /// Generate one text with JSON-schema decoding. The worker runs jobs one at a time.
    Job {
        /// Narration id (echoed back in the result).
        id: u32,
        /// System message.
        system: String,
        /// User message.
        user: String,
        /// JSON schema for grammar-constrained decoding.
        schema: serde_json::Value,
        /// Output token cap.
        max_tokens: u32,
        /// Sampling temperature.
        temperature: f32,
        /// Sampling seed (kept below 2^31 so JavaScript numbers hold it exactly).
        seed: u32,
    },
    /// Do not start queued jobs until [`ToWorker::Resume`] (the job on the GPU finishes).
    Pause,
    /// Start queued jobs again.
    Resume,
}

/// Worker → game.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FromWorker {
    /// Answer to [`ToWorker::Detect`].
    Gpu(GpuInfo),
    /// Download or load progress.
    Progress {
        /// 0–100.
        pct: f32,
        /// WebLLM's progress text.
        #[serde(default)]
        text: String,
    },
    /// The model is loaded and warm.
    Ready {
        /// Model id.
        model: String,
    },
    /// A finished job.
    Result {
        /// Narration id.
        id: u32,
        /// Model output, when generation succeeded.
        #[serde(default)]
        raw: Option<String>,
        /// Error text, when it did not.
        #[serde(default)]
        error: Option<String>,
        /// Wall time for the job in the worker, milliseconds.
        #[serde(default)]
        ms: f64,
    },
    /// Loading failed or the worker died. Templates only from now on.
    Failed {
        /// Why.
        reason: String,
    },
}

impl FromWorker {
    /// Parse one message; `None` for anything malformed or unknown.
    pub fn parse(s: &str) -> Option<FromWorker> {
        serde_json::from_str(s).ok()
    }
}

impl ToWorker {
    /// Serialise for `postMessage`.
    pub fn to_json(&self) -> String {
        // Serialising these plain structs cannot fail; fall back to a no-op message anyway.
        serde_json::to_string(self).unwrap_or_else(|_| r#"{"type":"noop"}"#.into())
    }
}

/// What the worker found out about the GPU.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct GpuInfo {
    /// `navigator.gpu` exists and an adapter was granted.
    pub webgpu: bool,
    /// Adapter supports `shader-f16` (q4f16 weights).
    #[serde(default)]
    pub f16: bool,
    /// `limits.maxStorageBufferBindingSize` in MiB.
    #[serde(default)]
    pub max_storage_buffer_mb: u32,
    /// `navigator.deviceMemory` in GB, where the browser reports it (Chrome caps it at 8).
    #[serde(default)]
    pub device_memory_gb: Option<f32>,
    /// Adapter vendor and architecture, for logs.
    #[serde(default)]
    pub adapter: String,
    /// Why there is no WebGPU, when there is none.
    #[serde(default)]
    pub reason: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_serialises_with_type_tag() {
        let j = ToWorker::Job {
            id: 7,
            system: "s".into(),
            user: "u".into(),
            schema: serde_json::json!({"type": "object"}),
            max_tokens: 120,
            temperature: 0.5,
            seed: 14,
        };
        let v: serde_json::Value = serde_json::from_str(&j.to_json()).expect("json");
        assert_eq!(v["type"], "job");
        assert_eq!(v["id"], 7);
        assert_eq!(v["schema"]["type"], "object");
        assert_eq!(ToWorker::Detect.to_json(), r#"{"type":"detect"}"#);
    }

    #[test]
    fn parses_worker_messages() {
        assert_eq!(
            FromWorker::parse(r#"{"type":"gpu","webgpu":false,"reason":"no navigator.gpu"}"#),
            Some(FromWorker::Gpu(GpuInfo {
                webgpu: false,
                reason: Some("no navigator.gpu".into()),
                ..GpuInfo::default()
            }))
        );
        assert_eq!(
            FromWorker::parse(r#"{"type":"result","id":3,"raw":"{}","ms":812.5}"#),
            Some(FromWorker::Result {
                id: 3,
                raw: Some("{}".into()),
                error: None,
                ms: 812.5
            })
        );
        assert_eq!(FromWorker::parse(r#"{"type":"hello"}"#), None);
        assert_eq!(FromWorker::parse("not json"), None);
    }
}
