//! Trains: what they are made of and how they run along the track they hold.

use serde::{Deserialize, Serialize};

use crate::cargo::{Cargo, Wagon};
use crate::dispatch::{FOULING, SIGNAL_STOP};
use crate::hash::Hasher;
use crate::signal::Post;
use crate::survey::{Money, POUND};
use crate::track::{Leg, Network, SegmentId, StationId, TrainId};
use crate::traffic::Month;

/// Simulation steps in a second.
pub const TICKS_PER_SECOND: u32 = 20;
const DT: f64 = 1.0 / TICKS_PER_SECOND as f64;

/// The most wagons a train has.
pub const MAX_WAGONS: usize = 8;
/// Lengths over buffers, in metres. Rolling stock is drawn and simulated at about twice its real
/// size, so that a train can be read from above.
pub const ENGINE_LENGTH: f64 = 22.0;
pub const WAGON_LENGTH: f64 = 14.0;

/// What a train resists on the level, as a slope.
const ROLLING: f64 = 0.004;
/// A train that is too heavy for its climb still creeps.
pub(crate) const CREEP: f64 = 1.2;
pub(crate) const BRAKING: f64 = 0.55;
/// Sideways acceleration a curve may cause.
const SWAY: f64 = 1.1;
/// Where a train stops short of the end of a platform.
pub(crate) const PLATFORM_END: f64 = 7.0;

/// The part of its grip a climb may take for an engine to get going on it.
pub const SURE: f64 = 0.95;
/// How much more coal an engine burns for the same work when it pulls as hard as it can.
const WASTE: f64 = 2.0;

/// A kind of engine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Engine {
    /// Cheap, and good enough for most.
    #[default]
    Tank,
    /// Strong and slow: a long train up a steep line.
    Goods,
    /// Fast and dear: it earns that only where the line lets it run.
    Express,
}

/// What there is to know about a kind of engine.
struct Build {
    name: &'static str,
    price: Money,
    /// What it costs a month, whether it runs or not.
    upkeep: Money,
    mass: f64,
    /// Watts at the wheels, and the most the wheels can pull before they slip, in newtons.
    power: f64,
    grip: f64,
    top_speed: f64,
    /// Pounds for the coal that does a megajoule of work, if it hardly strains.
    burns: f64,
}

impl Engine {
    pub const ALL: [Self; 3] = [Self::Tank, Self::Goods, Self::Express];

    fn build(self) -> Build {
        match self {
            Self::Tank => Build {
                name: "Tank engine",
                price: 9_000 * POUND,
                upkeep: 130 * POUND,
                mass: 42_000.0,
                power: 430_000.0,
                grip: 88_000.0,
                top_speed: 22.0,
                burns: 17.0,
            },
            Self::Goods => Build {
                name: "Goods engine",
                price: 13_000 * POUND,
                upkeep: 190 * POUND,
                mass: 62_000.0,
                power: 750_000.0,
                grip: 120_000.0,
                top_speed: 15.0,
                burns: 14.0,
            },
            Self::Express => Build {
                name: "Express engine",
                price: 18_000 * POUND,
                upkeep: 270 * POUND,
                mass: 48_000.0,
                power: 800_000.0,
                grip: 98_000.0,
                top_speed: 32.0,
                burns: 20.0,
            },
        }
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        self.build().name
    }

    #[must_use]
    pub fn price(self) -> Money {
        self.build().price
    }

    /// What it costs a month, whether it runs or not.
    #[must_use]
    pub fn upkeep(self) -> Money {
        self.build().upkeep
    }

    /// What the coal costs, in money, for pulling with `force` newtons over so many metres. An engine
    /// that strains wastes steam: at the limit of its grip it burns [`WASTE`] times as much more.
    pub(crate) fn steam_price(self, force: f64, metres: f64) -> f64 {
        let Build { grip, burns, .. } = self.build();
        let strain = force / grip;
        force * metres * 1e-6 * burns * (1.0 + WASTE * strain * strain) * POUND as f64
    }

    /// What it pulls at `speed`, in newtons.
    pub(crate) fn pull(self, speed: f64) -> f64 {
        let Build { power, grip, .. } = self.build();
        grip.min(power / speed.max(1.0))
    }

    /// The fastest it runs, in metres a second.
    #[must_use]
    pub fn top_speed(self) -> f64 {
        self.build().top_speed
    }

    /// The share of its grip it needs to keep a train of `mass` moving up a `slope`. Near one it
    /// creeps.
    #[must_use]
    pub fn strain(self, mass: f64, slope: f64) -> f64 {
        resistance(mass, slope, 0.0) / self.build().grip
    }
}

/// The most wagons full of the heaviest cargo that `engine` gets up a `slope` without creeping.
#[must_use]
pub fn hauls(engine: Engine, slope: f64) -> usize {
    let heaviest = Cargo::ALL
        .into_iter()
        .max_by(|a, b| a.mass().total_cmp(&b.mass()));
    let gets_up = |count: &usize| {
        let wagons = vec![Wagon::Hopper; *count];
        engine.strain(mass_of(engine, &wagons, heaviest), slope) < SURE
    };
    (1..=MAX_WAGONS).rev().find(gets_up).unwrap_or(0)
}

/// What a train of `mass` resists on a `slope` at `speed`, in newtons.
pub(crate) fn resistance(mass: f64, slope: f64, speed: f64) -> f64 {
    mass * 9.81 * (ROLLING + slope) + 9.0 * speed * speed
}

/// The speed a curve allows, in metres a second.
#[must_use]
pub fn curve_speed(curvature: f64) -> f64 {
    if curvature < 1e-6 {
        f64::INFINITY
    } else {
        (SWAY / curvature).sqrt()
    }
}

/// Cargo in one wagon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Load {
    pub cargo: Cargo,
    pub units: u32,
    pub origin: StationId,
    /// The tick the train left the origin; until then, the tick it was loaded.
    pub since: u64,
}

/// A stop on a route.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stop {
    pub station: StationId,
    /// Wait here until every wagon that can be filled is full.
    pub full_load: bool,
}

/// What a train is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    /// Standing in a station since `since`.
    Standing { station: StationId, since: u64 },
    /// Out on the line, or about to be.
    Travelling,
}

/// Why a train that wants to go on does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Another train is on the track or in the block ahead.
    Held,
    /// Another train comes the other way on a single line.
    Oncoming,
    /// Going on now would leave other trains no way.
    Closing,
    /// It could never go on again without leaving others no way.
    Shut,
    /// No track leads to its next stop.
    NoWay,
    /// Track leads there, but signals close it for this way.
    Barred,
}

/// What a train waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hold {
    pub why: Why,
    /// The train that is in the way.
    pub by: Option<TrainId>,
    /// The signal it waits at.
    pub post: Option<Post>,
}

#[derive(Clone, Debug)]
pub struct Train {
    pub name: String,
    pub engine: Engine,
    pub wagons: Vec<Wagon>,
    /// What each wagon holds.
    pub loads: Vec<Option<Load>>,
    pub route: Vec<Stop>,
    /// The stop it goes to next.
    pub next: usize,
    /// Whether the player lets it run.
    pub running: bool,
    pub doing: Doing,
    pub hold: Option<Hold>,
    /// The tick it began to wait at, if it waits.
    pub held_since: u64,
    /// The legs it holds, from the one its tail is on to the furthest ahead.
    pub trail: Vec<Leg>,
    /// How far its front is from the start of the trail.
    pub front: f64,
    pub speed: f64,
    /// What it has earned and what it has cost to run, this year and in all.
    pub year: Account,
    pub total: Account,
    /// The engine and the wagons it gets, paid for, when it next stands in a station.
    pub ordered: Option<(Engine, Vec<Wagon>)>,
    /// What its last load brought, and why no more or less.
    pub trip: Option<Trip>,
    /// The steam it burnt since then, in money.
    pub(crate) burnt: f64,
    /// The station it was sent back to, before it goes on with its route.
    pub refuge: Option<StationId>,
    /// Whether it waits for trains that wait for it.
    pub locked: bool,
    /// For how many seconds that has been so.
    pub(crate) locking: u32,
    /// This month's and earlier months' traffic, the last one first.
    pub month: Month,
    pub months: Vec<Month>,
    /// The network's epoch when it last asked to go on.
    pub(crate) asked: Option<u64>,
}

/// A load that was paid for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trip {
    pub cargo: Cargo,
    pub units: u32,
    pub paid: Money,
    /// As the crow flies, in metres, and how long the train was under way, in seconds.
    pub distance: f64,
    pub seconds: f64,
    /// What its steam cost since it was last paid, the way back included.
    pub steam: Money,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Account {
    pub earned: Money,
    pub spent: Money,
}

impl Account {
    #[must_use]
    pub fn profit(&self) -> Money {
        self.earned - self.spent
    }
}

/// The length of a train of `wagons` wagons.
#[must_use]
pub fn length_of(wagons: usize) -> f64 {
    ENGINE_LENGTH + WAGON_LENGTH * wagons as f64
}

/// What a train of `wagons` costs.
#[must_use]
pub fn price_of(engine: Engine, wagons: &[Wagon]) -> Money {
    engine.price() + wagons.iter().map(|wagon| wagon.price()).sum::<Money>()
}

/// The mass of a train of `wagons` with every one of them full of `cargo`, or empty.
#[must_use]
pub fn mass_of(engine: Engine, wagons: &[Wagon], cargo: Option<Cargo>) -> f64 {
    let load = cargo.map_or(0.0, |cargo| {
        f64::from(Wagon::CAPACITY) * cargo.mass() * 1000.0
    });
    let empty: f64 = wagons.iter().map(|wagon| wagon.mass()).sum();
    engine.build().mass + empty + load * wagons.len() as f64
}

impl Train {
    #[must_use]
    pub fn length(&self) -> f64 {
        length_of(self.wagons.len())
    }

    #[must_use]
    pub fn mass(&self) -> f64 {
        let cargo: f64 = self
            .loads
            .iter()
            .flatten()
            .map(|load| f64::from(load.units) * load.cargo.mass() * 1000.0)
            .sum();
        mass_of(self.engine, &self.wagons, None) + cargo
    }

    /// Its engine and wagons, those that are ordered if any are.
    #[must_use]
    pub fn make(&self) -> (Engine, &[Wagon]) {
        match &self.ordered {
            Some((engine, wagons)) => (*engine, wagons),
            None => (self.engine, &self.wagons),
        }
    }

    /// Takes the engine and the wagons that were ordered.
    pub(crate) fn take_order(&mut self) {
        if let Some((engine, wagons)) = self.ordered.take() {
            self.refit(engine, &wagons);
        }
    }

    /// Becomes a train of `engine` and `wagons` where it stands. A wagon that stays keeps its load.
    fn refit(&mut self, engine: Engine, wagons: &[Wagon]) {
        let kept = |index: usize| {
            let is_same = self.wagons.get(index) == wagons.get(index);
            self.loads.get(index).copied().flatten().filter(|_| is_same)
        };
        self.loads = (0..wagons.len()).map(kept).collect();
        self.engine = engine;
        self.wagons = wagons.to_vec();
        // A longer one stands further on; every platform is long enough for the longest.
        self.front = self.front.max(self.length());
    }

    /// The length of the track it holds, from the start of its trail.
    #[must_use]
    pub fn trail_length(&self, network: &Network) -> f64 {
        self.trail
            .iter()
            .map(|leg| network.segments[&leg.segment].length())
            .sum()
    }

    /// The leg `along` metres into the trail, and how far along its segment that is.
    #[must_use]
    pub fn locate(&self, network: &Network, along: f64) -> (Leg, f64) {
        let mut rest = along.max(0.0);
        for (index, leg) in self.trail.iter().enumerate() {
            let length = network.segments[&leg.segment].length();
            if rest <= length || index + 1 == self.trail.len() {
                let rest = rest.min(length);
                return (*leg, if leg.forward { rest } else { length - rest });
            }
            rest -= length;
        }
        unreachable!("a train stands on track")
    }

    fn height(&self, network: &Network, along: f64) -> f64 {
        let (leg, at) = self.locate(network, along);
        network.segments[&leg.segment].profile.height(at)
    }

    /// The speed the curve `along` metres into the trail allows.
    fn curve_speed(&self, network: &Network, along: f64) -> f64 {
        let (leg, at) = self.locate(network, along);
        let curvature = network.segments[&leg.segment].path.curvature(at).abs();
        curve_speed(curvature).min(self.engine.top_speed())
    }

    /// Where its front comes to stand if it gets no more track. `target` is the platform it
    /// goes to; anywhere else it keeps clear of the junction ahead.
    pub(crate) fn halt(&self, network: &Network, target: Option<StationId>) -> f64 {
        let last = self.trail.last().expect("a train stands on track");
        let station = network.segments[&last.segment].station;
        let short = if station.is_some() && station == target {
            PLATFORM_END
        } else if network.signal_after(*last).is_some() {
            SIGNAL_STOP
        } else {
            FOULING
        };
        self.trail_length(network) - short
    }

    /// Whether it should ask for more track now to keep its speed.
    pub(crate) fn nears(&self, halt: f64) -> bool {
        halt - self.front < self.speed * self.speed / (2.0 * BRAKING) + 160.0
    }

    /// Runs for one tick towards `halt`, and lets go of the track its tail has left. Returns
    /// what the steam cost.
    pub(crate) fn run(&mut self, network: &mut Network, id: TrainId, halt: f64) -> f64 {
        let left = (halt - self.front).max(0.0);
        let mut allowed = (2.0 * BRAKING * left)
            .sqrt()
            .max(if left > 0.0 { 0.4 } else { 0.0 });
        let length = self.length();
        let view = self.speed * self.speed / (2.0 * BRAKING) + 20.0;
        let mut at = self.front - length;
        while at < self.front + view.min(left) {
            let ahead = (at - self.front).max(0.0);
            let curve = self.curve_speed(network, at);
            allowed = allowed.min((curve * curve + 2.0 * BRAKING * ahead).sqrt());
            at += 18.0;
        }
        let mass = self.mass();
        let rise = self.height(network, self.front) - self.height(network, self.front - length);
        let resistance = resistance(mass, rise / length, self.speed);
        let pull = self.engine.pull(self.speed);
        let mut steam = 0.0;
        let before = self.speed;
        if before > allowed {
            self.speed = (before - 1.3 * BRAKING * DT).max(allowed);
        } else {
            let free = before + (pull - resistance) / mass * DT;
            let creep = before.min(CREEP) + 0.02;
            self.speed = free.max(creep).min(allowed);
            let force = ((self.speed - before) / DT * mass + resistance).clamp(0.0, pull);
            steam = self.engine.steam_price(force, self.speed * DT);
        }
        self.front += (self.speed * DT).min(left);
        self.release(network, id);
        steam
    }

    fn release(&mut self, network: &mut Network, id: TrainId) {
        while self.trail.len() > 1 {
            let first = self.trail[0].segment;
            let length = network.segments[&first].length();
            if self.front - self.length() <= length {
                break;
            }
            self.trail.remove(0);
            self.front -= length;
            let segment = network.segments.get_mut(&first).expect("known segment");
            debug_assert_eq!(segment.holder, Some(id));
            segment.holder = None;
            network.epoch += 1;
        }
    }

    /// Takes the legs the dispatcher gave; the first is where it stands.
    pub(crate) fn extend(&mut self, network: &mut Network, id: TrainId, legs: &[Leg]) {
        if self.trail.last() != Some(&legs[0]) {
            // It leaves the way it came: the engine runs round to the other end.
            debug_assert_eq!(self.trail.len(), 1);
            let length = network.segments[&legs[0].segment].length();
            self.front = length - (self.front - self.length());
            self.trail[0] = legs[0];
        }
        for leg in &legs[1..] {
            let segment = network
                .segments
                .get_mut(&leg.segment)
                .expect("known segment");
            segment.holder = Some(id);
            self.trail.push(*leg);
        }
        network.epoch += 1;
    }

    /// Whether it stands and waits for track.
    #[must_use]
    pub fn waits(&self) -> bool {
        self.hold.is_some() && self.running && self.speed < 0.5
    }

    /// Turns round where it stands and goes back to `refuge`. The track it held ahead is free.
    pub(crate) fn turn_back(&mut self, network: &mut Network, id: TrainId, refuge: StationId) {
        let tail = self.front - self.length();
        self.front = self.trail_length(network) - tail;
        self.trail = self.trail.iter().rev().map(|leg| leg.reversed()).collect();
        self.speed = 0.0;
        self.refuge = Some(refuge);
        self.running = true;
        self.hold = None;
        self.locked = false;
        self.locking = 0;
        self.asked = None;
        self.release(network, id);
        network.epoch += 1;
    }

    /// Follows a segment that was cut in two: what was before the cut keeps its ID.
    pub(crate) fn follow_split(&mut self, cut: SegmentId, rest: SegmentId) {
        self.trail = self
            .trail
            .iter()
            .flat_map(|leg| {
                let other = Leg {
                    segment: rest,
                    ..*leg
                };
                match (leg.segment == cut, leg.forward) {
                    (false, _) => vec![*leg],
                    (true, true) => vec![*leg, other],
                    (true, false) => vec![other, *leg],
                }
            })
            .collect();
    }

    /// Units on board and the most it holds.
    #[must_use]
    pub fn fill(&self) -> (u32, u32) {
        let units = self.loads.iter().flatten().map(|load| load.units).sum();
        (units, Wagon::CAPACITY * self.wagons.len() as u32)
    }

    pub(crate) fn digest(&self, hasher: &mut Hasher) {
        hasher.real(self.front);
        hasher.real(self.speed);
        hasher.word(self.next as u64 | u64::from(self.running) << 32);
        hasher.word(match self.doing {
            Doing::Standing { station, since } => since << 20 | u64::from(station.0),
            Doing::Travelling => u64::MAX,
        });
        hasher.word(self.refuge.map_or(0, |station| u64::from(station.0)));
        hasher.word(u64::from(self.month.carried) << 32 | u64::from(self.month.waited));
        hasher.word(self.engine as u64);
        for leg in &self.trail {
            hasher.word(u64::from(leg.segment.0) << 1 | u64::from(leg.forward));
        }
        if let Some((engine, wagons)) = &self.ordered {
            hasher.word(1 << 32 | (*engine as u64) << 16 | wagons.len() as u64);
        }
        for load in self.loads.iter().flatten() {
            hasher.word(u64::from(load.units) << 32 | load.cargo as u64);
            hasher.word(load.since);
        }
        hasher.word(self.total.earned as u64);
        hasher.word(self.total.spent as u64);
    }
}
