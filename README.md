# Railhead

A top-down railway building game for desktop and browser: you lay track across generated
terrain, connect towns and industries, buy trains, set their routes and make the line pay.

**Play it in the browser: <https://moenarch-games.github.io/railhead/>**

![A train at a station by the river](docs/station.png)

![Coal leaves a colliery's station](docs/coal.png)

## How to play

It is 1838 and you have £250,000. Make £150,000 of operating profit within five years; three months
in debt end the company.

1. **Build a station** (`B`) by the iron mine and another by the ironworks. The label tells what a
   place has to send and what it takes. `R` turns the platform.
2. **Lay track** (`T`) from one platform's end, click by click, to the other. The game shows the
   length, the climb, the earthworks and the price before you click, and says why a piece is refused:
   too tight a curve, too steep, too much earth. `G` changes the steepest climb it may use.
   Every map has a river: **a bridge** carries the track over water and over ground too low for an
   embankment, from bank to bank in one piece. It is shown with its length, height and price before
   you click, and costs more the longer and higher it is; deep water needs one long span.
3. **Click a station and buy a train**, choose its wagons, then click the other station: its route.
4. **Watch it earn**, then grow. Ironware sells in the towns, a sawmill turns logs into lumber, people
   travel between towns. **Coal** from the colliery sells in the towns too, but an ironworks that gets it
   as well as ore makes nearly twice the ironware: bring both lines to one works and send its ironware
   on. Goods come to the station a train fetches them from. A second train on a single line needs a
   passing loop (`L`) to meet the first.

Pay grows with the distance as the crow flies and falls with the time taken, so gentle, straight
lines earn. The title page picks the map: every number is another one, and `?seed=N` in the page's
address opens it.

| Do | With |
| --- | --- |
| Move the camera | `W` `A` `S` `D`, the arrow keys, or drag |
| Turn it | `Q` `E`, or drag with the right button |
| Come nearer, go farther | wheel, `Page Up`, `Page Down` |
| Pause, set the speed | `Space`, `1` `2` `3` |
| Take track up | `X` |
| Drop what is in hand | `Escape` |
| Help, sound, shadows | `H` |

The game saves itself: in the browser's storage, or under `~/.config/railhead` on the desktop.

## Running it

`rust-toolchain.toml` names the toolchain. On Linux the sound needs ALSA's headers
(`libasound2-dev`).

- `scripts/fetch-kit.sh`: the models, which the client needs before it runs.
- `cargo run --release -p railhead-client`: the desktop game.
- `scripts/build-web.sh`: the browser game into `web/dist`; then `python3 -m http.server -d web/dist`.
  It uses WebGPU where the browser has it and WebGL 2 elsewhere.
- `cargo run --release -p railhead-client -- --screenshot target/shots`: pictures of a running railway
  without a window. `--frames N` times frames instead.
- `cargo run -p railhead-sim --example relief -- SEED…`: maps into `target/`.
- `cargo run -p railhead-sim --example play -- SEED…`: a scripted player plays the scenario.
- `cargo run --release -p railhead-sim --example balance -- FIRST LAST`: it plays every seed between,
  one line each.

`crates/railhead-sim` holds the rules, `crates/railhead-client` the picture, the panels and the input.
It is built on render-engine, worldgen, input-bindings, settings and game-audio. The models are
asset-tooling's railway kit, made in Blender.
The typeface is Barlow Semi Condensed under the SIL Open Font License.
