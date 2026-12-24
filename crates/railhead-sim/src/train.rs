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
pub const ENGINE_PRICE: Money = 9_000 * POUND;

const ENGINE_MASS: f64 = 42_000.0;
const WAGON_MASS: f64 = 7_000.0;
/// Watts at the wheels, and the most the wheels can pull before they slip, in newtons.
const POWER: f64 = 430_000.0;
const GRIP: f64 = 88_000.0;
/// What a train resists on the level, as a slope.
const ROLLING: f64 = 0.004;
const TOP_SPEED: f64 = 22.0;
/// A train that is too heavy for its climb still creeps.
const CREEP: f64 = 1.2;
const BRAKING: f64 = 0.55;
/// Sideways acceleration a curve may cause.
const SWAY: f64 = 1.1;
/// Where a train stops short of the end of a platform.
const PLATFORM_END: f64 = 7.0;
/// What a megajoule of steam costs, in money.
const STEAM: f64 = 5.0 * POUND as f64;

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
    /// Going on would leave other trains no way.
    Closing,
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
pub fn price_of(wagons: &[Wagon]) -> Money {
    ENGINE_PRICE + wagons.iter().map(|wagon| wagon.price()).sum::<Money>()
}

/// The mass of a train of `wagons` with every one of them full of `cargo`.
#[must_use]
pub fn mass_of(wagons: &[Wagon], cargo: Cargo) -> f64 {
    ENGINE_MASS + WAGON_MASS * wagons.len() as f64 + loaded(wagons, cargo)
}

/// The mass of what `wagons` hold when they are full of `cargo`.
#[must_use]
pub fn loaded(wagons: &[Wagon], cargo: Cargo) -> f64 {
    f64::from(Wagon::CAPACITY) * wagons.len() as f64 * cargo.mass() * 1000.0
}

/// The share of its grip an engine needs to keep a train of `mass` moving up a `slope`. Near one
/// it creeps.
#[must_use]
pub fn strain(mass: f64, slope: f64) -> f64 {
    mass * 9.81 * (ROLLING + slope) / GRIP
}

/// The speed an engine keeps with a train of `mass` on a `slope`, curves apart.
#[must_use]
pub fn pace(mass: f64, slope: f64) -> f64 {
    if strain(mass, slope) >= 1.0 {
        return CREEP;
    }
    let resistance = mass * 9.81 * (ROLLING + slope);
    (POWER / resistance.max(1.0)).min(TOP_SPEED)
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
        ENGINE_MASS + WAGON_MASS * self.wagons.len() as f64 + cargo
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
        if curvature < 1e-6 {
            TOP_SPEED
        } else {
            (SWAY / curvature).sqrt().min(TOP_SPEED)
        }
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
        let weight = mass * 9.81;
        let resistance = weight * (ROLLING + rise / length) + 9.0 * self.speed * self.speed;
        let pull = GRIP.min(POWER / self.speed.max(1.0));
        let mut steam = 0.0;
        let before = self.speed;
        if before > allowed {
            self.speed = (before - 1.3 * BRAKING * DT).max(allowed);
        } else {
            let free = before + (pull - resistance) / mass * DT;
            let creep = before.min(CREEP) + 0.02;
            self.speed = free.max(creep).min(allowed);
            let force = ((self.speed - before) / DT * mass + resistance).clamp(0.0, pull);
            steam = force * self.speed * DT * 1e-6 * STEAM;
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
        for leg in &self.trail {
            hasher.word(u64::from(leg.segment.0) << 1 | u64::from(leg.forward));
        }
        for load in self.loads.iter().flatten() {
            hasher.word(u64::from(load.units) << 32 | load.cargo as u64);
            hasher.word(load.since);
        }
        hasher.word(self.total.earned as u64);
        hasher.word(self.total.spent as u64);
    }
}
