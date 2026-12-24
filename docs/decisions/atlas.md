# Decision Atlas

The canonical map of product intent for Railhead. **Decisions** are approved by the owner.
**Questions** are open: each says what is implemented meanwhile, which is an interim choice and not
a decision. Answered entries are never rewritten; a later Decision links to and supersedes them. New
entries take an issue-derived ID (`D2.i12`, `Q3.i12`) so parallel pull requests never collide.

What works today is described in the [README](../../README.md).

## Decisions

- **D1** (owner, 2026-12-24): Railhead is a top-down railway building and management game. The
  player lays track across generated terrain, connects towns and industries, buys trains, sets
  their routes and makes the line pay.
- **D2** (owner, 2026-12-24): The camera is an elevated free camera looking down on the land (pan,
  rotate, zoom).
- **D3** (owner, 2026-12-24): Single-player.
- **D4** (owner, 2026-12-24): Railhead is built on the owner's stack: render-engine, worldgen,
  asset-tooling, game-audio, input-bindings and settings. Foundations are pinned by commit and never
  forked into the game; what they lack is asked for on the owning repository.

- **D5** (owner, 2026-12-24): The second milestone goes ahead ("start the next Railhead milestone, use
  Blender").
- **D6** (owner, 2026-12-24): What the player sees is modelled in Blender, not built from primitive
  meshes in code ("use Blender", and of a sister game "use Blender of course").
- **D7** (owner, 2026-12-24): The third milestone goes ahead: "start the signals milestone for Railhead".

## Interpretations

Readings of the owner's words that they have not confirmed; open to correction.

- **I1** (2026-12-24): "The next Railhead milestone" (D5) is the recommendation the owner was answering:
  bridges, the coal chain, and a Blender-built railway kit. That answers Q8 for bridges and adds coal
  under Q3.
- **I2** (2026-12-24): The Blender kit (D6) lives in asset-tooling, which builds and publishes it, and
  Railhead pins it (asset-tooling#1362). Railhead holds no Blender sources.
- **I3** (2026-12-24): "The signals milestone" (D7) is the recommendation the owner was answering: signals
  the player places together with double track and crossings over other track, because trains already
  queue on single line. That answers Q4's offer of signals and Q10's of crossings.

## Questions

- **Q1** How is track laid? *Interim:* free track from click to click. The game finds the arc or pair
  of arcs that leaves the last piece in its direction and reaches the next point; the profile between
  them follows the ground as closely as the chosen gradient limit allows, and earthworks are priced.
  Refused where the curve is under 110 m, the gradient over 4 % or the earthwork over 12 m.
  *Recommendation:* keep it; finding a line through the hills is the game.
- **Q2** Which era and look? *Interim:* early steam, the calendar starting in 1838, small tank engines
  with up to eight wagons. The Blender kit (I2) paints them in a low-detail style with clear outlines:
  a green engine, a wagon and a colour for every cargo, brick and slate works, mixed small-town houses.
  *Recommendation:* early steam; it suits short lines, low speeds and little capital. The owner has not
  yet judged the kit's look; its review sheets are on asset-tooling's pull request.
- **Q3** Which cargo chains? *Interim:* logs from a forest to a sawmill whose lumber sells in towns, ore
  from a mine to an ironworks whose iron sells in towns, passengers between towns, and coal (I1) from a
  colliery. Towns burn coal; an ironworks takes it as a second delivery: half a unit of coal to one of
  ore turns 0.6 units of ironware into 1.1. The works keeps coal until ore comes. Without coal
  everything works as before, so the first line stays simple. *Recommendation:* keep; next grain and
  food, which would give the farmland round the towns a use, or tools the mines need.
- **Q4** How are collisions prevented? *Interim:* automatically where the player has placed no signals. A
  train is given the whole way to its next station, passing loop or signal at once, and only if every
  other train can still reach its own place afterwards; otherwise it waits. Where signals stand (I3),
  they decide: one train to a block. The two rules meet at the platforms and at the last signal.
  *Recommendation:* keep both; a first line needs no signals, a busy one is worth them.
- **Q5** How large is the stock against the land? *Interim:* real metres for track, land and speeds, with
  an engine 22 m and a wagon 14 m long so that a train can be seen from above. *Recommendation:* keep.
- **Q6** How does time run? *Interim:* a month of the calendar is a minute at normal speed, while trains
  run at real speeds; pause, 3x and 8x. *Recommendation:* keep; a line shows whether it pays within
  minutes.
- **Q7** What wins? *Interim:* £400,000 of operating profit within five years from £250,000 of capital;
  three months in debt end the company. It was £150,000, which the scripted player reached after 14 to
  26 months, before any line was busy enough to need a second track. Now it wins on 37 of the first
  40 maps, after 26 to 52 months, and doubles and signals a line on 6 of them. The few maps
  with very steep hills are lowered a little, and an industry is settled where a line to its customer is
  not hopeless. *Recommendation:* tune it after the owner has played; £600,000 would ask for a busy main
  line on more maps, and the scripted player still won 34 of 40 with it.
- **Q8** Should water and deep valleys be crossable? *Interim:* bridges (I1), no tunnels: cuttings stay
  within 12 m. *Recommendation:* tunnels once a map's hills, not its water, are what stops a line.
- **Q9** How does a new player learn it? *Interim:* a short list of first steps in the corner, ticked
  off as they are done, that starts with the iron mine; and one help page. *Recommendation:* keep it
  until the owner has watched somebody new play.
- **Q10** What can be bridged, by what, and for how much? *Interim:* a bridge goes from bank to bank in
  one piece of track, rails at least 5 m over water and at most 45 m over ground or water, in curves of
  200 m or wider. Dry ground takes stone arches of up to 16 m, shallow water iron girders of up to 30 m
  on piers, water deeper than 9 m one iron truss of up to 90 m. A metre costs about £120 to £370 and a
  support £400 and £55 for each metre of height, against £45 for a metre of track. Track, stations and
  loops cannot join on a bridge. A second track gets a deck of its own beside the first, which needs
  three fifths of the supports' price. *Recommendation:* keep.
- **Q11** Does every map have a river? *Interim:* yes, one from edge to edge at the lakes' level, cut by
  the game itself until worldgen makes rivers (worldgen#181). Places are settled on both banks.
  *Recommendation:* keep the river, and take worldgen's network when it exists.
- **Q12** Who gets an industry's goods when several stations serve it? *Interim:* the stations a train
  fetches them from, in equal parts; while no train does, all of them. *Recommendation:* keep; so a
  second line to the ironworks takes nothing from the first.
- **Q13** Which signals does the player get? *Interim:* two. A block signal (£350) opens when the block behind
  it is clear. A junction signal (£550) opens when the train can also leave that block whole. Both face one
  way and close the track to trains from the other, unless another signal faces them. They are
  semaphores whose arm shows clear or danger; the junction signal is taller and carries a white diamond. *Recommendation:*
  keep two; distant signals or speeds would add things to learn and nothing to decide.
- **Q14** How is a line doubled? *Interim:* by one click on the side where the second track shall lie. It
  follows the first at 10 m, wide enough to see two trains side by side from above, takes stations along
  with a platform of their own, and builds a crossover before each, since trains cannot otherwise change
  tracks there. Trains keep left, as in Britain. It costs its rails, earthworks and bridge decks and
  £700 for each set of points. The way of a track changes with the signals on it.
  *Recommendation:* keep.
- **Q15** How do lines cross? *Interim:* the player chooses over or on the level; over is proposed first. Over
  needs 10 m between the rails, an angle of at least 23° and room to climb at the chosen gradient. On the
  level needs 20°, the same height, 14 m to the next points, signal or platform, costs £900, and puts
  both lines into one block. Neither joins the lines. *Recommendation:* keep; the choice between cheap
  and slow or dear and free is the point.
- **Q16** What happens when the player's signals lock trains in? *Interim:* the game finds the trains that
  wait for each other in a ring, says so by name, and offers to turn one back or to lift it off the line
  for its resale price. It never resolves it by itself. *Recommendation:* keep; an automatic way out
  would hide the mistake in the signals.
- **Q17** How does the player see that a line is full? *Interim:* a traffic panel with what each line
  delivers a month, the share of time its trains wait and the places where they wait longest, and the
  blocks coloured on the track. *Recommendation:* keep; a timetable, which would make use of the same
  figures, is worth asking about once the owner has run a busy line.
