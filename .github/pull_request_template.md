## Ticket

<!-- e.g. DEM-1. Link docs/work-breakdown.md#dem-1 -->

## What changed

## How it was tested

- [ ] `cargo fmt --all --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` (or `--exclude game` if you did not touch the game)
- [ ] `cargo test --workspace --exclude game`
- [ ] New rules have unit tests; numbers from the GDD are cited in doc comments
- [ ] Determinism: no `HashMap`/`HashSet` in state, no wall clock, randomness only from `world.rng`

## Interfaces touched outside the ticket's own files

<!-- List any edits to another team's domain file or crate, and why. -->
