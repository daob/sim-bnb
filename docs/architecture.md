# SimBnB architecture

Status: draft, December 2026. Companion to [research.md](research.md) (game hooks) and the browser spike in [`spike/llm-bench`](../spike/llm-bench).

## 1. Goals and constraints

- **Runs in the browser**, written in Rust and compiled to WebAssembly. A native desktop build should stay possible without a rewrite.
- **A small open language model runs on the player's GPU** and writes guest text: reviews, chat lines, life stories, answers about the area, event flavour. No server, no API key, no per-player cost.
- **The game must be fully playable without the model.** Some browsers have no WebGPU, some players will not want a 400 MB+ download, and small models fail sometimes.
- **The simulation is deterministic.** Same seed and same player inputs give the same game. That makes balancing, testing, replays and bug reports possible.

## 2. The core rule: the engine decides, the model narrates

Every number and every state change comes from Rust game rules. The model only turns facts the engine already decided into prose.

```
 sim-core decides                         narrator writes
 ─────────────────                        ───────────────
 Greg, 2 nights, 2★                       "Lukewarm showers and a grumpy
 complaint: boiler broke (event #41)  ──▶  boiler, but the host was kind…"
 highlight: friendly host
```

Consequences:

- Model output never feeds back into game state. A hallucinated review cannot change the star average, cash or reputation.
- If the model fails, we lose flavour, not correctness. A template fills the slot.
- Text can be generated late or ahead of time, because the facts are fixed.

## 3. System overview

```mermaid
flowchart LR
  subgraph main["Main thread (wasm)"]
    UI[Frontend: Bevy + bevy_egui] --> Core[sim-core: deterministic rules]
    Core -->|NarrationRequest events| Nar[narrator: harness]
    Nar -->|text by request id| UI
  end
  subgraph worker["Web Worker"]
    Nar -- postMessage --> LLM[WebLLM engine on WebGPU]
  end
  Content[(sim-content: data tables)] --> Core
  Content --> Nar
  Save[(IndexedDB: saves + text cache)] <--> Core
  Save <--> Nar
  Cache[(Cache API: model weights)] --> LLM
```

### Crates (Cargo workspace)

| Crate | Role | Depends on |
|---|---|---|
| `sim-core` | Pure game rules: time, bookings, guests, money, house, family, reputation, compliance, events. No I/O, no rendering, no randomness except a seeded RNG passed in. | `serde`, `rand_chacha` |
| `sim-content` | Data: guest archetypes, event deck, local facts (Diemen, Amsterdam), prices and tax rates per scenario. RON/TOML files, loaded at startup. | `serde` |
| `narrator` | The LLM harness: request queue, prompt building from guest cards, JSON schemas, validation, templates, text cache, backend trait. | `sim-core` types, `serde_json` |
| `narrator-webllm` | Backend that talks to WebLLM in a Web Worker through `wasm-bindgen`. | `narrator`, `web-sys`, `js-sys` |
| `game` | Frontend binary: rendering, input, UI panels, wiring. | everything above |

`sim-core` and `narrator` have no web dependencies, so they test with plain `cargo test` and can run headless (balancing scripts, CI).

## 4. Simulation core

- **Time:** fixed day ticks, each split into phases (morning breakfast, day, check-in window, night). The player sets prices and plans tasks; the engine resolves a day. Speed controls run several days per frame.
- **State:** plain Rust structs (`World`, `House`, `Room`, `Guest`, `Booking`, `Ledger`, `Family`, `Neighbourhood`), not an ECS. The rules are table-like and easier to test this way. The frontend reads snapshots.
- **Money:** integer euro cents (`i64`). No floats in the ledger, so tax and VAT lines always add up.
- **Randomness:** one `ChaCha8Rng` per subsystem, derived from the save seed. Floats are allowed for demand curves and moods, because wasm floats are deterministic for basic arithmetic, but they go through a small set of helpers so we can switch to fixed-point if needed.
- **Events:** the event deck from research §10.3 lives in `sim-content`. Each event has conditions, weights and effects. When an event or a guest outcome needs prose, the core emits a `NarrationRequest`.
- **Reviews:** star rating is computed at checkout from room quality, cleanliness, price vs value, incidents, host attention and guest archetype expectations. The core picks the top highlight and the top complaint from what actually happened during the stay. Real platforms show reviews days after checkout; we copy that, which hides model latency for free.

## 5. The narrator (LLM harness)

### 5.1 Jobs

| Job | Input (engine facts) | Output schema | Timing |
|---|---|---|---|
| Guest review | guest card + stay facts + stars + highlight + complaint | `{title, body}` | after checkout, shown 1 to 5 game days later |
| Guest bio / life story | archetype, origin, trip purpose, party | `{bio, quirk}` | at booking, before arrival |
| Small talk line | guest card + current mood + one recent fact | `{line}` | pre-generated pool per guest |
| Area question | guest interest + 3 matching facts from the local-facts table | `{question, host_hint}` | pre-generated at check-in |
| Event flavour | event id + affected people | `{headline, text}` | when the event fires; template first, swap in when ready |
| Neighbour / municipality letters | complaint type, severity | `{subject, body}` | when the event fires |

Questions about the area are grounded. The model only rephrases facts from `sim-content` (museums, Diemerpark, Ziggo Dome, metro lines). It never answers from its own knowledge, so it cannot invent opening hours or places.

### 5.2 Guest cards keep the context small

Each prompt is a fixed system message (about 80 tokens) plus a guest card of 6 to 10 short lines (about 100 tokens). Output is capped at about 120 tokens. With a 1k to 4k context window we never need chat history. Each request starts fresh, which also stops drift and prompt leakage between guests.

### 5.3 Guardrails, in order

1. **Structured input only.** Prompts are built from enums and table strings, not free text. If we later let the player type to guests, that text is length-limited, stripped and placed in a quoted field. It still cannot change state.
2. **Grammar-constrained decoding.** WebLLM's JSON-schema mode (XGrammar) forces valid JSON with the right keys and length limits.
3. **Validation in Rust.** Parse; check length; check a blocklist (slurs, "AI", star counts, URLs); check consistency (no new complaints when the engine said none, sentiment roughly matches stars, only allowed proper nouns).
4. **One retry** at lower temperature with a different seed.
5. **Template fallback.** Every job has hand-written templates with slots, so the game always has text.
6. **Store, do not regenerate.** Accepted text goes into the save file by request id. Loading a save never re-runs the model, so a save always reads the same.

### 5.4 Backend trait

```rust
pub trait NarratorBackend {
    /// Non-blocking: enqueue a job. Results arrive via `poll`.
    fn submit(&mut self, job: NarrationJob);
    fn poll(&mut self) -> Vec<NarrationResult>;
    fn status(&self) -> BackendStatus; // Unavailable | Downloading{pct} | Ready{model} | Busy
}
```

Backends: `TemplateBackend` (always there), `WebLlmBackend` (browser), and later a native one (llama.cpp or `mistral.rs`) for a desktop build.

### 5.5 Scheduling

- A priority queue in the narrator: things on screen now > things due soon (reviews to publish tomorrow) > pools (small talk).
- Inference runs in a Web Worker so the game loop never blocks.
- **GPU sharing:** rendering and inference use the same GPU. The narrator pauses the worker when frame time goes over budget, and runs larger batches when the game is paused or in fast-forward menus.
- Templates appear first when text is late, and get replaced quietly when the model finishes, but only before the player has seen them.

## 6. Model choice and loading

- **Runtime: WebLLM (MLC) in JavaScript, called from Rust.** Rust-native WebGPU inference (Burn, Candle, Ratchet) is not yet as fast or as complete for small chat models. WebLLM gives us WebGPU kernels, a model cache, and JSON-schema decoding today. The `NarratorBackend` trait keeps this swappable.
- **Candidates** (all in WebLLM's prebuilt list, 4-bit): SmolLM2 360M, Qwen2.5 0.5B, Qwen3 0.6B, Qwen3.5 0.8B, Gemma 3 1B, Llama 3.2 1B, Qwen3 1.7B. The spike measures size, speed and validation pass rate for each. Licences differ (Qwen and SmolLM are Apache 2.0; Gemma and Llama have their own terms), so check before shipping.
- **Device tiers**, picked on first launch from WebGPU features (`shader-f16`, buffer limits) and a short warm-up:
  - *None:* no WebGPU, or the player declines. Templates only.
  - *Small:* smallest model, short outputs.
  - *Standard:* the default model.
  - *High:* a 1.5B to 2B model for nicer prose.
- **Loading:** the game starts instantly with templates. An "AI guests" switch downloads the model in the background with a progress bar. Weights go in the Cache API (IndexedDB as fallback) and we call `navigator.storage.persist()` so the browser keeps them.
- **Dutch:** the setting is Diemen. Qwen models handle Dutch reasonably well, so a Dutch-language mode is possible later. The spike tests English only.

## 7. Frontend

Recommendation: **Bevy with `bevy_egui`.**

- Bevy renders the house (isometric or cutaway 2D), guests walking between rooms, day and night, and seasonal changes. That is where the SimCity feel comes from.
- `bevy_egui` gives fast, dense management panels (ledger, bookings calendar, reviews feed, family moods) without building a UI toolkit.
- The same code builds for desktop.
- Costs: the wasm binary is large (roughly 8 to 20 MB before `wasm-opt` and compression; small next to the model) and compile times are slow. Bevy should render with WebGL2 in the browser for reach, which also leaves WebGPU to the model.

Alternative if the game ends up mostly panels: Leptos (DOM UI) plus a small canvas for the house. Lighter and faster to iterate, but no native build and weaker for animation. Because `sim-core` is independent, we can prototype the rules with an egui-only shell first and pick the final frontend later.

## 8. Saves and persistence

- Save = `serde` snapshot of `World` + RNG states + accepted narration text, compressed, stored in IndexedDB. Export and import as a file.
- Version field and migrations from the start.

## 9. Testing

- `sim-core`: unit tests per rule, property tests (money conserved, no negative rooms), golden-seed tests (a 365-day run with fixed inputs gives a known end state).
- Balancing: a headless runner plays scripted strategies over many seeds and writes CSV.
- Narrator: an eval set of guest cards. For each model and prompt version, run the set and record pass rate, fallback rate and speed. `spike/llm-bench` is the first version of this, in the browser.

## 10. Milestones

1. **Spike** (this PR): browser bench for model size, speed and validation.
2. **Core loop:** `sim-core` with one room, bookings, cleaning, money, reviews from rules, templates only. egui shell. Playable without any model.
3. **Narrator v1:** reviews and guest bios through WebLLM in a worker, with validation and fallback.
4. **House view:** Bevy rendering, guests moving, events on screen.
5. **Depth:** compliance and Diemen/Amsterdam scenarios, family, neighbours, event deck.
6. **Polish:** device tiers, save export, Dutch mode, desktop build.

## 11. Spike results

First run on a Mac mini (Apple Silicon) in Chrome; details in [`spike/llm-bench/README.md`](../spike/llm-bench/README.md).

| Model (4-bit) | Download | Cold load | Decode | Time per review | Prose quality |
|---|---|---|---|---|---|
| Qwen3 0.6B | 326 MB | 20 s (1 s cached) | 76 tok/s | 1.0 s | often bends facts |
| Qwen3.5 0.8B | 411 MB | 23 s | 46 tok/s | 1.7 s | invents places, drops complaints |
| Qwen3 1.7B | 929 MB | 47 s | 48 tok/s | 1.5 s | good, sticks to facts |

Speed is comfortably enough for background generation; quality at under 1B parameters is the real limit. That makes the validator (section 5.3) the most important part of the harness, and points to Qwen3 1.7B as the default tier with Qwen3 0.6B as the small tier. Grammar-constrained JSON had no measurable speed cost.

## 12. Open questions

- Which model wins on quality per MB? Decide after running the bench on a few machines, including a low-end laptop.
- Do we want players to chat with guests in free text? It is fun, but it is the main prompt-injection and moderation surface. Start with picked replies.
- Hosting the model files: Hugging Face (default in WebLLM) or our own CDN for control over versions.
- Bevy vs Leptos: decide at milestone 4, after the core loop exists.
