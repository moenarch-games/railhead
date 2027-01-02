# Railhead

A top-down railway building game for desktop and browser: you lay track across generated
terrain, connect towns and industries, buy trains, set their routes and make the line pay.

**Play it in the browser: <https://moenarch-games.github.io/railhead/>**

![A junction signal lets a train out of a station with two tracks](docs/junction.jpg)

![An express at a country station, people getting in](docs/station.jpg)

![A train enters a tunnel with two bores](docs/tunnel-double.jpg)

![One line crosses over another](docs/over-crossing.jpg)

## How to play

It is 1838 and you have £250,000. A company is founded for a purpose: before the first day you are shown
the map and up to three **charters** drawn for it, and take one. You have five years to meet it; three months
in debt end the company, and a company in debt has not met its charter.

| Charter | Asks | The railway for it |
| --- | --- | --- |
| **A dividend** | £700,000 of operating profit | three or four lines, whatever pays, begun early |
| **A pit to work** | so many units of coal from the rich pit beyond the range to one place | one gentle line, often through a tunnel, with the longest trains and later a second track |
| **Two towns to join** | so many people between two named towns, none slower than a given speed | the fastest way there is, and no train that waits for another |

The last two are drawn from what the land allows, so their figures differ from map to map, and a map on which
one could not be met does not offer it. A railway built for one of them does badly at the others.
The bar at the top tells how far along you are and whether that is enough: "on course for Mar 1842" or "too
slow". Click it for what is needed a month from now on. The places a charter names are brass on the map, a load
that counts says so when it is paid, and the surveyor (`P`) tells of every way what it would do for the charter.

1. **Build a station** (`B`) by the iron mine and another by the ironworks. The label tells what a
   place has to send and what it takes. `R` turns the platform.
2. **Lay track** (`T`) from one platform's end, click by click, to the other. The game shows the
   length, the climb, the earthworks and the price before you click, and says why a piece is refused:
   too tight a curve, too steep, too much earth. `G` changes the steepest climb it may use, up to 6 %,
   and the plan says how many full wagons each engine gets up it.
   Every map has a river: **a bridge** carries the track over water and over ground too low for an
   embankment, from bank to bank in one piece. It is shown with its length, height and price before
   you click, and costs more the longer and higher it is; deep water needs one long span.
   **Hills** are cut into up to 12 m and bored through where they are higher, if that pays; `U` lets you
   ask for a tunnel or rule it out, and `,` and `.` end the piece lower or higher. A tunnel is shown with
   its length and price, and what it saves against the way over the hill and the way round it. It is dear:
   £120 a metre and £3,000 for each mouth, more with shafts. Other track may cross above it.
   Or **ask the surveyor** (`P`): click two places or stations, and the ways round, over and through the
   hills are shown beside each other, on the map and in figures: price, length, climb, steepest grade, what a
   goods engine pulls up it, the trains that suit it, the time and the coal of a trip and what it brings a
   month. One click lays the way you choose, with its stations and a passing loop.
3. **Click a station and buy a train**: an engine, wagons, then click the other station: its route.
   There are three engines. The tank engine is cheap and does for most; the goods engine (black) takes
   the longest trains up a climb and burns least, but is slow; the express (red) is fast, dear and
   burns most, and earns that only with people on straight, gentle track. Before you buy, the train's panel tells how long a full trip takes, what it
   is paid and what steam it burns; there you can also give a running train another engine or other
   wagons, which it gets at its next station.
4. **Watch it earn**, then grow. Ironware sells in the towns, a sawmill turns logs into lumber, people
   travel between towns. **Coal** from the colliery sells in the towns too, but an ironworks that gets it
   as well as ore makes nearly twice the ironware: bring both lines to one works and send its ironware
   on. Goods come to the station a train fetches them from. A second train on a single line needs a
   passing loop (`L`) to meet the first. A single line has room for one train more than it has loops; with
   more, they wait for each other and carry no more.
5. **Double the line** once its trains wait for each other. `N` and a click beside a track lay a second
   one along it, round its curves and over its bridges, with a platform at each station and a
   crossover before it; `O` takes the whole line or 600 m.
   Trains that are under way on it are set over to the track for their way and go on; only where one stands between
   the points and a platform somebody has yet to leave, or where the trains would lock each other in on it, is the track
   ordered, and laid once they have gone on; if that takes more than a month, the game says so. New track can be laid double from the start. Trains keep left. `C` joins two tracks that lie side by side wherever you want it.
6. **Divide it with signals** (`F`), so that trains follow each other, one to a block. A signal faces one
   way and closes the track to trains from the other, unless another signal faces them. `R` chooses the
   kind: a **block signal** opens when the block behind it is clear, a **junction signal** only when the
   train can also leave that block, so it never stands across a junction, a crossing or a station. `O`
   sets one signal or a row of them. Click a signal again to take it away. Track without signals goes on
   working by itself. With signals or without, a train goes on only where all trains can still get past each other
   afterwards. So it sometimes takes the other track of a loop, or stands at a clear signal: a click on it says for whom.
7. **Cross other lines** by laying track across them, over them on a bridge or on the level (`O`). A
   crossing on the level is cheap, but only one line has it at a time. If both lines have signals there, both
   lie in one block; one without signals goes on working by itself.
8. **Look at the traffic** (`V`): the blocks on the map, red where a train holds one, what each line
   carries month by month, how much of their time its trains wait, and where. A waiting train says at
   which signal it stands and for which train. A train is not sold where it would lock the others in
   at once: wait until one has left the station, or give the line more room. Whatever else you do, a train bought, a
   route changed, track laid or taken up, a signal placed, the game looks ahead. Trains keep out of each other's way where they can, but
   on a few railways there is none for all of them. If they will **lock each other in** it says so over the tools, which ones and when, and what helps: take the signal away again, give a
   train its route back, turn one back, or sell one. **Show** opens that train. **Sell at stop** in its panel
   sells it when it next stands in a station. The word stays until it is seen to, also when the trains have
   locked; a locked train can be lifted off.

9. **Better a line** that has become too full, too slow or too steep for what it now carries. Click its two
   stations with the surveyor (`P`), and what can be done about it is shown beside what it brings now: other
   or more **trains**, more passing **loops**, a **second** track, a **cut-off** past its worst climb. For
   each you see the price, the trains the line then suits and what they cost, what it brings a month more,
   when that has paid for itself and what is left of it after 30 months. The surveyor tries each on paper, on
   your railway as it stands, and says what a month may bring **if you build on**: another line to one of its
   towns takes people from it, one that carries on what a mill makes adds to it. **Steady** is what brings at
   least half of what is said even at the lower figure, **it varies** what brings something, and **a gamble**
   may bring nothing. One click does it; more trains you buy at one of its
   stations. No answer is right everywhere: it depends on how much waits, how far it goes, how steep the way
   is and how long the game still lasts. You can also lay a cut-off by hand, from one place on a line to
   another: the plan tells what it saves the trains that run there, and they take it by themselves.

### What the country tells

What moves on the map follows the game's own figures, so it can be read:

- As many people wait on a platform as the station's label says, up to 150; they get in when a train loads and walk
  off when one has brought them. A porter wheels a barrow and the guard waves his flag.
- An engine's smoke is thick and dark, with a beat you can count, when it strains uphill or gets away, and thin when it
  runs easily. A standing one blows off steam.
- The chimneys of a works smoke, and people work there, the more the more it makes; one that gets nothing is still.
- Cattle and sheep look up at a train that passes.

![People wait on a platform](docs/platform.jpg)

### The range

A range of hills runs across every map, with one gap in it and one lower saddle. Beyond it lie the places most
worth reaching: a colliery that sends about twice what others do, and a crowded town. What is the right way to
them depends on the map, on what you want to carry and on how far your company has got:

- **Round**, through the gap: gentle and cheap by the metre, but long, and the pay counts only the distance as the
  crow flies.
- **Over** it, as steep as 6 %: the least money at once, so another line can be begun sooner. An engine that strains
  burns up to three times the coal for the same work, and pulls half as many wagons or crawls.
- **Through** it: short, level and dear. It pays once many trains use it, and can still be bored later.

### What makes a line pay

- **Places answer to their railway.** Where trains fetch more than two fifths of what a place sends,
  it sends more every month, up to three times as much; where they fetch less, less. So a line that is
  served well outgrows its trains, then its loop, and is worth doubling. A town also grows with
  each kind of goods it gets enough of, lumber, ironware and coal, and more people travel. A place no
  train calls at stays as it is. The label of a place shows by how much it changes, its panel why.
- **People pay for speed, bulk for tonnage.** Pay grows with the distance as the crow flies. People pay
  up to four fifths more for a fast journey and much less for a slow one, and they do not wait long at a
  station: two trains carry more of them than one twice as long. Ore, coal and logs hardly mind the time
  and wait for months: a long slow train is best.
- **Climbing costs.** Every metre a train is lifted burns coal, year after year, the more so the harder its
  engine strains, and a heavy train crawls up a steep line. A cheap, steep line leaves money for the next one; a dear, gentle one keeps more of
  what it earns. Which is better differs from map to map. A train's panel tells what its last load was paid and why, and what its steam cost.

The title page picks the map: every number is another one, and `?seed=N` in the page's address opens it.

| Do | With |
| --- | --- |
| Move the camera | `W` `A` `S` `D`, the arrow keys, or drag |
| Turn it | `Q` `E`, or drag with the right button |
| Come nearer, go farther | wheel, `Page Up`, `Page Down` |
| Pause, set the speed | `Space`, `1` `2` `3` |
| Ask the surveyor | `P` |
| Take track up | `X` |
| Second track, crossover, signal | `N`, `C`, `F` |
| Change what the tool builds | `R`, `O` |
| Hills: as it pays, tunnel, no tunnel | `U` |
| End the track lower, higher | `,` `.` |
| Follow the chosen train, also underground | `J` |
| Traffic and blocks | `V` |
| Drop what is in hand | `Escape` |
| Help, sound, shadows | `H` |

The game saves itself: in the browser's storage, or under `~/.config/railhead` on the desktop. A game saved by an
older version is found as it was left and goes on by today's rules; a very old one is refused, with a word why.

A plan compares the tunnel with the way round the hill, and a dashed line marks a train's way under it:

![The plan of a tunnel with the way round the hill beside it](docs/tunnel-plan.jpg)

![A line through a hill from above, its course marked on the land](docs/tunnel-course.jpg)

A lower hill is cut open:

![A train in a cutting](docs/cutting.jpg)

## Running it

`rust-toolchain.toml` names the toolchain. On Linux the sound needs ALSA's headers
(`libasound2-dev`).

- `scripts/pack-kits.sh`: packs the models, which the client needs before it runs.
- `cargo run --release -p railhead-client`: the desktop game.
- `scripts/build-web.sh`: the browser game into `web/dist`; then `python3 -m http.server -d web/dist`.
  It uses WebGPU where the browser has it and WebGL 2 elsewhere.
- `cargo run --release -p railhead-client -- --screenshot target/shots`: pictures of a running railway
  without a window. `--frames N` times frames from four places instead, `--months M` after that many months
  of play; `--seed` and `--size` hold for both.
- `cargo run -p railhead-sim --example relief -- SEED…`: maps into `target/`.
- `cargo run -p railhead-sim --example play -- SEED…`: a scripted player plays the scenario.
- `cargo run --release -p railhead-sim --example balance -- FIRST LAST`: it plays every seed between,
  one line each. `--example plans` lets players of different plans play them, and compares;
  `--example charters` lets a player for each charter play them, and tells how each does at the others.

`crates/railhead-sim` holds the rules, `crates/railhead-client` the picture, the panels and the input.
It is built on render-engine, worldgen, input-bindings, settings and game-audio. The models are made in Blender by
the recipes in [`kits/`](kits/README.md): the railway, the country (trees, hedges, ground), and people and animals.
A browser that draws without a graphics card gets the plain ground and fewer trees.
The typeface is Barlow Semi Condensed under the SIL Open Font License.
