//! Model tiers and the WebGPU feature check that picks one (architecture §6).

use crate::protocol::GpuInfo;

/// Model choices (architecture §6, spike results).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelTier {
    /// Qwen3 0.6B, about 330 MB.
    Small,
    /// Qwen3 1.7B, about 930 MB (default).
    Standard,
}

impl ModelTier {
    /// WebLLM model id with f16 weights (the spike's default).
    pub fn model_id(self) -> &'static str {
        self.model_id_for(true)
    }

    /// WebLLM model id for a GPU with or without `shader-f16` (q4f16 or q4f32 weights).
    pub fn model_id_for(self, f16: bool) -> &'static str {
        match (self, f16) {
            (ModelTier::Small, true) => "Qwen3-0.6B-q4f16_1-MLC",
            (ModelTier::Small, false) => "Qwen3-0.6B-q4f32_1-MLC",
            (ModelTier::Standard, true) => "Qwen3-1.7B-q4f16_1-MLC",
            (ModelTier::Standard, false) => "Qwen3-1.7B-q4f32_1-MLC",
        }
    }

    /// Short label for the UI.
    pub fn label(self) -> &'static str {
        match self {
            ModelTier::Small => "small",
            ModelTier::Standard => "standard",
        }
    }
}

/// Thresholds for [`TierRules::choose`]. First guesses from the spike; tune after the manual
/// WebGPU tests (see the NAR-2 PR).
#[derive(Debug, Clone, PartialEq)]
pub struct TierRules {
    /// Below this `maxStorageBufferBindingSize` (MiB) WebLLM cannot run: no model.
    pub min_storage_buffer_mb: u32,
    /// The standard model needs at least this much (MiB); otherwise small.
    pub standard_min_storage_buffer_mb: u32,
    /// The standard model needs at least this `navigator.deviceMemory` (GB) where reported.
    pub standard_min_device_memory_gb: f32,
    /// Without `shader-f16` the weights are q4f32 (about 1.5× the memory): use small.
    pub standard_needs_f16: bool,
}

impl Default for TierRules {
    fn default() -> Self {
        TierRules {
            min_storage_buffer_mb: 128,
            standard_min_storage_buffer_mb: 256,
            standard_min_device_memory_gb: 8.0,
            standard_needs_f16: true,
        }
    }
}

impl TierRules {
    /// The tier for this GPU, or `Err(reason)` when there should be no model at all.
    pub fn choose(&self, gpu: &GpuInfo) -> Result<ModelTier, String> {
        if !gpu.webgpu {
            return Err(gpu.reason.clone().unwrap_or_else(|| "no WebGPU".into()));
        }
        if gpu.max_storage_buffer_mb < self.min_storage_buffer_mb {
            return Err(format!(
                "GPU buffer limit {} MiB is too small",
                gpu.max_storage_buffer_mb
            ));
        }
        let low_memory = gpu
            .device_memory_gb
            .is_some_and(|gb| gb < self.standard_min_device_memory_gb);
        if low_memory
            || gpu.max_storage_buffer_mb < self.standard_min_storage_buffer_mb
            || (self.standard_needs_f16 && !gpu.f16)
        {
            Ok(ModelTier::Small)
        } else {
            Ok(ModelTier::Standard)
        }
    }
}

/// The player's (or tester's) choice from the page URL: `?ai=on|off|small|standard`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UrlChoice {
    /// Start with AI guests on, tier from the GPU check.
    On,
    /// Start with AI guests off.
    Off,
    /// Start on with this tier, skipping the tier rules (WebGPU is still required).
    Tier(ModelTier),
}

/// Parse `?ai=…` from a `location.search` string such as `"?seed=3&ai=small"`.
pub fn url_choice(search: &str) -> Option<UrlChoice> {
    let q = search.strip_prefix('?').unwrap_or(search);
    let value = q
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .find(|(k, _)| *k == "ai")
        .map(|(_, v)| v)?;
    match value {
        "on" | "1" => Some(UrlChoice::On),
        "off" | "0" => Some(UrlChoice::Off),
        "small" => Some(UrlChoice::Tier(ModelTier::Small)),
        "standard" => Some(UrlChoice::Tier(ModelTier::Standard)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gpu(f16: bool, buf: u32, mem: Option<f32>) -> GpuInfo {
        GpuInfo {
            webgpu: true,
            f16,
            max_storage_buffer_mb: buf,
            device_memory_gb: mem,
            ..GpuInfo::default()
        }
    }

    #[test]
    fn tiers_from_gpu_features() {
        let r = TierRules::default();
        assert!(r.choose(&GpuInfo::default()).is_err(), "no WebGPU → none");
        assert!(
            r.choose(&gpu(true, 64, None)).is_err(),
            "tiny buffers → none"
        );
        assert_eq!(
            r.choose(&gpu(true, 2048, Some(8.0))),
            Ok(ModelTier::Standard)
        );
        assert_eq!(
            r.choose(&gpu(true, 2048, None)),
            Ok(ModelTier::Standard),
            "unknown memory (Safari, Firefox) is not held against the device"
        );
        assert_eq!(r.choose(&gpu(true, 2048, Some(4.0))), Ok(ModelTier::Small));
        assert_eq!(r.choose(&gpu(true, 128, Some(8.0))), Ok(ModelTier::Small));
        assert_eq!(r.choose(&gpu(false, 2048, Some(8.0))), Ok(ModelTier::Small));
    }

    #[test]
    fn model_ids_follow_quantisation() {
        assert_eq!(ModelTier::Standard.model_id(), "Qwen3-1.7B-q4f16_1-MLC");
        assert_eq!(
            ModelTier::Small.model_id_for(false),
            "Qwen3-0.6B-q4f32_1-MLC"
        );
    }

    #[test]
    fn parses_url_choice() {
        assert_eq!(url_choice("?ai=on"), Some(UrlChoice::On));
        assert_eq!(
            url_choice("?seed=2&ai=small"),
            Some(UrlChoice::Tier(ModelTier::Small))
        );
        assert_eq!(url_choice("?ai=off"), Some(UrlChoice::Off));
        assert_eq!(url_choice(""), None);
        assert_eq!(url_choice("?ai=maybe"), None);
        assert_eq!(url_choice("?air=on"), None);
    }
}
