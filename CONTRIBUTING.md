# Contributing to SimBnB

This file is for everyone who writes code here, people and agents alike. Read it with
[docs/architecture.md](docs/architecture.md) (how the system works),
[docs/gdd.md](docs/gdd.md) (what the game does) and
[docs/work-breakdown.md](docs/work-breakdown.md) (who builds what).

## Setup

```sh
rustup show                       # installs the pinned toolchain from rust-toolchain.toml
cargo test                        # simulation crates only (default members, fast)
cargo run -p sim-runner -- --bot starter --days 365 --seed 1 > run.csv
cargo run -p game                 # native window (Linux needs libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev)
```

Web build (what CI deploys):

```sh
cargo build -p game --target wasm32-unknown-unknown --profile wasm-release
wasm-bindgen --target web --no-typescript --out-dir dist --out-name game \
  target/wasm32-unknown-unknown/wasm-release/game.wasm
# Optional, CI does it: shrink with binaryen's wasm-opt (about 25% smaller)
wasm-opt -Oz --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext \
  --enable-mutable-globals --enable-reference-types --enable-multivalue \
  -o dist/game_bg.wasm dist/game_bg.wasm
cp web/* dist/ && python3 -m http.server -d dist 8080
```

The `wasm-bindgen` CLI version must match the `wasm-bindgen` crate version in `Cargo.lock`.

## Workspace layout

| Crate | Owns | Notes |
|---|---|---|
| `sim-core` | clock, RNG streams, money, ids, `World`, `Subsystem` trait, all shared domain types | One file per feature in `src/domain/` |
| `sim-content` | data: house presets, names, local facts, event cards, tuning overrides | RON files in `data/`, embedded |
| `sim-calendar` | `World::calendar`: weather, seasons, market events | |
| `sim-demand` | `World::demand`: requests, guests, bookings, channels | |
| `sim-house` | `World::house`: rooms, quality, systems, upgrades | |
| `sim-household` | `World::household`: family, host energy and stress | |
| `sim-ops` | `World::ops`: task board, help, stock | |
| `sim-stay` | `World::stay`: stay score, reviews, rating | |
| `sim-rules` | `World::rules`, `World::finance`: permit, inspections, tax, money flows | |
| `sim-events` | `World::events`: event deck, storyteller | |
| `sim-engine` | the tick loop, command log, replay, saves, progression | |
| `sim-runner` | headless bots and CSV | |
| `narrator` | LLM harness: trait, prompts, schemas, validation, templates | no web deps |
| `narrator-webllm` | WebLLM backend in a Web Worker | browser only |
| `game` | Bevy + bevy_egui frontend | one file per UI panel |

Dependency direction: `sim-core` ← `sim-content` ← feature crates ← `sim-engine` ← `sim-runner`/`game`.
Feature crates never depend on each other. If two features need the same type, it lives in
`sim-core/src/domain/`. If one feature needs to *read* another's state, it reads `World`.

## Rules that keep the game deterministic

Same seed + same commands = same game, bit for bit. CI checks it (`sim-engine/tests/replay.rs`
and the headless hash check). To keep it that way:

- **No `HashMap`/`HashSet` in simulation crates.** Use `BTreeMap`/`BTreeSet`/`Vec`. Clippy
  enforces this (`clippy.toml`).
- **No wall clock, no OS randomness.** Time is `world.clock`; randomness comes only from
  `world.rng.stream(StreamId::YourFeature)` and the helpers in `sim_core::rng`.
- **Use your own RNG stream** so your changes do not reshuffle other features.
- **Use `sim_core::math` for `ln`, `exp`, `pow`, `cos`, `sin`.** The `f64` methods round
  differently on native and wasm; clippy bans them. `+ - * / sqrt` are fine.
- **Floats in state must be finite.** Clamp moods and scores; never store NaN or infinity.
- **Money is `Cents` (i64).** Rates use basis points (`Cents::mul_bp`). Floats are fine for
  moods, demand curves and scores, never for the ledger.
- **The engine decides, the narrator narrates.** Nothing from `narrator` ever writes to `World`.
- **Player actions are `PlayerCommand`s.** The UI and bots never mutate `World` directly.
- **Iteration order matters.** When you loop over bookings or rooms and draw random numbers,
  iterate in id order (BTreeMap does this for you).

## Who may write what

Each feature crate owns its `World` field and its file in `sim-core/src/domain/`. Writing
another feature's state is allowed only through the cross-feature writes listed in
`docs/work-breakdown.md` ("Who writes what"). Anything else: emit an event or add a small
helper method on the owning state type, and mention it in the PR.

Enums in `sim-core/src/domain/` are append-only (saves and command logs refer to them).

## Branches and pull requests

- One ticket = one branch = one PR into `main`. Branch names: `claude/<thread>/<ticket-id>-short-name`
  for agents, `<name>/<ticket-id>-short-name` for people.
- Keep PRs small (aim for under ~800 changed lines excluding data files). Split if bigger.
- Fill in the PR template. Say which ticket, what changed, how it was tested, and list any
  edits outside the ticket's own files.
- CI must be green: rustfmt, clippy with `-D warnings`, tests, docs, the determinism check
  and the wasm build.
- Every PR gets a review (a person or a reviewer agent) before merge. Reviewers check the GDD
  numbers, determinism rules, tests, and that the change stays inside the ticket's scope.
- Squash-merge. The PR title becomes the commit message: `DEM-1: request generation and acceptance`.
- Rebase on `main` before merge if another PR touched the same files.

## Testing conventions

- **Unit tests** next to the code (`#[cfg(test)] mod tests`) for every rule and formula. Cite
  the GDD section in a doc comment and test the GDD's worked numbers where it has them
  (e.g. the area cap is 37.2 m² for a 124 m² house).
- **Property tests** (`proptest`) for invariants: money conserved, no negative stock, never more
  than 4 guests, harmony in 0–100.
- **Subsystem tests** build a `World` with `World::new` plus presets from `sim-content`, call
  your hooks with `Ctx::new(&tuning, tick, &mut events)`, and assert on state and events.
  You do not need other features' crates for this.
- **Integration tests** in `sim-engine/tests/` run the full engine.
- **Golden runs**: once a feature changes numbers on purpose, update the expected values in the
  same PR and say why.
- **Balance checks** (`sim-runner`, ticket BOT-1) are reported, not gated, until the balance pass.

## Style

- `cargo fmt`. Doc comments on every public item (`missing_docs` is on).
- No `unwrap()` outside tests; return a `CommandOutcome::Rejected(reason)` or skip.
- Every tunable number lives in `Tuning` (`sim-core/src/domain/<feature>.rs`), with the GDD
  value as the default. No magic numbers in rule code.
- Player-facing strings for reasons and labels are keys (`"room_closed"`), not sentences; the
  UI and narrator turn them into words.
