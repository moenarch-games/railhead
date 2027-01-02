//! How the traffic goes: who waits for whom, where, for how long, and what is carried meanwhile.

use std::collections::BTreeSet;

use crate::dispatch::{Answer, Holders};
use crate::signal::Post;
use crate::survey::Money;
use crate::track::{SegmentId, TrainId};
use crate::train::{Hold, TICKS_PER_SECOND, Train, Why};
use crate::tunnel::Tunnel;
use crate::world::{Event, World};

/// How many months are remembered.
pub const REMEMBERED: usize = 12;
/// Trains that wait for each other for this many seconds are locked; it is looked into this often.
const LOCKED_AFTER: u32 = 15;
const LOOKED: u32 = 5;

/// What a month brought, for a train or for all of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Month {
    /// Units delivered and paid for.
    pub carried: u32,
    /// Seconds spent waiting for track, and seconds spent running or waiting.
    pub waited: u32,
    pub out: u32,
    /// What the trains earned, and what their steam and upkeep cost.
    pub earned: Money,
    pub spent: Money,
}

impl Month {
    /// The share of its time on the line that was spent waiting.
    #[must_use]
    pub fn waiting(&self) -> f64 {
        f64::from(self.waited) / f64::from(self.out.max(1))
    }

    #[must_use]
    pub fn with(self, other: Self) -> Self {
        Self {
            carried: self.carried + other.carried,
            waited: self.waited + other.waited,
            out: self.out + other.out,
            earned: self.earned + other.earned,
            spent: self.spent + other.spent,
        }
    }
}

/// What a signal shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aspect {
    /// The block behind it is free, or given to the train that comes to it.
    Clear,
    /// This train is in the block.
    Danger(TrainId),
}

impl World {
    /// What the signal at `post` shows.
    #[must_use]
    pub fn aspect(&self, post: Post) -> Aspect {
        let network = &self.network;
        let node = &network.nodes[&post.node];
        let Some(first) = node.branches.iter().find(|b| b.ahead == post.ahead) else {
            return Aspect::Clear;
        };
        let block = network.blocks.around(first.leg.segment);
        let holder = |id: &SegmentId| network.segments[id].holder;
        let Some(id) = block.segments.iter().find_map(holder) else {
            return Aspect::Clear;
        };
        let train = &self.trains[&id];
        let mut start = 0.0;
        for leg in &train.trail {
            if *leg == first.leg && start > 0.0 && train.front <= start {
                return Aspect::Clear;
            }
            start += network.segments[&leg.segment].length();
        }
        Aspect::Danger(id)
    }
}

/// One tunnel of the network: a segment, and which of its tunnels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Bore {
    pub segment: SegmentId,
    pub index: usize,
}

impl World {
    /// Every tunnel there is.
    pub fn bores(&self) -> impl Iterator<Item = (Bore, &Tunnel)> + '_ {
        self.network.segments.iter().flat_map(|(id, segment)| {
            let name = |index| Bore {
                segment: *id,
                index,
            };
            let tunnels = segment.tunnels.iter().enumerate();
            tunnels.map(move |(index, tunnel)| (name(index), tunnel))
        })
    }

    #[must_use]
    pub fn tunnel(&self, bore: Bore) -> Option<&Tunnel> {
        let segment = self.network.segments.get(&bore.segment)?;
        segment.tunnels.get(bore.index)
    }

    /// The tunnels any part of a train is in, and for each from where to where along the train,
    /// in metres behind its front.
    #[must_use]
    pub fn underground(&self, id: TrainId) -> Vec<(Bore, f64, f64)> {
        let Some(train) = self.trains.get(&id) else {
            return Vec::new();
        };
        let (front, rear) = (train.front, train.front - train.length());
        let mut found = Vec::new();
        let mut start = 0.0;
        for leg in &train.trail {
            let segment = &self.network.segments[&leg.segment];
            let length = segment.length();
            for (index, tunnel) in segment.tunnels.iter().enumerate() {
                let (from, to) = if leg.forward {
                    (tunnel.from, tunnel.to)
                } else {
                    (length - tunnel.to, length - tunnel.from)
                };
                let (from, to) = ((start + from).max(rear), (start + to).min(front));
                if to > from {
                    let segment = leg.segment;
                    found.push((Bore { segment, index }, front - to, front - from));
                }
            }
            start += length;
        }
        found
    }

    /// The trains of which some part is in the tunnel.
    #[must_use]
    pub fn trains_in(&self, bore: Bore) -> Vec<TrainId> {
        let is_in = |id: &TrainId| self.underground(*id).iter().any(|(at, ..)| *at == bore);
        self.trains.keys().copied().filter(is_in).collect()
    }
}

/// The months so far as one, the open one not counted, and how many they are.
#[must_use]
pub fn sum(months: &[Month], last: usize) -> (Month, usize) {
    let months = &months[..last.min(months.len())];
    let all = months.iter().fold(Month::default(), |a, b| a.with(*b));
    (all, months.len())
}

/// Counts a second of waiting and running, and now and then finds the trains that lock each other.
pub(crate) fn watch(world: &mut World) -> Vec<Event> {
    for train in world.trains.values_mut() {
        let waits = train.waits();
        if waits || train.standing_at().is_none() {
            train.month.out += 1;
            world.month.out += 1;
        }
        let Some(hold) = train.hold.filter(|_| waits) else {
            continue;
        };
        train.month.waited += 1;
        world.month.waited += 1;
        let last = train.trail.last().expect("a train stands on track");
        let ends = world.network.segments[&last.segment].nodes;
        let place = hold
            .post
            .map_or(ends[usize::from(last.forward)], |p| p.node);
        *world.waits[0].entry(place).or_default() += 1;
    }
    let second = world.tick / u64::from(TICKS_PER_SECOND);
    if !second.is_multiple_of(u64::from(LOOKED)) {
        return Vec::new();
    }
    let locked = locked(world);
    let mut news = Vec::new();
    for (id, train) in &mut world.trains {
        let is_in = locked.contains(id);
        train.locking = if is_in { train.locking + LOOKED } else { 0 };
        let locked = train.locking >= LOCKED_AFTER;
        if locked && !train.locked {
            news.push(*id);
        }
        train.locked = locked;
    }
    if news.is_empty() {
        return Vec::new();
    }
    vec![Event::Locked { trains: news }]
}

/// The trains on the line that could not go on even if all trains but those that wait were gone, and
/// those that wait for good so that others can.
fn locked(world: &mut World) -> BTreeSet<TrainId> {
    let waiting = || world.trains.iter().filter(|(_, train)| train.waits());
    // Those that the dispatcher keeps back for good, for the sake of others.
    let is_shut = |train: &Train| train.hold.is_some_and(|hold| hold.why == Why::Shut);
    let shut: Vec<TrainId> = waiting()
        .filter(|(_, train)| is_shut(train))
        .map(|(id, _)| *id)
        .collect();
    let mut stuck: Vec<TrainId> = waiting().map(|(id, _)| *id).collect();
    loop {
        let seats: Vec<_> = stuck
            .iter()
            .map(|id| world.seat(&world.trains[id], *id))
            .collect();
        let holders: Holders = stuck
            .iter()
            .flat_map(|id| {
                let trail = world.trains[id].trail.iter();
                trail.map(|leg| (leg.segment, (*id, *leg)))
            })
            .collect();
        // Whoever can go on will, and then lets others by.
        let goes = (0..seats.len()).find(|index| {
            let answer = world.ask(&seats, *index, &holders);
            matches!(answer, Answer::Go(_))
        });
        match goes {
            Some(index) => stuck.remove(index),
            None => break,
        };
    }
    // A train in a station without a way has its route to blame.
    let has_route = |id: &TrainId| {
        let train = &world.trains[id];
        let no_way = |hold: Hold| matches!(hold.why, Why::NoWay | Why::Barred);
        train.standing_at().is_none() || !train.hold.is_some_and(no_way)
    };
    stuck.into_iter().filter(has_route).chain(shut).collect()
}

pub(crate) fn close_month(world: &mut World) {
    let remember = |month: &mut Month, months: &mut Vec<Month>| {
        months.insert(0, std::mem::take(month));
        months.truncate(REMEMBERED);
    };
    remember(&mut world.month, &mut world.months);
    for train in world.trains.values_mut() {
        remember(&mut train.month, &mut train.months);
    }
    world.waits.swap(0, 1);
    world.waits[0].clear();
}
