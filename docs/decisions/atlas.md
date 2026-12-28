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
- **D8** (owner, 2026-12-24): The fourth milestone goes ahead: "start the tunnels milestone for Railhead".
- **D9.i19** (owner, 2026-12-27): A game is won by meeting a charter that the company takes at its start, and there
  is more than one to choose from. The owner had been told: "At the start of a game the company is offered three
  charters drawn for the map and takes one. Meeting it wins.", with a dividend, a works to be fed, places to be
  joined and a region to be opened as candidates, of which only those the present rules can tell apart would be
  built. The answer: "yes, go on with the charters". That settles this much of Q7 and supersedes its
  single target. Which charters there are, their terms and how many are offered stay open: Q35.i19 to Q39.i19.
- **D10.i20** (owner, 2026-12-27): The three charters stay: a dividend, a pit to work and two towns to join. The
  owner had been told what the three ask, how the scripted players of Q35.i19 fared with them and that two more
  were built and dropped, and had been asked whether these are the right three. The answer: "yes, keep the three
  charters and £700,000". That answers Q35.i19. A fourth charter is neither asked for nor ruled out.
- **D11.i20** (owner, 2026-12-27): The dividend asks £700,000 of operating profit. The owner had been asked
  whether that is the right figure, in the same answer: "yes, keep the three charters and £700,000". That
  answers Q37.i19 and supersedes the £400,000 of Q7 for games begun from now on. Q36.i19, Q38.i19 and Q39.i19
  stay open.
- **D12.i22** (owner, 2026-12-27): The charter taken on the first day stays; it cannot be changed later. The
  owner had been asked whether a charter may be changed after the first day, and told that today it cannot.
  The answer: "a charter can't be changed later, keep it". That answers this part of Q38.i19. Its other part,
  that a company in debt has not met its charter, is not answered by this.
- **D13.i23** (owner, 2026-12-28): A company in debt has not met its charter. The owner had been told that this
  rule is in the game and was left open by D12.i22. The answer: "a company in debt has not met its charter,
  keep it". With D12.i22 that answers Q38.i19.
- **D14.i23** (owner, 2026-12-28): The land sets a charter's terms, and at most three charters are offered. The
  answer: "the land sets a charter's terms, at most three, keep it". That answers Q36.i19 in what it asks. The
  figures by which the land sets them today (lines up to £216,000 of track, the pit's tonnage between a single
  and a double line, 85 % of the best speed) were not put to the owner one by one and stay as Q36.i19 has them.
- **D15.i24** (owner, 2026-12-28): Games begun before charters lose nothing by them. The owner had been told:
  "Today they lose nothing; an unfinished game goes on for the £400,000 it was begun with." The answer: "old
  games lose nothing, keep it". That answers Q39.i19. It was asked about charters; what a later change to the
  rules may cost old games (Q34.i18) was not asked and stays open.
- **D16.i25** (owner, 2026-12-28): The surveyor may lay a whole line by one click. The owner had been asked:
  "Does laying a whole line by one click take away the laying of track?" The answer: "one-click laying is fine,
  keep it". That answers the part of Q31.i18 left to the owner; track can still be laid by hand (Q1).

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

- **I4** (2026-12-24): "The tunnels milestone" (D8) is the recommendation the owner was answering. It put
  tunnels before timetables because "three seeds are still unwinnable, most likely because of terrain, and
  timetables matter less until you have played". That answers Q8. The part about terrain was a guess, and
  mostly wrong: see Q22.

## Questions

- **Q1** How is track laid? *Interim:* free track from click to click. The game finds the arc or pair
  of arcs that leaves the last piece in its direction and reaches the next point; the profile between
  them follows the ground as closely as the chosen gradient limit allows, and earthworks are priced.
  Refused where the curve is under 110 m, the gradient over 6 % or the earthwork over 12 m (it was 4 %; a
  steep line is a way of its own now, see Q30.i18); a higher hill
  is bored through (Q8, Q18). The end of a piece can be raised or lowered by hand, a metre at a time.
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
  26 months, before any line was busy enough to need a second track. With the rules of Q23 to Q27 it won 90 of the
  maps 401 to 500, half of them within 33 months. Now that a range crosses every map (Q30.i18) it wins 99, half
  of them within 36: the land is harder, and the player no longer leaves money idle when the target looks
  out of reach. Target and time are unchanged. One target makes every game end
  at the same point, whichever way led there. The few maps with very steep
  hills are lowered a little, and an industry is settled where a line to its customer is not hopeless and
  where the first lines the capital can pay for earn enough (Q22). *Recommendation:* tune it after the
  owner has played.
- **Q8** Should water and deep valleys be crossable? *Interim:* bridges (I1) over water and
  valleys (Q10), tunnels (I4) through hills (Q18). Nothing goes under water: a tunnel asked for there is
  refused with that reason. *Recommendation:* keep; the survey names water as a reason of its own, so
  undersea tunnels could be added as another kind of bore, but early steam did not have them.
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
  it is clear. A junction signal (£550) opens when the train can also leave that block whole. Both face one way
  and close the track to trains from the other, unless another signal faces them. They are semaphores whose arm
  shows clear or danger; the junction signal is taller and carries a white diamond. *Recommendation:* keep two;
  distant signals or speeds would add things to learn and nothing to decide.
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
- **Q18** What can be bored, and for how much? *Interim:* a tunnel is part of one piece of track. It is 40 m
  to 1,200 m long, in curves of 200 m or wider, begins and ends where the hill is 10 m above the rails, and
  its mouths need ground no steeper than 60 %. Where less than that lies above, the plan says that a
  cutting is the answer. A metre costs £120, each mouth £3,000; a bore longer than 260 m has air shafts, at
  most 260 m apart, for £600 and £40 a metre of depth. It was about twice that, and hardly ever worth it
  (Q30.i18). A second bore costs 0.85 of the first, its mouths 0.6. Trains keep their speed in it. The
  ground's character plays no part: worldgen says nothing about rock, and a price that jumps for a reason
  the player cannot see on the land would only surprise. *Recommendation:* keep, and add rock once the land
  shows it.
- **Q19** Who chooses between surface, cutting, embankment, bridge and tunnel? *Interim:* the game, by weighing
  the price against the climb, at £400 for a metre climbed; `U` lets the player say "in the open" or "tunnel"
  instead, and `,` and `.` end the piece lower or higher. Where a piece goes through a hill or could, the plan
  shows the other ways beside it, over the hill and round it, with what each costs, how long it is and what it
  climbs. The surveyor does the same for a whole line (Q31.i18). *Recommendation:* keep; so the price of a
  tunnel is a decision and not a surprise.
- **Q20** How is the ground reshaped? *Interim:* it is cut and filled with slopes of bare earth, and walls
  of stone or brick hold the cutting before a tunnel's mouth, where slopes would eat the hill the
  portal stands in. Elsewhere cuttings have no walls, as deep as they may be. *Recommendation:* keep;
  walls along cuttings through towns once towns grow.
- **Q21** How does the player see what is under the ground? *Interim:* a dashed line on the land over every
  bore while something is built, while traffic is shown, and for the tunnel or train that is chosen; a train
  inside is drawn as a pale shape through the hill, at any time; smoke comes from the mouths and the shafts.
  The camera can follow a train (`J`), also through a hill, and a click on a mouth or on the dashed line tells
  which trains are in the tunnel. *Recommendation:* keep.
- **Q22** Must every map be winnable? *Interim:* the owner's coordinator holds that a map the player cannot win
  is a defect. The three lost maps of the first 40 had three causes. On 13 the scripted player ruined itself: it
  doubled a line that had no freight for more trains, and it chose lines by the freight on offer, not by what
  trains can carry; that was corrected. 33 was a trap: all the lines the capital can pay for could bring £19,600
  a month between them, too little to save for a better one. On 25 it was £10,700, and the best line cost more
  than the capital. Now the map's own, stricter estimate has to find lines for at most £110,000 each that
  together bring £10,000 a month, or the places are settled anew, up to six times; 4, 25, 32 and 33 of the first
  40 maps are. The player wins 13, 25 and 33 now. Since pull request 18 each of the maps 401 to 500 is won by at
  least one of four scripted players, and 99 by the one that weighs the ways; before, two were won by none of
  three. *Recommendation:* let the owner play before the target changes again.
- **Q23** Do places answer to how they are served? *Interim:* yes. Where trains fetch more than two fifths of
  what a place sends, it sends up to 6 % more each month, at most three times what it did at first; where
  they fetch less, up to 2.5 % less, down to half. A town also grows up to 1.5 % a month with each of
  lumber, ironware and coal, by how much of what it wants it gets. A place no train calls at stays as it is.
  Before, a place was a tap that ran the same whatever the player did, and after the first lines there
  was nothing to look after. *Recommendation:* keep; the owner may want towns to show it with new houses.
- **Q24** What do the cargoes ask of a line? *Interim:* people pay up to 80 % more for a journey faster than
  47 km/h as the crow flies, less for a slower one, and a third of those who wait give up each month. Ore, logs
  and coal pay by weight and distance and hardly mind time; lumber and ironware lie between. *Recommendation:*
  keep; it is what makes an express, and gentle straight track, worth their price on one line and not on
  another.
- **Q25** Which engines are there? *Interim:* three, one model in three colours: a tank engine (£9,000), a goods
  engine (£13,000, black) that is strong, slow and burns least and alone takes long trains up a steep line, and
  an express (£18,000, red) that is fast and burns most. A train can get another engine or other wagons at a
  station, for the price of what is new less two fifths of what goes. *Recommendation:* keep three; models of
  their own when the owner wants to spend on looks.
- **Q26** What does running a train cost? *Interim:* mostly coal for the work it does, at £24 to £36 a megajoule
  by engine instead of £5, so lifting, hauling and speed cost; the fixed upkeep fell by a fifth to pay for it.
  Coal is about a tenth of income, and was a fiftieth. An engine near the limit of its grip wastes coal
  (Q30.i18). *Recommendation:* keep.
- **Q27** Can a busy line be doubled? *Interim:* yes, as an order. A loop makes way for the second track, and
  on a busy line a train nearly always stands on it, so the click was refused just where it was needed. Now the
  track is laid and paid for the moment the loop is empty, and the player is told. *Recommendation:* keep.
- **Q28** Should the player tell trains when to run (timetables, priority)? *Interim:* no. Trains wait a third
  of the time, but there is a remedy already: of two scripted players alike in all else, the one that doubles
  busy lines wins two months sooner than the one that keeps them single. *Recommendation:* wait until the owner
  has run a busy line (Q17).
- **Q29** Should some places lie behind hills? *Interim:* yes, since the milestone of pull request 18: see
  Q30.i18 to Q34.i18. Before, places were settled where a line on the surface was easy, and the straight
  way over the land was the best on nine pairs of places in ten.
- **Q30.i18** What makes the land a question? *Interim:* a range of hills crosses every map, 44 m to 66 m high,
  with one gap and one saddle at least 800 m apart. A rich colliery and a crowded town lie beyond it. A line
  goes round through the gap, over the saddle or the crest at up to 6 %, or under it. An engine that pulls near
  the limit of its grip burns up to three times the coal for the same work, so a steep line is cheap to build
  and dear to run. Of 84 pairs of places on both sides of it (maps 401 to 412), the way over is the best on 52 %
  over 10 months and on 29 % over 40, the way through on 38 % and 56 %, the way round on 10 % and 15 %; before,
  on any land, the way over was the best on 89 % and 83 %. On the maps 401 to 500 a scripted player that weighs
  the ways wins 99, after 37 months in the mean with a loss counted as 60; one that always goes through 98,
  after 39; always over 93, after 39; always round 91, after 40. No fixed way is within a month of the best on
  more than 56 of them. *Recommendation:* keep the range; judge how it looks and feels before more kinds of it
  are made.
- **Q31.i18** How does the player compare the ways? *Interim:* with the surveyor (`P`): from one station or place to
  another it lays the way round, over and through side by side on the land, each with its price, length,
  steepest climb, the wagons a goods engine gets up it, the trains that suit it, and the time, coal and
  pay of a trip. A click builds the whole line with stations and a passing loop. A station whose
  track is taken at both ends gets another beside it, and the surveyor says so. *Recommendation:* keep the
  comparison. The owner should judge whether building by one click takes away the laying of track (Q1),
  which is the game; if so, the surveyor should only draw the lines and leave them to be laid.
- **Q32.i18** Can a line be bettered later? *Interim:* yes. Between two stations trains already run between, the
  surveyor also looks for the cut-off that saves most, and says what it costs, what it saves in a month and when
  it has paid for itself. New track laid by hand says so too. It is seldom worth it: after 30 months one of 70
  lines on the maps 1 to 30 had a cut-off that would pay for itself in two and a half years, because a tunnel
  costs as much as several years of the coal it saves. *Recommendation:* leave it so until the owner has played.
  If a tunnel should be the reward of a line that has grown, make the time a climb takes cost more on a busy
  line, rather than make tunnels cheaper still.
- **Q33.i18** Does every map have a range? *Interim:* yes, exactly one, wherever the seed puts it. *Recommendation:*
  let some maps be open country once there is more than one kind of land to tell apart.
- **Q34.i18** What do old games lose? *Interim:* a seed gives another map than before, so scores and seeds do not
  carry over, and unfinished games of older versions are refused. *Recommendation:* accept it while nobody
  outside plays.
- **Q35.i19** Which charters are there? *Interim:* three. A dividend (£700,000 of operating profit), a pit to
  work (so much coal from the rich colliery beyond the range to one place) and two towns to join (so many
  people between two named towns, none slower than a given speed). On the maps 601 to 660, each charter played
  for by a scripted player of its own, and that railway held against the other charters:

  | Played for | meets the dividend | the pit | the towns | lines, trains | tunnel | track |
  | --- | --- | --- | --- | --- | --- | --- |
  | a dividend | 80 % | 0 % | 7 % | 3.9, 9.8 | on 20 % | £523,000 |
  | a pit to work | 6 % | 72 % | 2 % | 1.1, 3.5 | on 51 % | £221,000 |
  | two towns to join | 32 % | 0 % | 72 % | 1.5, 3.2 | on 32 % | £240,000 |

  Two more were built and dropped. "A country to open" (many places grown by half) asked for the dividend's
  own railway: its player met the dividend on every one of eight maps, and sooner than the dividend's own
  player. "A town to supply" (ironware) could be drawn on three of eight maps and gave the dividend's railway
  again. *Recommendation:* keep the three. A fourth should ask for something no line is built for yet, such as
  a cargo that must arrive in time.
- **Q36.i19** Who sets a charter's terms, and how many are offered? *Interim:* the land, and at most three.
  The surveyor looks at the lines a charter could be met with, and only lines the capital can pay for count,
  up to £216,000. The pit's tonnage lies between what a single line carries and what a double one does; the
  towns' speed is 85 % of the best there is, which a train that waits in a loop misses. A map on which one
  could not be met does not offer it: 45 of the 60 maps offer all three, 14 two, one only the dividend.
  *Recommendation:* keep; a fixed speed was tried first, and on most maps no train could make it.
- **Q37.i19** What does the dividend ask? *Interim:* £700,000 instead of the £400,000 of Q7. The old figure
  was met on all of the maps 601 to 660 by one scripted player, half of them within 38 months, with about
  three lines each, and also by railways built for something else. *Recommendation:* keep it until the owner
  has played; £600,000 was met on 89 % of the maps 501 to 532 and 541 to 600.
- **Q38.i19** Can a charter be met with borrowed time or money, or changed? *Interim:* no. A company in debt
  has not met its charter, whatever it has carried, and the charter taken on the first day stays. After it is
  met, play goes on. *Recommendation:* keep; changing it later would make the first choice worth nothing.
- **Q39.i19** What do old games lose? *Interim:* nothing. Seeds keep their maps, and an unfinished game goes
  on for the £400,000 it was begun with. A game saved from now on cannot be read by an older version.
  *Recommendation:* keep.
