// SimBnB narrator worker (ticket NAR-2). Runs WebLLM on WebGPU off the main thread.
//
// Started by crates/narrator-webllm as a module worker. Messages in both directions are JSON
// strings with a "type" field; the Rust side (src/protocol.rs) is the reference.
//   in:  detect | load {model} | job {id, system, user, schema, max_tokens, temperature, seed}
//        | pause | resume
//   out: gpu {webgpu, f16, max_storage_buffer_mb, device_memory_gb, adapter, reason}
//        | progress {pct, text} | ready {model} | result {id, raw | error, ms} | failed {reason}
// The worker does not validate or strip <think> blocks; the Rust harness does that.

// Pinned build, same as spike/llm-bench. Change only together with a new bench run.
const WEBLLM_URL = "https://cdn.jsdelivr.net/npm/@mlc-ai/web-llm@0.2.89/+esm";

let webllm = null;
let engine = null;
let model = null;
let paused = false;
let busy = false;
const queue = [];

const send = (msg) => self.postMessage(JSON.stringify(msg));
const log = (...a) => console.log("[narrator-worker]", ...a);

async function detect() {
  const deviceMemory = typeof navigator.deviceMemory === "number" ? navigator.deviceMemory : null;
  if (!("gpu" in navigator) || !navigator.gpu) {
    return { webgpu: false, reason: "no WebGPU in this browser", device_memory_gb: deviceMemory };
  }
  let adapter = null;
  try {
    adapter = await navigator.gpu.requestAdapter({ powerPreference: "high-performance" });
  } catch (e) {
    return { webgpu: false, reason: `WebGPU adapter request failed: ${e}`, device_memory_gb: deviceMemory };
  }
  if (!adapter) {
    return { webgpu: false, reason: "no WebGPU adapter (GPU blocklisted or disabled)", device_memory_gb: deviceMemory };
  }
  const info = adapter.info || {};
  return {
    webgpu: true,
    f16: adapter.features.has("shader-f16"),
    max_storage_buffer_mb: Math.floor(adapter.limits.maxStorageBufferBindingSize / 2 ** 20),
    device_memory_gb: deviceMemory,
    adapter: [info.vendor, info.architecture].filter(Boolean).join(" ") || "unknown",
  };
}

async function load(id) {
  try {
    webllm ??= await import(WEBLLM_URL);
    const appConfig = {
      ...webllm.prebuiltAppConfig,
      cacheBackend: "caches" in self ? "cache" : "indexeddb",
    };
    if (!appConfig.model_list.some((m) => m.model_id === id)) {
      throw new Error(`model ${id} is not in WebLLM's prebuilt list`);
    }
    const t0 = performance.now();
    engine = await webllm.CreateMLCEngine(id, {
      appConfig,
      initProgressCallback: (p) => send({ type: "progress", pct: (p.progress ?? 0) * 100, text: p.text ?? "" }),
    });
    model = id;
    log(`loaded ${id} in ${((performance.now() - t0) / 1000).toFixed(1)} s`);
    send({ type: "ready", model: id });
    pump();
  } catch (e) {
    log("load failed", e);
    send({ type: "failed", reason: `could not load ${id}: ${e?.message ?? e}` });
  }
}

async function pump() {
  if (busy || paused || !engine || queue.length === 0) return;
  busy = true;
  const job = queue.shift();
  const t0 = performance.now();
  try {
    const r = await engine.chat.completions.create({
      messages: [
        { role: "system", content: job.system },
        { role: "user", content: job.user },
      ],
      temperature: job.temperature,
      max_tokens: job.max_tokens,
      seed: job.seed,
      response_format: { type: "json_object", schema: JSON.stringify(job.schema) },
      // Qwen3: no reasoning. It still emits an empty <think></think>, which Rust strips.
      ...(model.startsWith("Qwen3") ? { extra_body: { enable_thinking: false } } : {}),
    });
    await engine.resetChat();
    const ms = performance.now() - t0;
    const raw = r.choices?.[0]?.message?.content ?? "";
    log(`job ${job.id}: ${(ms / 1000).toFixed(2)} s, ${r.usage?.completion_tokens ?? "?"} tokens`);
    send({ type: "result", id: job.id, raw, ms });
  } catch (e) {
    const ms = performance.now() - t0;
    log(`job ${job.id} failed`, e);
    send({ type: "result", id: job.id, error: String(e?.message ?? e), ms });
  } finally {
    busy = false;
    pump();
  }
}

self.onmessage = async (event) => {
  let msg;
  try {
    msg = JSON.parse(event.data);
  } catch {
    return;
  }
  switch (msg.type) {
    case "detect": {
      const gpu = await detect();
      log(gpu.webgpu ? `WebGPU: ${gpu.adapter}, f16 ${gpu.f16}` : `no model: ${gpu.reason} → template fallback`);
      send({ type: "gpu", ...gpu });
      break;
    }
    case "load":
      load(msg.model);
      break;
    case "job":
      queue.push(msg);
      pump();
      break;
    case "pause":
      paused = true;
      break;
    case "resume":
      paused = false;
      pump();
      break;
    default:
      break;
  }
};
