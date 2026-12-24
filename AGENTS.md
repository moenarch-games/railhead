# Railhead

A railway building and management game for desktop and browser. The README has how to play and the commands.

## Boundaries

- `railhead-sim` owns the game. It draws nothing and reads no input.
- `World` is the state of a game; `Command` is the only way to change it from outside, `World::tick` the only way time passes. `World::plan` answers what a command would build and cost without building it. `Session` records commands; a save is a seed and its commands, so raise `replay::VERSION` when the same commands no longer give the same game.
- `track::Network` is the railway: nodes with one tangent and two sides, segments with a path and a height profile. A segment is held by one train at most; `dispatch` alone hands segments out.
- `signal` works out the blocks from the signals the player placed; a signal belongs to a node and one way past it. `dispatch` lets signals decide where they stand and keeps its own rule elsewhere; a platform is where the two meet. `traffic` answers who waits for whom, where and how long; the client shows that and works nothing out itself.
- `double` lays the second track beside a first one, `crossing` finds where track meets other track and what it needs there, `build` drafts what a command changes. A crossing over a line is a bridge with an `Opening`; one on the level is a `Diamond`, which puts both lines in one block.
- `tunnel` decides where track is bored, with what mouths and shafts, and what cannot be; a tunnel, like a bridge, lies within one segment. `survey` weighs surface, cutting and tunnel by price and climb (`burden`); `Course` in a command holds what the player asked for instead. `compare` works out the ways over and round a hill.
- `places` settles the towns and industries, and does so anew while the lines a company can begin with would earn too little (`openings`).
- `bridge` decides where track is carried, by what spans, and what cannot be. A bridge lies within one segment, bank to bank, and nothing is cut on it. `survey` calls it, so a plan and its price hold the bridge.
- `railhead-client` draws `World` and turns input into commands; it decides no rule. `game` is the game as the player holds it, `hud` the panels, `view` the picture, `app` the window, `traffic` what the traffic panel and the marks on the track say, `ground` the land as the railway cuts and fills it, `tunnels` the mouths, walls, shafts and courses of tunnels, `stage` image files and `clicks.json`, the places `check-web.mjs` clicks.
- `kit` reads the models from asset-tooling's railway kit, by its names; `assets/railway-kit.pin.json` pins the release and `scripts/fetch-kit.sh` puts it in `target/`. Its descriptor gives the measures `models`, `bridges` and `tunnels` place parts by, and a test compares them. `stand` draws each copy at the level its distance asks for. Blender sources and build scripts belong to asset-tooling; only smoke, marks and the bending of track are made here (`models`).
- The browser draws with WebGPU, or mirrors the render world into render-engine's WebGL 2 lane (`gpu/webgl.rs`, `web/webgl.js`). `scripts/fetch-webgl.sh` pins that lane to the revision of render-engine in `Cargo.toml`; raise both together.
- `autoplay` is the scripted player the tests and tools use. It plays through commands like anyone else.
- `terrain::Terrain` is the only thing the rest of the game knows about the land. worldgen generates it; nothing outside `terrain.rs` names worldgen. `river` cuts the river worldgen does not make yet (worldgen#181).
- The simulation is deterministic: a fixed tick, no clock, no ambient randomness, `libm` for transcendental functions (`crates/railhead-sim/clippy.toml` refuses the standard library's). `scripts/cross-build-hashes.sh` checks that native and `wasm32` agree bit for bit; worldgen's land does not for a few seeds (worldgen#298), so a save names its land.
- Reusable rendering, land generation, audio, input and settings belong in their own repositories, pinned by commit in `Cargo.toml`. Report what they lack there; keep a workaround here small and name its issue.
- `docs/decisions/atlas.md` separates the owner's decisions from open questions. Do not record your own choice as decided.

## Checks

- `scripts/fetch-kit.sh` once, and after the pin changes: the client and its tests need the models
- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo test --workspace --locked`
- `scripts/cross-build-hashes.sh` after a change to the simulation
- `cargo run --release -p railhead-sim --example balance -- 1 40` after a change to prices, rates or the scenario: the scripted player should still win on nearly all seeds and not at once; `--example play -- SEED…` tells one game, `--example offers -- SEED…` the lines it finds. Judge a change on seeds it was not made for, such as 101 to 200; five maps more or less in a hundred are chance
- `cargo run -p railhead-client -- --screenshot target/shots` after a change to what is drawn, and look at the pictures. `WGPU_FORCE_FALLBACK_ADAPTER=1` draws on the CPU
- `scripts/build-web.sh`, then `node scripts/check-web.mjs PLAYWRIGHT_DIRECTORY target/web-shots [URL]` after a change to the browser's side. It reaches WebGL 2 only; headless Chromium has no WebGPU here
