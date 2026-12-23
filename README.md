# Railhead

A top-down railway building game for desktop and browser: you lay track across generated
terrain, connect towns and industries, buy trains, set their routes and make the line pay.

It is built on the owner's stack: render-engine, worldgen, asset-tooling, game-audio,
input-bindings and settings. Nothing is playable yet; the first milestone is in progress.

`crates/railhead-sim` holds the game's rules: land, track, stations, trains, cargo and money. Two
tools show it at work until there is a client:

- `cargo run -p railhead-sim --example relief -- SEED…` draws maps into `target/`.
- `cargo run -p railhead-sim --example play -- SEED…` lets a scripted player play the scenario.
