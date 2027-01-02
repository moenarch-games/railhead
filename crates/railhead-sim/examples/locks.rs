//! Lets the scripted player play the seeds from the first to the second argument for each charter,
//! looks ahead as the page does, and tells what makes it certain that trains lock each other in, how
//! often that is said before it happens, whether it happens if nobody listens, and whether what is
//! advised helps. The third argument is how many play at once. After it: `follows` has the player do
//! what is advised; `hands` does everything a hand could do to the railway of the 36th month, once each
//! on a copy; `before` has the trains let go by the rule of version 11, to compare; `keep DIRECTORY`
//! keeps the games as they are in the 48th month. `locks cost` reads such a game and tells how long a
//! look ahead takes.
mod surveys;

use std::collections::BTreeMap;
use std::time::Instant;

use railhead_sim::autoplay::{Manager, Plan};
use railhead_sim::charter::Kind;
use railhead_sim::command::Command;
use railhead_sim::foresee::{Cure, Lookout};
use railhead_sim::replay::{Record, Session};
use railhead_sim::scenario::Scenario;
use railhead_sim::signal::SignalKind;
use railhead_sim::survey::POUND;
use railhead_sim::track::{SegmentId, Spot, TrainId};
use railhead_sim::train::MAX_WAGONS;
use railhead_sim::world::{Event, MONTH, World};

/// How many ticks who listens takes to do what is advised: ten seconds.
const HEEDS: u64 = 200;
/// How long a lock may take to come if nobody listens, in months.
const WAITS: u64 = 31;

fn months(ticks: u64) -> f64 {
    ticks as f64 / MONTH as f64
}

fn name(command: &Command) -> String {
    let text = format!("{command:?}");
    let end = text.find([' ', '(']).unwrap_or(text.len());
    text[..end].into()
}

fn numbers(trains: &[TrainId]) -> String {
    let ids: Vec<String> = trains.iter().map(|id| id.0.to_string()).collect();
    ids.join(",")
}

/// A look ahead to its end, as if no time passed meanwhile.
fn looked(mut lookout: Lookout, world: &World) -> Lookout {
    lookout.look(world);
    while lookout.go_on(world) {}
    lookout
}

/// Does what is advised after `later` ticks, as soon as it can be done, and nothing else: whether one
/// of `whose` still locks afterwards, and the ticks until it was done.
fn follow(
    world: &World,
    whose: &[TrainId],
    cure: Option<&Cure>,
    later: u64,
) -> (bool, Option<u64>) {
    let mut world = world.clone();
    world.scenario.years = 1_000;
    world.take_events();
    let begun = world.tick;
    let mut done = None;
    while world.tick < begun + WAITS * MONTH {
        let gone = world.tick - begun;
        if let Some(cure) = cure.filter(|_| done.is_none() && gone >= later)
            && gone.is_multiple_of(10)
            && cure.is_due(&world)
        {
            let commands = cure.commands();
            if commands.iter().all(|command| world.apply(command).is_ok()) {
                done = Some(gone);
            }
        }
        world.cash = world.cash.max(100_000 * POUND);
        world.tick();
        let is_over = done.is_some_and(|done| gone > done + MONTH / 4);
        let awaits = cure.is_some_and(|cure| !is_over && cure.is_for_then());
        let locks = whose
            .iter()
            .any(|id| world.trains.get(id).is_some_and(|train| train.locked));
        if locks && !awaits && (done.is_none() || is_over) {
            return (true, done);
        }
    }
    (false, done)
}

/// What a word is worth: whether the trains lock if nothing is done, and what the advice does.
fn judge(world: &World, lookout: &Lookout) -> String {
    let jam = lookout.jam().expect("there is one");
    let cure = jam.cure.as_ref();
    let (locks, _) = follow(world, &jam.trains, None, 0);
    let mut text = format!("idle {}", if locks { "locks" } else { "goes" });
    let Some(cure) = cure else {
        return text + " cure None";
    };
    let about = format!("{cure:?}");
    text += &format!(" cure {}", &about[..about.find('(').unwrap_or(about.len())]);
    for later in [0, HEEDS, 1_200] {
        let (locks, done) = follow(world, &jam.trains, Some(cure), later);
        let what = match (locks, done) {
            (_, None) => "never",
            (true, _) => "locks",
            (false, _) => "frees",
        };
        text += &format!(" after {later} {what}");
    }
    text
}

struct Player {
    session: Session,
    manager: Manager,
    lookout: Lookout,
    head: String,
    /// The commands there were, those of the last time anything was done, and how it was before them.
    count: usize,
    last: Vec<Command>,
    before: World,
    /// The trains it was last told of, and when.
    told: Option<(Vec<TrainId>, u64)>,
    known: Option<u64>,
    follows: bool,
    out: Vec<String>,
}

impl Player {
    fn say(&mut self, text: &str) {
        let month = months(self.session.world.tick);
        self.out.push(format!("{} {month:.1} {text}", self.head));
    }

    /// Notes what was done since, and looks ahead.
    fn note(&mut self, before: World) {
        let commands = self.session.record().commands;
        if commands.len() > self.count {
            let fresh = commands[self.count..]
                .iter()
                .map(|(_, command)| command.clone());
            self.last = fresh.collect();
            self.count = commands.len();
            self.before = before;
            self.lookout.look(&self.session.world);
            self.known = None;
        }
    }

    /// Which of the last commands made the lock certain.
    fn cause(&self) -> String {
        let mut world = self.before.clone();
        for command in &self.last {
            if world.apply(command).is_err() {
                break;
            }
            if looked(Lookout::default(), &world).jam().is_some() {
                return name(command);
            }
        }
        "time".into()
    }

    /// Tells of what the look-out has found since.
    fn listen(&mut self) {
        if self.lookout.jam().is_some() && self.known.is_none() {
            self.known = Some(self.session.world.tick);
        }
        if self.lookout.is_looking() {
            return;
        }
        let known = self.known.take().unwrap_or(self.session.world.tick);
        let Some(jam) = self.lookout.jam().cloned() else {
            if self.told.take().is_some() {
                let by: Vec<String> = self.last.iter().map(name).collect();
                self.say(&format!("CLEARED by {}", by.join(",")));
            }
            return;
        };
        let is_known = self
            .told
            .as_ref()
            .is_some_and(|(trains, _)| trains.iter().any(|id| jam.trains.contains(id)));
        let world = &self.session.world;
        // The same trains lock once more after one was turned back.
        let is_next = self.told.as_ref().is_some_and(|(_, at)| *at <= world.tick);
        if (!is_known || is_next)
            && !jam
                .trains
                .iter()
                .any(|id| world.trains.get(id).is_some_and(|t| t.locked))
        {
            let lead = months(jam.at.saturating_sub(known));
            let text = format!(
                "{} {} in {lead:.2} by {} {}",
                if is_known { "AGAIN" } else { "SAID" },
                numbers(&jam.trains),
                self.cause(),
                judge(world, &self.lookout)
            );
            self.say(&text);
        }
        self.told = Some((jam.trains.clone(), jam.at));
        if self.follows
            && self.session.world.tick.is_multiple_of(HEEDS)
            && let Some(cure) = jam.cure.filter(|cure| cure.is_due(&self.session.world))
        {
            let before = self.session.world.clone();
            let commands = cure.commands();
            if commands
                .into_iter()
                .all(|command| self.session.apply(command).is_ok())
            {
                if let Cure::Sell(id) | Cure::SellThen(id) | Cure::SellFirst(id) = cure {
                    self.manager.part_with(id);
                }
                self.say(&format!("FOLLOWED {cure:?}"));
                self.note(before);
            }
        }
    }

    fn hear(&mut self, event: &Event) {
        if let Event::Locked { trains } = event {
            let known = self.lookout.jam().cloned();
            let known = known.as_ref();
            let held_by =
                |id: &TrainId| self.session.world.trains[id].hold.and_then(|hold| hold.by);
            let is_told = known.is_some_and(|jam| {
                let is_in = |id: &TrainId| jam.trains.contains(id);
                trains
                    .iter()
                    .any(|id| is_in(id) || held_by(id).is_some_and(|by| is_in(&by)))
            });
            // It was said that they would, but not yet what helps.
            let jam = known.filter(|_| is_told && self.told.is_none()).cloned();
            if let Some(jam) = jam {
                let known = self.known.unwrap_or(self.session.world.tick);
                let (who, lead) = (numbers(&jam.trains), months(jam.at.saturating_sub(known)));
                let cause = self.cause();
                self.say(&format!(
                    "SAID {who} in {lead:.2} by {cause} idle locks cure Late"
                ));
                self.told = Some((jam.trains, jam.at));
            }
            // What is known of may have come and gone.
            let stands = |id: &TrainId| {
                let train = self.session.world.trains.get(id);
                train.is_some_and(|train| train.locked) && !trains.contains(id)
            };
            let is_stale = known.is_some_and(|jam| {
                jam.at < self.session.world.tick && !jam.trains.iter().any(stands)
            });
            let word = match (is_told, is_stale) {
                (true, false) => "told",
                (true, true) => "STALE",
                _ => "UNTOLD",
            };
            self.say(&format!("LOCKED {} {word}", numbers(trains)));
        }
        self.lookout.hear(&self.session.world, event);
    }
}

/// What a game's trains carried and how long they waited, and how long its ticks took.
#[derive(Default)]
struct Flow {
    carried: u32,
    waited: u32,
    out: u32,
    /// The longest any train waited for track, in ticks.
    longest: u64,
    /// The ticks in which a second track was ordered and not laid yet.
    ordered: u64,
    /// In milliseconds.
    took: Vec<f32>,
}

impl Flow {
    fn tick(&mut self, world: &mut World) {
        let begun = Instant::now();
        world.tick();
        self.took.push(begun.elapsed().as_secs_f32() * 1_000.0);
        let waiting = world.trains.values().filter(|train| train.waits());
        let waits = waiting.map(|train| world.tick - train.held_since);
        self.longest = self.longest.max(waits.max().unwrap_or(0));
        self.ordered += u64::from(!world.orders.is_empty());
        if world.tick.is_multiple_of(MONTH) {
            let month = world.months[0];
            self.carried += month.carried;
            self.waited += month.waited;
            self.out += month.out;
        }
    }

    fn tell(&mut self) -> String {
        self.took.sort_by(f32::total_cmp);
        let at = |share: f64| self.took[((self.took.len() - 1) as f64 * share) as usize];
        format!(
            "carried {} waited {:.1} % longest {:.1} ordered {:.1} ticks {:.1} s, 999 of 1000 under {:.1} ms, longest {:.1} ms",
            self.carried,
            100.0 * f64::from(self.waited) / f64::from(self.out.max(1)),
            months(self.longest),
            months(self.ordered),
            self.took.iter().sum::<f32>() / 1_000.0,
            at(0.999),
            at(1.0),
        )
    }
}

/// A new game, in which trains are let go by the rule of version 11 if it is to be as it was before.
fn begin(seed: u64, before: bool) -> Session {
    let session = Session::new(seed, Scenario::FIRST_PAYING_LINE);
    if !before {
        return session;
    }
    let record = Record {
        once_until: u64::MAX,
        ..session.record()
    };
    Session::resume(record).expect("a new game")
}

fn play(seed: u64, own: usize, asks: &Asks) -> Vec<String> {
    let mut session = begin(seed, asks.before);
    let mut charters = vec![session.world.scenario.charter];
    let drawn = Kind::ALL
        .iter()
        .filter_map(|kind| session.world.charter_of(*kind));
    charters.extend(drawn);
    let Some(charter) = charters.get(own).copied() else {
        return Vec::new();
    };
    session.world.take_charter(charter);
    let mut manager = Manager::default();
    manager.ways = Some(surveys::ways(&session, &Plan::ALLROUND));
    let mut player = Player {
        before: session.world.clone(),
        session,
        manager,
        lookout: Lookout::default(),
        head: format!("{seed} {own}"),
        count: 0,
        last: Vec::new(),
        told: None,
        known: None,
        follows: asks.follows,
        out: Vec::new(),
    };
    let mut met = None;
    let mut flow = Flow::default();
    while player.session.world.outcome.is_playing() && player.session.world.months_left() > 0 {
        if player.session.world.tick.is_multiple_of(200) {
            let before = player.session.world.clone();
            player.manager.manage(&mut player.session);
            player.note(before);
        }
        // Less than a slow machine gets done at the highest speed.
        for _ in 0..15 {
            player.lookout.go_on(&player.session.world);
        }
        player.listen();
        let world = &player.session.world;
        if asks.hands && own == 0 && world.tick == 36 * MONTH {
            let told = hands(world, &player.head);
            player.out.extend(told);
        }
        if let Some(directory) = &asks.keep
            && world.tick == 48 * MONTH
        {
            let text = serde_json::to_string(&player.session.record()).expect("plain data");
            std::fs::write(format!("{directory}/{seed}-{own}.json"), text).expect("written");
        }
        flow.tick(&mut player.session.world);
        let world = &player.session.world;
        if met.is_none() && world.cash >= 0 && world.standing().is_met() {
            met = Some(world.tick.div_ceil(MONTH));
        }
        for event in player.session.world.take_events() {
            player.hear(&event);
        }
    }
    let kind = name_of(&charter);
    player.say(&format!("GAME {kind} met {met:?} {}", flow.tell()));
    player.out
}

fn name_of(charter: &railhead_sim::charter::Charter) -> String {
    let text = format!("{charter:?}");
    text[..text.find(' ').unwrap_or(text.len())].into()
}

/// A few of `list`, evenly spread.
fn some<T>(list: Vec<T>, most: usize) -> Vec<T> {
    let step = list.len().div_ceil(most).max(1);
    list.into_iter().step_by(step).collect()
}

/// Everything a hand might do to a running railway, once each on a copy.
fn hands(world: &World, head: &str) -> Vec<String> {
    if looked(Lookout::default(), world).jam().is_some() {
        return Vec::new();
    }
    let network = &world.network;
    let free = network
        .segments
        .iter()
        .filter(|(_, track)| track.station.is_none());
    let free: Vec<SegmentId> = free.map(|(id, _)| *id).collect();
    let middle = |id: SegmentId| Spot {
        segment: id,
        along: network.segments[&id].length() / 2.0,
    };
    let mut deeds: Vec<(&str, Vec<Command>)> = Vec::new();
    // Loops, and one of two tracks: with the piece gone every route still has its way.
    let keeps_ways = |id: &SegmentId| {
        let mut after = world.clone();
        after.apply(&Command::Remove(*id)).is_ok()
            && after.trains.iter().all(|(id, train)| {
                let stops = train.route.clone();
                after
                    .survey(&Command::SetRoute { train: *id, stops })
                    .is_ok()
            })
    };
    let spare = some(free.iter().copied().filter(keeps_ways).collect(), 8);
    deeds.extend(spare.into_iter().map(|id| {
        (
            "take up a loop or a second track",
            vec![Command::Remove(id)],
        )
    }));
    let posts = some(network.signals().map(|(post, _)| post).collect(), 6);
    deeds.extend(
        posts
            .into_iter()
            .map(|post| ("take a signal away", vec![Command::RemoveSignal(post)])),
    );
    for id in some(free.clone(), 6) {
        let at = middle(id);
        let forward = id.0 % 2 == 0;
        let signal = |every, kind| Command::PlaceSignal {
            at,
            forward,
            kind,
            every,
        };
        let left = forward;
        deeds.extend([
            ("place a signal", vec![signal(None, SignalKind::Block)]),
            (
                "place a row of signals",
                vec![signal(Some(300.0), SignalKind::Junction)],
            ),
            ("lay a loop", vec![Command::BuildLoop { at, left }]),
        ]);
        for (label, reach) in [("double a line", None), ("double 600 m of it", Some(600.0))] {
            let sign = Vec::new();
            deeds.push((
                label,
                vec![Command::LaySecond {
                    at,
                    left,
                    reach,
                    sign,
                }],
            ));
        }
    }
    for (id, train) in &world.trains {
        let (train, (engine, wagons)) = (*id, train.make());
        let route = &world.trains[id].route;
        let refit = |count| Command::Refit {
            train,
            engine,
            wagons: vec![wagons[0]; count],
        };
        deeds.extend([
            ("make a train longer", vec![refit(MAX_WAGONS)]),
            ("make a train shorter", vec![refit(2)]),
            ("turn a train back", vec![Command::TurnBack(train)]),
            ("sell a train", vec![Command::SellTrain(train)]),
            (
                "stop a train",
                vec![Command::SetRunning {
                    train,
                    running: false,
                }],
            ),
        ]);
        let calls = |station| route.iter().any(|stop| stop.station == station);
        let mut others = world.trains.values().map(|other| &other.route);
        if let Some(other) = others.find(|other| !other.iter().any(|stop| calls(stop.station))) {
            deeds.push((
                "send a train to another line",
                vec![Command::SetRoute {
                    train,
                    stops: other.clone(),
                }],
            ));
        }
        if let Some(first) = route.first() {
            let buy = Command::BuyTrain {
                station: first.station,
                engine,
                wagons: wagons.to_vec(),
            };
            let goes = Command::SetRoute {
                train: TrainId(0),
                stops: route.clone(),
            };
            deeds.push(("buy a train", vec![buy, goes]));
        }
    }
    let mut counts: BTreeMap<&str, [usize; 2]> = BTreeMap::new();
    let mut out = Vec::new();
    for (label, commands) in deeds {
        let mut lookout = looked(Lookout::default(), world);
        let mut after = world.clone();
        after.cash = 10_000_000 * POUND;
        let is_done = commands.into_iter().all(|command| {
            let newest = after.trains.last_key_value().map(|(id, _)| *id);
            let command = match command {
                Command::SetRoute {
                    train: TrainId(0),
                    stops,
                } => Command::SetRoute {
                    train: newest.expect("one was bought"),
                    stops,
                },
                other => other,
            };
            after.apply(&command).is_ok()
        });
        let count = counts.entry(label).or_default();
        if !is_done {
            count[1] += 1;
            continue;
        }
        count[0] += 1;
        lookout = looked(lookout, &after);
        if let Some(jam) = lookout.jam() {
            let lead = months(jam.at - after.tick);
            out.push(format!(
                "{head} HAND {label}: {} in {lead:.2} {}",
                numbers(&jam.trains),
                judge(&after, &lookout)
            ));
        }
    }
    for (label, [done, refused]) in counts {
        out.push(format!(
            "{head} HANDS {label}: done {done} refused {refused}"
        ));
    }
    out
}

/// How long a look ahead at the game read takes, and the longest bit of it.
fn cost() {
    let text = std::io::read_to_string(std::io::stdin()).expect("a game");
    let record: Record = serde_json::from_str(&text).expect("a game");
    let session = Session::resume(record).expect("of this version");
    let world = &session.world;
    let mut lookout = Lookout::default();
    lookout.look(world);
    let (mut all, mut most, mut bits) = (0.0, 0.0f64, 0);
    let mut is_on = true;
    while is_on {
        let begun = Instant::now();
        is_on = lookout.go_on(world);
        let took = begun.elapsed().as_secs_f64() * 1_000.0;
        (all, most, bits) = (all + took, most.max(took), bits + 1);
    }
    let found = if lookout.jam().is_some() {
        "locks"
    } else {
        "goes"
    };
    println!(
        "{} trains {found} {all:.0} ms in {bits} bits, longest {most:.1} ms",
        world.trains.len()
    );
}

struct Asks {
    before: bool,
    follows: bool,
    hands: bool,
    keep: Option<String>,
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments.first().is_some_and(|word| word == "cost") {
        return cost();
    }
    let number = |index: usize, missing: u64| {
        let text = arguments.get(index);
        text.map_or(missing, |text| text.parse().expect("a number"))
    };
    let (first, last, threads) = (number(0, 1), number(1, 20), number(2, 4));
    let place = |word: &str| arguments.iter().position(|other| other == word);
    let asks = Asks {
        before: place("before").is_some(),
        follows: place("follows").is_some(),
        hands: place("hands").is_some(),
        keep: place("keep").and_then(|index| arguments.get(index + 1).cloned()),
    };
    let games: Vec<(u64, usize)> = (first..=last)
        .flat_map(|seed| (0..3).map(move |own| (seed, own)))
        .collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((seed, own)) = games.get(index) else {
                        return;
                    };
                    for line in play(*seed, *own, &asks) {
                        println!("{line}");
                    }
                }
            });
        }
    });
}
