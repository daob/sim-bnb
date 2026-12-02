# SimBnB

A SimCity-inspired game in which you run a bed & breakfast from your own home, near Amsterdam.

Rust compiled to WebAssembly, with a small open language model running in the browser on WebGPU
for guest text. The simulation is deterministic and decides every number; the model only writes
words, and the game is fully playable without it.

- Design: [docs/gdd.md](docs/gdd.md) · Architecture: [docs/architecture.md](docs/architecture.md) ·
  Research: [docs/research.md](docs/research.md)
- Plan and tickets: [docs/work-breakdown.md](docs/work-breakdown.md)
- How to build, test and send a PR: [CONTRIBUTING.md](CONTRIBUTING.md)

```sh
cargo test                                             # simulation crates
cargo run -p sim-runner -- --bot starter --days 365    # headless game, CSV on stdout
cargo run -p game                                      # native window
```

| Crate | What |
|---|---|
| `sim-core` | Clock, seeded RNG streams, money, ids, `World`, shared domain types, `Subsystem` trait |
| `sim-content` | Data: house presets, names, local facts, event cards, tuning overrides |
| `sim-calendar`, `sim-demand`, `sim-house`, `sim-household`, `sim-ops`, `sim-stay`, `sim-rules`, `sim-events` | One feature each |
| `sim-engine` | Tick loop, command log, replay, saves, progression |
| `sim-runner` | Headless bots and CSV |
| `narrator`, `narrator-webllm` | LLM harness with templates and validation; WebLLM backend |
| `game` | Bevy + bevy_egui frontend |
