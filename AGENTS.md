# Railhead

A railway building and management game for desktop and browser. The README has how to play and the commands.

## Boundaries

- `railhead-sim` owns the game. It draws nothing and reads no input.
- `World` is the state of a game; `Command` is the only way to change it from outside, `World::tick` the only way time passes. `World::plan` answers what a command would build and cost without building it. `Session` records commands; a save is a seed and its commands, so raise `replay::VERSION` when the same commands no longer give the same game.
- `track::Network` is the railway: nodes with one tangent and two sides, segments with a path and a height profile. A segment is held by one train at most; `dispatch` alone hands segments out.
- `railhead-client` draws `World` and turns input into commands; it decides no rule. `game` is the game as the player holds it, `hud` the panels, `view` the picture, `app` the window, `stage` image files.
- The browser draws with WebGPU, or mirrors the render world into render-engine's WebGL 2 lane (`gpu/webgl.rs`, `web/webgl.js`). `scripts/fetch-webgl.sh` pins that lane to the revision of render-engine in `Cargo.toml`; raise both together.
- `autoplay` is the scripted player the tests and tools use. It plays through commands like anyone else.
- `terrain::Terrain` is the only thing the rest of the game knows about the land. worldgen generates it; nothing outside `terrain.rs` names worldgen.
- The simulation is deterministic: a fixed tick, no clock, no ambient randomness, `libm` for transcendental functions (`crates/railhead-sim/clippy.toml` refuses the standard library's). `scripts/cross-build-hashes.sh` checks that native and `wasm32` agree bit for bit; worldgen's land does not for a few seeds (worldgen#298), so a save names its land.
- Reusable rendering, land generation, audio, input and settings belong in their own repositories, pinned by commit in `Cargo.toml`. Report what they lack there; keep a workaround here small and name its issue.
- `docs/decisions/atlas.md` separates the owner's decisions from open questions. Do not record your own choice as decided.

## Checks

- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo test --workspace --locked`
- `scripts/cross-build-hashes.sh` after a change to the simulation
- `cargo run -p railhead-sim --example play -- SEED…` after a change to prices, rates or the scenario: the scripted player should still win on most seeds and not at once
- `cargo run -p railhead-client -- --screenshot target/shots` after a change to what is drawn, and look at the pictures. `WGPU_FORCE_FALLBACK_ADAPTER=1` draws on the CPU
- `scripts/build-web.sh`, then `node scripts/check-web.mjs PLAYWRIGHT_DIRECTORY target/web-shots [URL]` after a change to the browser's side. It reaches WebGL 2 only; headless Chromium has no WebGPU here
