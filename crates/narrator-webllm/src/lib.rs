//! # narrator-webllm
//!
//! A [`NarratorBackend`] that runs WebLLM in a Web Worker (ticket NAR-2). The `narrator`
//! harness drives it unchanged: queue, timeouts, retry, validation and template fallback all
//! stay in [`narrator::Narrator`]; this crate only moves jobs to the GPU and back.
//!
//! * `web/narrator-worker.js` checks for WebGPU, loads WebLLM 0.2.89 from the pinned CDN URL
//!   (as in `spike/llm-bench`) and the chosen model, and answers jobs with JSON-schema decoding
//!   one at a time. Messages are JSON strings, see [`protocol`].
//! * [`tier`] picks the model from the GPU's features: no WebGPU → no model (templates only),
//!   otherwise Qwen3 1.7B (standard) or Qwen3 0.6B (small).
//! * [`gpu_share`] holds inference back while frame time is over budget.
//!
//! Nothing starts until [`WebLlmBackend::enable`] (the "AI guests" switch). On non-wasm
//! targets `enable` reports [`Phase::Unavailable`], so the workspace builds and tests natively.

pub mod gpu_share;
pub mod protocol;
pub mod tier;
#[cfg(target_arch = "wasm32")]
mod worker;

pub use gpu_share::{FrameGovernor, GpuBudget, GpuShare};
pub use tier::{ModelTier, TierRules, UrlChoice};

use narrator::validate::strip_think;
use narrator::{BackendStatus, NarrationJob, NarrationResult, NarratorBackend};
use protocol::{FromWorker, GpuInfo, ToWorker};
use sim_core::ids::NarrationId;
use std::collections::BTreeSet;

/// A message channel to the worker. The browser one is a Web Worker; tests use a fake.
/// Dropping the link stops the worker.
pub trait Link: Send + Sync {
    /// Send one JSON message.
    fn post(&mut self, msg: &str);
    /// Messages received since the last call.
    fn drain(&mut self) -> Vec<String>;
}

/// Where the backend is in its life cycle (for the UI).
#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    /// AI guests switched off.
    Off,
    /// Waiting for the worker's WebGPU check.
    Detecting,
    /// Downloading or loading the model.
    Loading {
        /// 0–100.
        pct: u8,
        /// WebLLM's progress text.
        text: String,
    },
    /// Model loaded.
    Ready {
        /// Model id.
        model: String,
    },
    /// No model on this device or the load failed. Templates only.
    Unavailable {
        /// Why, for the UI tooltip.
        reason: String,
    },
}

/// Counters for the manual test plan (time per review, fallback rate).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct JobStats {
    /// Distinct narration ids sent to the model (a retry counts once).
    pub jobs: u32,
    /// Jobs sent, retries included.
    pub submissions: u32,
    /// Replies with text.
    pub replies: u32,
    /// Replies with an error, or jobs dropped because the worker went away.
    pub errors: u32,
    /// Summed worker wall time of all replies, ms.
    pub total_ms: f64,
    /// Worker wall time of the last reply, ms.
    pub last_ms: f64,
}

impl JobStats {
    /// Mean worker time per reply, seconds.
    pub fn avg_s(&self) -> f64 {
        let n = self.replies + self.errors;
        if n == 0 {
            0.0
        } else {
            self.total_ms / n as f64 / 1000.0
        }
    }
}

/// The WebLLM backend.
pub struct WebLlmBackend {
    /// Tier rules for the GPU check.
    pub rules: TierRules,
    /// Forced tier (from `?ai=small|standard`), skipping [`TierRules`].
    pub tier_override: Option<ModelTier>,
    tier: Option<ModelTier>,
    enabled: bool,
    phase: Phase,
    link: Option<Box<dyn Link>>,
    inflight: BTreeSet<u32>,
    ids: BTreeSet<u32>,
    results: Vec<NarrationResult>,
    paused: bool,
    stats: JobStats,
}

impl Default for WebLlmBackend {
    fn default() -> Self {
        WebLlmBackend {
            rules: TierRules::default(),
            tier_override: None,
            tier: None,
            enabled: false,
            phase: Phase::Off,
            link: None,
            inflight: BTreeSet::new(),
            ids: BTreeSet::new(),
            results: Vec::new(),
            paused: false,
            stats: JobStats::default(),
        }
    }
}

impl WebLlmBackend {
    /// A backend set up from the page URL (`?ai=on|off|small|standard`); off by default and
    /// always off on native builds.
    pub fn from_page() -> Self {
        #[cfg_attr(not(target_arch = "wasm32"), allow(unused_mut))]
        let mut b = WebLlmBackend::default();
        #[cfg(target_arch = "wasm32")]
        match worker::location_search()
            .as_deref()
            .and_then(tier::url_choice)
        {
            Some(UrlChoice::On) => b.enable(),
            Some(UrlChoice::Tier(t)) => {
                b.tier_override = Some(t);
                b.enable();
            }
            Some(UrlChoice::Off) | None => {}
        }
        b
    }

    /// Switch AI guests on: start the worker and the WebGPU check. The download starts when
    /// the check passes. Does nothing if already on.
    pub fn enable(&mut self) {
        if self.enabled {
            return;
        }
        #[cfg(target_arch = "wasm32")]
        let link = worker::spawn().map(|l| Box::new(l) as Box<dyn Link>);
        #[cfg(not(target_arch = "wasm32"))]
        let link: Result<Box<dyn Link>, String> =
            Err("the AI model needs the browser build".into());
        match link {
            Ok(link) => self.enable_with_link(link),
            Err(reason) => {
                self.enabled = true;
                self.unavailable(reason);
            }
        }
    }

    /// Switch on with a given link (another host, or tests).
    pub fn enable_with_link(&mut self, link: Box<dyn Link>) {
        self.enabled = true;
        self.link = Some(link);
        self.phase = Phase::Detecting;
        self.send(&ToWorker::Detect);
        if self.paused {
            self.send(&ToWorker::Pause);
        }
        #[cfg(target_arch = "wasm32")]
        worker::persist_storage();
    }

    /// Switch AI guests off: stop the worker. Jobs in flight come back as errors, so the
    /// harness keeps their templates.
    pub fn disable(&mut self) {
        self.drop_link("AI guests switched off");
        self.enabled = false;
        self.phase = Phase::Off;
        self.tier = None;
    }

    /// The switch position.
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Life-cycle phase.
    pub fn phase(&self) -> &Phase {
        &self.phase
    }

    /// The chosen tier, once the GPU check has passed.
    pub fn tier(&self) -> Option<ModelTier> {
        self.tier
    }

    /// Job counters.
    pub fn stats(&self) -> &JobStats {
        &self.stats
    }

    /// Jobs sent and not yet answered.
    pub fn inflight(&self) -> usize {
        self.inflight.len()
    }

    /// Hold queued jobs in the worker (GPU sharing). The job already running finishes.
    pub fn set_paused(&mut self, paused: bool) {
        if self.paused != paused {
            self.paused = paused;
            self.send(if paused {
                &ToWorker::Pause
            } else {
                &ToWorker::Resume
            });
        }
    }

    /// Worker queue is held.
    pub fn is_paused(&self) -> bool {
        self.paused
    }

    fn send(&mut self, msg: &ToWorker) {
        if let Some(link) = &mut self.link {
            link.post(&msg.to_json());
        }
    }

    /// Stop the worker; anything in flight fails so the harness can move on.
    fn drop_link(&mut self, reason: &str) {
        self.link = None;
        for id in std::mem::take(&mut self.inflight) {
            self.stats.errors += 1;
            self.results.push(NarrationResult {
                id: NarrationId(id),
                raw: Err(reason.to_string()),
            });
        }
    }

    fn unavailable(&mut self, reason: String) {
        log(&format!(
            "[narrator] AI guests unavailable ({reason}); using templates"
        ));
        self.drop_link(&reason);
        self.phase = Phase::Unavailable { reason };
    }

    fn on_gpu(&mut self, gpu: GpuInfo) {
        let choice = match self.tier_override {
            Some(t) if gpu.webgpu => Ok(t),
            _ => self.rules.choose(&gpu),
        };
        match choice {
            Ok(tier) => {
                let model = tier.model_id_for(gpu.f16).to_string();
                log(&format!(
                    "[narrator] GPU {} (f16 {}, buffers {} MiB): {} tier, {model}",
                    gpu.adapter,
                    gpu.f16,
                    gpu.max_storage_buffer_mb,
                    tier.label()
                ));
                self.tier = Some(tier);
                self.phase = Phase::Loading {
                    pct: 0,
                    text: format!("downloading {model}"),
                };
                self.send(&ToWorker::Load { model });
            }
            Err(reason) => self.unavailable(reason),
        }
    }

    fn handle(&mut self, msg: FromWorker) {
        match msg {
            FromWorker::Gpu(gpu) => {
                if self.phase == Phase::Detecting {
                    self.on_gpu(gpu);
                }
            }
            FromWorker::Progress { pct, text } => {
                if matches!(self.phase, Phase::Detecting | Phase::Loading { .. }) {
                    let pct = if pct.is_finite() {
                        pct.clamp(0.0, 100.0) as u8
                    } else {
                        0
                    };
                    self.phase = Phase::Loading { pct, text };
                }
            }
            FromWorker::Ready { model } => {
                log(&format!("[narrator] {model} ready"));
                self.phase = Phase::Ready { model };
            }
            FromWorker::Result { id, raw, error, ms } => {
                if !self.inflight.remove(&id) {
                    return;
                }
                let ms = if ms.is_finite() { ms.max(0.0) } else { 0.0 };
                self.stats.total_ms += ms;
                self.stats.last_ms = ms;
                let raw = match (raw, error) {
                    (Some(raw), _) => {
                        self.stats.replies += 1;
                        Ok(strip_think(&raw).to_string())
                    }
                    (None, e) => {
                        self.stats.errors += 1;
                        Err(e.unwrap_or_else(|| "empty reply".into()))
                    }
                };
                self.results.push(NarrationResult {
                    id: NarrationId(id),
                    raw,
                });
            }
            FromWorker::Failed { reason } => self.unavailable(reason),
        }
    }
}

impl NarratorBackend for WebLlmBackend {
    fn submit(&mut self, job: NarrationJob) {
        let id = job.id.0;
        if !matches!(self.phase, Phase::Ready { .. }) || self.link.is_none() {
            self.results.push(NarrationResult {
                id: job.id,
                raw: Err("model not ready".into()),
            });
            return;
        }
        self.inflight.insert(id);
        self.stats.submissions += 1;
        if self.ids.insert(id) {
            self.stats.jobs += 1;
        }
        self.send(&ToWorker::Job {
            id,
            system: job.system,
            user: job.user,
            schema: job.schema,
            max_tokens: job.max_tokens,
            temperature: job.temperature,
            seed: (job.seed & 0x7fff_ffff) as u32,
        });
    }

    fn poll(&mut self) -> Vec<NarrationResult> {
        let inbox = self.link.as_mut().map(|l| l.drain()).unwrap_or_default();
        for msg in inbox.iter().filter_map(|s| FromWorker::parse(s)) {
            self.handle(msg);
        }
        std::mem::take(&mut self.results)
    }

    fn status(&self) -> BackendStatus {
        match &self.phase {
            Phase::Off | Phase::Unavailable { .. } => BackendStatus::Unavailable,
            Phase::Detecting => BackendStatus::Loading { pct: 0 },
            Phase::Loading { pct, .. } => BackendStatus::Loading { pct: *pct },
            Phase::Ready { model } if self.inflight.is_empty() => BackendStatus::Ready {
                model: model.clone(),
            },
            Phase::Ready { model } => BackendStatus::Busy {
                model: model.clone(),
            },
        }
    }
}

fn log(msg: &str) {
    #[cfg(target_arch = "wasm32")]
    worker::console_log(msg);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = msg;
}

#[cfg(test)]
mod tests;
