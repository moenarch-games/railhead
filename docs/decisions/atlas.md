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
- **D17.i29** (owner, 2026-12-30): The models live in this repository, with the recipes that build them. The
  owner had said of Household: "I think we shouldn't commit models to asset-tooling anymore, because it will
  bloat the repo. We should let the models be in household or create special kits and push them to moenarch-games,
  if we are dealing with shared assets." Asked whether kits that only one game uses, Railhead's named among
  them, should move into that game, the owner answered "Yes". That supersedes I2; asset-tooling stays the tool.
- **D18.i35** (owner, 2027-01-02): The dispatcher avoids locks. The owner had been asked: "Railhead: the game now warns
  before trains lock each other in (all 47 locks on 200 fresh maps were announced), but the dispatcher still drives
  trains into a lock. Stopping that changes how every game goes on and needs a new save version. What next for
  Railhead?" The answer: "Dispatcher avoids locks", which read: "Start a worker now: the dispatcher no longer sends
  trains into a lock; old saves get a new version." That answers Q65.i33. How it avoids them and what an old save does
  were not asked: Q67.i35 to Q72.i35.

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
  both lines into one block (since pull request 21 only if both or neither have signals, Q44.i21). Neither
  joins the lines. *Recommendation:* keep; the choice between cheap and slow or dear and free is the point.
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
  Since pull request 21 it is laid at once in most cases: Q41.i21.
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
- **Q40.i21** What can be done about a line that runs? *Interim:* four things, or nothing. A click on its two
  stations with the surveyor (`P`) sets other or more trains, more loops, a second track and a cut-off beside
  what the line brings now, each with its price, the trains the line then suits, what it brings a month more
  and when that has paid for itself. Until now the surveyor spoke of the cut-off alone, which was worth it least
  of all. What makes a line full comes from rules that were there: a place that is served well sends more. On
  43 lines of the maps 741 to 760, tried one by one for 30 months after month 24, the best was a second track on
  22, loops on 8, a cut-off on 5 and nothing on 8; on 21 lines two or more of them paid. Another line beside the
  first was tried and paid on one of 27, so it is not offered. *Recommendation:* keep the four.
- **Q41.i21** What becomes of trains on a line that gets its second track? *Interim:* they are set over to the
  track beside them, at most 14 m away, if they are under way on what is now the wrong one or on a loop that
  makes way, and go on. Only while one stands between the new points and a platform somebody has yet to leave is
  the track an order, as in Q27. Before, trains caught on the wrong track kept their line shut for months.
  Letting the line run empty first was tried: on a busy line it never came to that. *Recommendation:* keep,
  though a train that jumps sideways is not what a railway does; a short pause with a word about it would be
  the place to spend on looks.
- **Q42.i21** How many trains does a single line hold? *Interim:* one more than it has passing loops, and the
  surveyor recommends no more. That is measured, not a new rule: a third train on a line with one loop carries
  nothing more. *Recommendation:* keep; so loops are the cheap answer to a full line and a second track the
  dear one that lasts longer.
- **Q43.i21** Is a cut-off or a tunnel worth it on a line that runs? *Interim:* seldom, as Q32.i18 has it. It was
  the best answer on 5 of 43 lines; before, no scripted player built one. A climb takes at most about a seventh of
  a trip. Weaker engines on climbs were tried, so that a busy line would feel its hills more: companies then chose
  gentler lines from the start, and no more cut-offs paid. *Recommendation:* leave it. It is the right answer
  now and then, and need not be more.
- **Q44.i21** What if a line without signals crosses one with signals on the level? *Interim:* it stays out of the
  other's block, and only the crossing itself is shared. Before, one crossing made one block of both lines, so
  that the loops of the one were of no use and trains locked each other in. *Recommendation:* keep.
- **Q45.i21** What do games begun before this lose? *Interim:* an unfinished game goes on if every command in it
  still does the same: always without a second track, seldom with one. Of 96 games saved by the version before,
  56 had no second track and all went on as they were; of 40 with one, 2 did, and 38 are refused with a word
  why. *Recommendation:* accept it. To go on with those too, the game would have to keep the old rules beside
  the new ones for as long as such saves exist.
- **Q46.i21** How sure must the surveyor be? *Interim:* it reckons with the trains a line suits as if they ran at
  once. Over 30 months loops brought what was reckoned (£29,000 for £32,000 a line). A second track brought
  £75,000 for £126,000, above all with passengers; on the one map looked at closely its trains came one by
  one, as people did.
  *Recommendation:* leave it until the owner has played; if it misleads, say "in the long run" beside it.
- **Q47.i21** Has the dividend become too easy? *Interim:* it stays at £700,000, as D11.i20 says. The scripted
  player that plays for it now meets it on 92 % of the maps 741 to 800, and under the rules before on 85 %; the
  pit stands at 71 % (69 %) and the towns at 75 % (68 %). *Recommendation:* keep it until the owner has played.
  A person seldom does everything that pays at the moment it pays.
- **Q48.i21** Should trains never lock each other in on a line without signals? *Interim:* it still happens where
  a company has many trains: the dispatcher looks 300 positions ahead over all of them and then lets a train
  go. The game says so and offers the way out. It came up in 1 of the 171 trials of 30 months behind Q40.i21.
  *Recommendation:* let it look only at trains that can meet, when the next change ends old games anyway.
- **Q49.i26** What does the country look like, and who lives in it? *Interim:* Britain in the summer of 1838:
  small fields with hedges round the towns, oak and beech woods with firs higher up, people in top hats, bonnets and
  smocks, a carter with a horse. Platforms show the number that waits, up to 150; works smoke and are manned by what
  they make; an engine's smoke by how hard it works. Seasons do not change: hay, corn and stubble stand side by side
  all year. *Recommendation:* keep; let the fields follow the months if the owner wants the calendar to be seen.
- **Q50.i26** May the picture cost more? *Interim:* yes. A grown map with 12 trains takes 5 to 8 ms a frame at
  1920x1080 on an RTX 3060 Ti where it took 2 to 3, and the page loads 5 MB more. Without a graphics card the
  game shows less and stays about as fast as it was. *Recommendation:* keep; a choice of detail in the menu, should
  somebody's machine be too slow for it.
- **Q51.i30** How sure must the surveyor be? *Interim:* it tries each remedy on paper: a copy of the company runs 30
  months with it and without it, three times over. The player is told the mean, the least and the most, and a word for
  how far the three agree: steady, it varies, a gamble. On the maps 821 to 880 the mean error of a month is £60 for
  trains, £90 for loops, £260 for a second track and £20 for a cut-off, where it was £1,520, £1,220, £2,910 and
  £1,170. That is so good because the trial is the game itself. If the player waits 1,500 ticks first, it is £420 to
  £780; if the company goes on building, £340, £970, £1,890 and £1,530. The panel says that a month may then bring
  £2,000 more or less; that held in 164 of 217 cases, and in 54 of 86 for second tracks. "Steady" speaks of the trials
  alone. *Recommendation:* keep, and name a wider margin for second tracks: 80 of the 86 brought no more than £5,000
  less than was said. It takes up what Q46.i21 left open.
- **Q52.i30** Is picking the right remedy worth enough? *Interim:* the four are as they were (Q40.i21); what was wrong
  was the advice. On 135 lines of the maps 821 to 880 a line is worth £64,600 more after 30 months to who does what
  the surveyor says (£42,200 before), £43,900 to who always lays a second track, £29,900 to who always lays loops,
  £3,400 with cut-offs and £600 with trains. If the company builds on, it is £48,400 against £33,300 and £28,500. A
  second track was best on 48 lines, loops on 38, other trains on 5, a cut-off on 4, nothing on 40. Over a whole game
  it is worth far less: the scripted player who asks has the profit of £700,000 after 45.6 months in the mean, one who
  only lays loops after 47.4, one who only lays second tracks after 48.9 and one who betters nothing after 53.9 (a
  loss counts as 72). *Recommendation:* keep. A game is decided more by which lines are laid than by how they are
  bettered; if bettering is to weigh more in the end, that is a matter of what lines are worth and of the charters,
  not of the surveyor.
- **Q53.i30** May a train be bought that would lock the others in? *Interim:* no. If the trains could not get past
  each other with it, the purchase is refused with a word why. Trains sold onto a platform the others needed were the
  cause of most locks, not how far the dispatcher looks; it now also thinks only of trains whose ways meet, as Q48.i21
  recommends. On the maps 821 to 880 no train was locked in in 664 trials of 30 months; under the rules before it came
  up in 23 of 272. It can still happen: in old games, and where a player takes up track or sends trains another way.
  *Recommendation:* keep.
- **Q54.i30** Are other trains and cut-offs too seldom the right answer? *Interim:* yes, they stay as they are: best
  on 5 and 4 of 135 lines, and seldom by much, though one cut-off (map 824) was worth £130,000 more than anything
  else. The scripted company buys trains that suit its lines, so there is little left to better; a player who bought
  the wrong ones will see it more often. *Recommendation:* leave it until the owner has played.
- **Q55.i30** What do games begun before this lose? *Interim:* nothing more than before. A game of versions 7 to 10 is
  played by the dispatcher's old rule up to where it was saved and goes on by the new one. All of 96 games saved by
  the version before went on as they were, 31 of them with a second track. What Q45.i21 says of games older than that
  still holds, and an older version cannot read a game saved from now on. *Recommendation:* keep.
- **Q56.i30** May the surveyor take its time? *Interim:* yes. All four remedies take about two seconds of reckoning a
  line on a desktop, up to five on a grown railway, done a bit in each frame while the game goes on; in the browser it
  was not measured. *Recommendation:* keep, and try fewer train counts if it is felt to be slow.
- **Q57.i31** How far may what comes lie from what the surveyor says, if the company builds on? *Interim:* the panel
  names a lower and an upper figure for each remedy, and no longer the same £2,000 for all. For passengers one more
  trial has another line draw on the same towns; to the least and the most of the trials an allowance by cargo is
  added: £2,000 below and £1,500 above for passengers, £1,000 and £2,000 for logs, £3,000 and £4,500 for ore, £1,500
  and £1,000 for the rest, 1.7 times as much for a second track. The allowances were measured on the maps 741 to 880
  and judged once on 881 to 960:

  | Remedy | Cases | Held with £2,000 | Held now | From the lower to the upper figure |
  | --- | --- | --- | --- | --- |
  | Other or more trains | 23 | 17 | 16 | £3,800 |
  | Loops | 114 | 96 | 101 | £4,700 |
  | Second track | 115 | 75 | 105 | £9,600 |
  | Cut-off | 24 | 17 | 19 | £4,800 |

  With £2,000 the figures were £4,000 apart. The margin holds in about nine cases of ten for loops and second tracks,
  and not for cut-offs and trains. Of the seven misses with trains four lay less than £500 outside. Over all maps
  looked at it held for trains in 53 of 60 cases and for cut-offs in 58 of 68. What makes the outcome stray is not
  which lines the company lays but that they share a place with the one that was bettered: another line to a town
  takes passengers from it, a line that carries on what a mill makes adds to it. *Recommendation:* keep. It takes up
  the wider margin that Q51.i30 recommends. A wider allowance for trains and cut-offs would have to be judged on maps
  from 1041. The surveyor takes no longer than before: 1.1 seconds a line on a desktop and 1.5 as WebAssembly, on the
  maps 821 to 826.
- **Q58.i31** What do "steady", "it varies" and "a gamble" mean? *Interim:* they go by the lower figure. Steady: it is
  at least half of what is said. It varies: it is something. A gamble: it may be nothing. On the maps 881 to 960
  "steady" was said 71 times and at least half came in 64; "it varies" 63 times and something came in 62; "a gamble"
  142 times, and nothing came in 22 and less than half in 39. Before, "steady" was said of 243 of the 276, and in 17
  of those nothing came. *Recommendation:* keep. That half of all is now a gamble is true of small gains: they are
  £2,200 a month in the mean, less than one more line to the same town may take.
- **Q59.i31** Is the margin for ore too wide to be of use? *Interim:* it stays. An ore line gains where another line
  brings its works coal, by an amount the trials cannot tell beforehand, so £10,600 lie between the two figures; it held
  in 49 of 50 cases. *Recommendation:* keep until the owner has played, then narrow it on fresh maps.
- **Q60.i31** What becomes of old games whose trains will lock each other in? *Interim:* nothing is changed in them.
  After loading, a copy of the game runs 30 months on. If trains lock in it, the game says which and when, and which
  one to turn back or to sell so that the others get by; the copy has tried that, too. The word stays until something
  is done. The three games known to lock (maps 718, 719 and 720) have the trap already shut when they are loaded: a
  train too many stands at the platform the others need. Of 540 games of version 10 on the maps 601 to 700 and 961 to
  1040, 15 lock; all 15 were foreseen, what was advised helped in all, and no other game was warned of. No game is
  refused that opened before, and saves keep their version. *Recommendation:* keep. To set it right unasked would
  turn or sell a train the player did not touch.
- **Q61.i31** Should the game look ahead for locks all the time? *Interim:* no, only after loading and until what it
  found is dealt with. It is up to two seconds of reckoning, spread over the frames. But trains can still lock in
  games begun now, though a train that would lock the others in is not sold (Q53.i30): it came up in 2 of 540 games
  of version 11 (maps 1020 and 1031), and who does not load the game again hears of it only when it has happened.
  *Recommendation:* look ahead after every purchase of a train as well, in a step of its own.
- **Q62.i33** What happens when something the player does makes it certain that trains will lock each other in?
  *Interim:* it is done, and said at once. Only a train that closes the line the moment it is bought is refused, as
  before (Q53.i30). After every purchase, route, track and signal, and after loading, a copy of the game runs 30 months
  on; if trains lock in it, a box over the tools names them, when, and what helps. This takes up Q61.i31. Nothing more is
  refused, because signals and track are laid step by step and are often wrong only until the next step is done, because
  the answer takes up to some seconds, and because a refusal would change what saved games mean. On copies of 200
  railways of the scripted company (maps 1241 to 1440, month 36) these deeds made a lock certain:

  | What is done | Times | Locks |
  | --- | --- | --- |
  | A signal placed somewhere on the line | 910 | 77 % |
  | A row of signals, one way | 868 | 79 % |
  | A train sent to another line | 1,241 | 77 % |
  | A second track laid for 600 m | 220 | 15 % |
  | A second track for the whole line | 141 | 12 % |
  | A loop or a second track taken up | 1,144 | 12 % |
  | A train turned back | 122 | 4 % |
  | A signal taken away | 520 | 0.6 % |
  | A train bought that is not refused | 529 | 0.4 % |
  | A loop laid, a train sold, stopped, made longer or shorter | 5,169 | 0 |

  A signal is placed at random there, which a player does not do. In the games the company played itself, 18 of 539
  locked, 47 times, and all 47 were said before; every one of the 47 words came true when nobody listened. With the
  advice taken 4 games locked, 7 times. What made the lock certain was a second track in 10 of 19 cases, a train bought
  or given a route in 8, new track in one; the other 28 were the same trains once more after one was turned back.
  Half of the 19 were known less than a month ahead, which is a minute, and the shortest 15 seconds.
  *Recommendation:* keep.
- **Q63.i33** What is advised first? *Interim:* what costs nothing: turn a train back, now or once they have locked;
  take away the signals, or give back the route, that were not there when all was well; only then sell a train, one that
  stands in a station before others. Each is tried on a copy, and only what helps for 30 months is said. Of 47 words 41
  carried advice that freed the trains, also when it was taken ten seconds later. In 4 no single step was enough: the
  train is named whose sale gives the most time, with the word that one alone is not enough. In 2, both on one
  overfull railway (map 1253), what was advised did not hold; the game looks anew after every deed and says so. A train that was just bought loses 60 % of its price when it is sold
  again. *Recommendation:* keep. If the loss annoys, pay the full price back for a train sold within a month.
- **Q64.i33** How far does it look, and how much of each frame may it take? *Interim:* 30 months, anew after 15 in which
  nothing was done, 4 milliseconds a frame. In games of month 48 a look takes 0.08 seconds of reckoning in the median and
  0.3 or less in nine of ten; with a lock to solve 0.9 in the median; the worst of 539 took 4.9 seconds, 6.4 as
  WebAssembly under Node, which is half a minute of frames. WebAssembly takes about half as long again as the desktop. A
  single step stays under 5 milliseconds as a rule; the longest was 33, and 57 as WebAssembly: one tick in which the
  dispatcher searches a way. *Recommendation:* keep, and look at the dispatcher's search if it is felt.
- **Q65.i33** Should the dispatcher not drive trains into a lock at all? *Interim:* it still does. It sees to it that each
  train can go on once, not that all can go on for ever, and it may prefer a way on which two meet though another is
  free. To change that changes how every game goes on, so it needs a new version of the saves. *Recommendation:* make it
  the next step for trains, if the owner finds after playing that the word comes too often.
  *Answered by D18.i35.*
- **Q66.i33** What does "Sell at stop" do in a train's panel? *Interim:* a train can be sold only where it stands in a
  station, so one that is under way can be marked, and goes at its next stop. The mark is not saved with the game.
  *Recommendation:* keep.
- **Q67.i35** How does the dispatcher avoid a lock? *Interim:* before a train goes, it looks whether all trains it can
  meet could still go on for ever afterwards, each coming to its stations again and again. If not, the train takes
  another way that is free, up to 10 km longer, and if there is none it waits. Nothing is asked of the player. On the
  maps 1641 to 1840, read once with the final rules, 542 games of the scripted company for its three charters, played
  by the rule before and by this one:

  | | Before | Now |
  | --- | --- | --- |
  | Games in which trains lock | 13 | 1 |
  | Locks | 50 | 16 |
  | Locks not said before | 0 | 0 |
  | Words that did not come true | 0 | 0 |
  | Dividend met, mean month | 87 %, 47.8 | 88.5 %, 47.3 |
  | Pit met, mean month | 79 %, 52.7 | 79 %, 52.5 |
  | Towns met, mean month | 73 %, 54.0 | 75 %, 53.5 |
  | Units carried in a game | 7,176 | 7,242 |
  | Time trains wait | 15.6 % | 15.4 % |

  A charter not met counts as month 72. Nobody who met a charter before misses it now, and six more meet it. The mean
  month is 0.4 earlier (standard error 0.1). Most of that comes from games in which no train locked before, probably
  because a train now takes another free way where it used to wait. *Recommendation:* keep.
- **Q68.i35** May a train stand at a clear signal? *Interim:* yes, where going on would lock the trains in later. What
  signals mean is the same: a closed one is never passed. A click on the train says for whom it waits. Before, the
  dispatcher did not look ahead at all where signals stand. *Recommendation:* keep; if it puzzles, show such a train
  in a colour of its own in the traffic view.
- **Q69.i35** What about a second track that would lock the trains in? *Interim:* it is ordered and laid when that is
  over, as it was already for a train in its way. This was the most frequent cause: 16 of 27 games with a lock on the
  maps 1041 to 1440. Of 60 moments at which a line with three trains (seed 1140) can be doubled, 26 led to a lock
  before and none does now; 32 times the track had to wait, up to 52 seconds. Where the trains never leave it a moment
  it stays ordered, and the game says so after a month and every six more. *Recommendation:* keep, and let an order be
  taken back when it is next worked on.
- **Q70.i35** Which locks are left? *Interim:* those for which there is no way out. In the games of the company on 800
  maps (1041 to 1840) there were two, on the maps 1362 and 1774: a second train is bought for a line on which two can
  never pass each other, and both are lost while each still stands in its station. What a player does can still make a
  lock certain. On copies of 100 railways (maps 1641 to 1740, month 36):

  | What is done | Times | Locks |
  | --- | --- | --- |
  | A signal placed somewhere on the line | 456 | 76 % |
  | A row of signals, one way | 433 | 78 % |
  | A train sent to another line | 610 | 73 % |
  | A loop or a second track taken up | 596 | 11 % |
  | A train turned back | 64 | 1.6 % |
  | A train stopped | 754 | 0.1 % |
  | A second track laid, for 600 m or the whole line | 193 | 0 |
  | A train bought that is not refused | 297 | 0 |
  | A loop laid, a signal taken away, a train sold, made longer or shorter | 1,940 | 0 |

  In a sample of 103 such cases every one was lost at the moment of the deed, whatever the trains did then. All were
  said at once. Signals are placed at random there, which a player does not do. A train that could go on, but only by
  shutting others in for good, stays where it is and counts as locked in, so that it is spoken of too.
  *Recommendation:* keep.
- **Q71.i35** What becomes of older saves? *Interim:* nothing is lost, which is how D15.i24 is read here though it was
  asked about charters. A save of version 7 to 11 is played by the rule of its time up to where it was saved, so the
  company is found as it was left, and goes on by the new rule. One of version 7 or 8 that has a second track may
  still be refused, with a word why (Q45.i21). All 356 saves of version 11 that were tried gave the same state. On
  loading the player is told: "New since you saved: a train waits where it would lock others in." Trains that are
  locked in already stay so, with the word and the advice of Q62.i33. An older game cannot read a new save.
  *Recommendation:* keep. The old rules have to stay in the code for as long as such saves are to be read.
- **Q72.i35** How far does the dispatcher look, and what may it cost? *Interim:* at 2,000 positions of the trains that
  can meet, then at those of each line by themselves. If it still does not know, it lets the train go, so that nobody
  waits for nothing. That could let a lock through; in these games it did not. The longest tick of a game is 33 ms at
  worst and 5 ms in nine of ten games (27 and 3 before), and 999 of 1,000 ticks take less than 3.3 ms in all but one
  game of a hundred (0.9). That is on a machine that plays four games at once; the four slowest of them played again
  alone have no tick over 11 ms up to month 48, and 14 as WebAssembly under Node. A look ahead takes 0.08 seconds of
  reckoning in the median, 0.3 in nine of ten games and 2.1 at worst; on the maps 1441 to 1640 one took 8.8.
  *Recommendation:* keep.
