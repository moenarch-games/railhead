# Railhead

A railway building and management game for desktop and browser. The README has how to play and the commands.

## Boundaries

- `railhead-sim` owns the game. It draws nothing and reads no input.
- `terrain::Terrain` is the only thing the rest of the game knows about the land. worldgen generates it; nothing outside `terrain.rs` names worldgen.
- The simulation is deterministic: a fixed tick, no clock, no ambient randomness, `libm` for transcendental functions (`crates/railhead-sim/clippy.toml` refuses the standard library's). `scripts/cross-build-hashes.sh` checks that native and `wasm32` agree bit for bit.
- Reusable rendering, land generation, audio, input and settings belong in their own repositories, pinned by commit in `Cargo.toml`. Report what they lack there; keep a workaround here small and name its issue.
- `docs/decisions/atlas.md` separates the owner's decisions from open questions. Do not record your own choice as decided.

## Checks

- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo test --workspace --locked`
- `scripts/cross-build-hashes.sh` after a change to the simulation
