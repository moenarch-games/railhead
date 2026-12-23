# Railhead

A top-down railway building game for desktop and browser: you lay track across generated
terrain, connect towns and industries, buy trains, set their routes and make the line pay.

It is built on the owner's stack: render-engine, worldgen, asset-tooling, game-audio,
input-bindings and settings. Nothing is playable yet; the first milestone is in progress.

So far `crates/railhead-sim` generates the land and knows the geometry of a track.
`cargo run -p railhead-sim --example relief -- SEED…` draws maps into `target/`.
