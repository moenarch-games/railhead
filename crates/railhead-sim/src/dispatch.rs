//! Who may go where: finding a way over the graph and holding the track ahead.
//!
//! A segment is held by one train at a time, which is why two trains never meet on one. A train
//! asks for all the track up to the next place where it can stand without closing the line: its
//! station, or a passing place. It gets all of it or none, and before it gets it, the dispatcher
//! looks whether the trains could still all move on from there, so it does not fill the last free
//! place of a passing loop with a train that the oncoming ones are waiting for.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use crate::track::{Leg, Network, SegmentId, TrainId};

/// How far before a junction a train in a passing place stands, so that it does not foul the
/// other track.
pub const FOULING: f64 = 48.0;
/// What passing a segment held by another train is worth in detours, in metres.
const HELD: u64 = 2_500;
/// How many moves the dispatcher thinks ahead at most.
const FORESIGHT: usize = 300;

/// The cheapest way from one of `starts` to `target`, the start included. Track that `held` names
/// is avoided where a detour is not much longer; climbs count as longer.
fn way(
    network: &Network,
    starts: &[Leg],
    target: SegmentId,
    held: impl Fn(SegmentId) -> bool,
) -> Option<Vec<Leg>> {
    let mut best: BTreeMap<Leg, (u64, Option<Leg>)> = BTreeMap::new();
    let mut queue = BinaryHeap::new();
    for start in starts {
        best.insert(*start, (0, None));
        queue.push(Reverse((0, *start)));
    }
    while let Some(Reverse((cost, leg))) = queue.pop() {
        if best[&leg].0 < cost {
            continue;
        }
        let (_, before) = best[&leg];
        if leg.segment == target && before.is_some() {
            let mut legs = vec![leg];
            let mut at = before;
            while let Some(leg) = at {
                legs.push(leg);
                at = best[&leg].1;
            }
            legs.reverse();
            return Some(legs);
        }
        for next in network.onward(leg) {
            let segment = &network.segments[&next.segment];
            let rise = segment.profile.height(segment.length()) - segment.profile.height(0.0);
            let climb = if next.forward { rise } else { -rise }.max(0.0);
            let mut total = cost + (segment.length() + 20.0 * climb) as u64 + 1;
            if held(next.segment) {
                total += HELD;
            }
            if best.get(&next).is_none_or(|(known, _)| total < *known) {
                best.insert(next, (total, Some(leg)));
                queue.push(Reverse((total, next)));
            }
        }
    }
    None
}

/// Whether some way leads from one of `starts` to `target`.
#[must_use]
pub fn is_reachable(network: &Network, starts: &[Leg], target: SegmentId) -> bool {
    way(network, starts, target, |_| false).is_some()
}

/// Whether a train of `length` can stand on `leg` and others can still get past it.
#[must_use]
pub fn is_passing_place(network: &Network, leg: Leg, length: f64) -> bool {
    let segment = &network.segments[&leg.segment];
    if segment.length() < length + 2.0 * FOULING {
        return false;
    }
    let before = leg.reversed();
    let entry = &network.nodes[&segment.nodes[usize::from(!leg.forward)]];
    let Some(side) = entry
        .branches
        .iter()
        .find(|b| b.leg == leg)
        .map(|b| b.ahead)
    else {
        return false;
    };
    let ends: Vec<Leg> = network.onward(leg).collect();
    let furthest = 3.0 * segment.length() + 400.0;
    let mut queue: Vec<(Leg, f64)> = entry
        .branches
        .iter()
        .filter(|branch| branch.ahead == side && branch.leg != leg)
        .map(|branch| (branch.leg, 0.0))
        .collect();
    let mut seen = BTreeSet::from([leg, before]);
    while let Some((at, gone)) = queue.pop() {
        if !seen.insert(at) || gone > furthest {
            continue;
        }
        let onward: Vec<Leg> = network.onward(at).collect();
        let exit = |leg: Leg| network.segments[&leg.segment].nodes[usize::from(leg.forward)];
        if exit(at) == exit(leg) && onward == ends {
            return true;
        }
        let gone = gone + network.segments[&at.segment].length();
        queue.extend(onward.into_iter().map(|next| (next, gone)));
    }
    false
}

/// A train as the dispatcher sees it: where it stands or will come to stand, and where it goes.
#[derive(Clone, Debug)]
pub struct Seat {
    pub train: TrainId,
    pub at: Leg,
    pub length: f64,
    /// The platforms of its stops, in order.
    pub stops: Vec<SegmentId>,
    /// The stop it goes to next.
    pub next: usize,
    /// Whether it is under way at all; one that is not only stands in the way.
    pub running: bool,
    /// Whether it stands whole on one segment, so that its engine can run round at a platform.
    pub settled: bool,
}

impl Seat {
    /// The index of the stop it goes to, past the one the train stands at.
    fn heading_for(&self) -> usize {
        let next = self.next % self.stops.len().max(1);
        if self.stops.get(next) == Some(&self.at.segment) {
            (next + 1) % self.stops.len()
        } else {
            next
        }
    }

    fn target(&self) -> Option<SegmentId> {
        self.stops.get(self.heading_for()).copied()
    }

    /// The train has come to stand at `leg`.
    fn arrive(&mut self, leg: Leg) {
        self.next = self.heading_for();
        self.at = leg;
        self.settled = true;
        self.next = self.heading_for();
    }

    /// The ways out: a train standing at a platform may leave it at either end.
    fn starts(&self, network: &Network) -> Vec<Leg> {
        if self.settled && network.segments[&self.at.segment].station.is_some() {
            vec![self.at, self.at.reversed()]
        } else {
            vec![self.at]
        }
    }
}

/// What the dispatcher says to a train that wants to go on.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    /// The legs it now may take. The first is where it stands, turned the way it leaves.
    Go(Vec<Leg>),
    /// Track ahead is held, or going would close the line.
    Wait,
    /// No track leads there.
    NoWay,
}

/// The legs to the next place the train can stand.
fn move_of(network: &Network, seat: &Seat, held: impl Fn(SegmentId) -> bool) -> Answer {
    let Some(target) = seat.target().filter(|target| *target != seat.at.segment) else {
        return Answer::NoWay;
    };
    let Some(mut legs) = way(network, &seat.starts(network), target, &held) else {
        return Answer::NoWay;
    };
    let stop = legs
        .iter()
        .skip(1)
        .position(|leg| leg.segment == target || is_passing_place(network, *leg, seat.length))
        .expect("the way ends at the target");
    legs.truncate(stop + 2);
    if legs[1..].iter().any(|leg| held(leg.segment)) {
        return Answer::Wait;
    }
    Answer::Go(legs)
}

/// Whether the train at `index` of `seats` may go on, and how far.
#[must_use]
pub fn ask(network: &Network, seats: &[Seat], index: usize) -> Answer {
    // Its own track counts too: a train must not run into its own tail on a loop.
    let answer = move_of(network, &seats[index], |segment| {
        network.segments[&segment].holder.is_some()
    });
    let Answer::Go(legs) = &answer else {
        return answer;
    };
    let mut after = seats.to_vec();
    after[index].arrive(*legs.last().expect("a way has legs"));
    let all = |seats: &[Seat]| movers(network, seats, 0);
    let (wanted, could) = all(&after);
    if could == wanted {
        return answer;
    }
    // Trains that are stuck already, perhaps on a line of their own, hold nobody else back.
    let (_, before) = all(seats);
    if could & before == before || movers(network, &after, before).1 & before == before {
        answer
    } else {
        Answer::Wait
    }
}

/// Which running trains have a way at all, and the most of them that some order of moves lets go
/// on at least once, a bit for each. The search ends early once all in `enough`, if any, do.
fn movers(network: &Network, seats: &[Seat], enough: u64) -> (u64, u64) {
    let key = |seats: &[Seat], moved: u64| {
        (
            seats
                .iter()
                .map(|seat| (seat.at, seat.next))
                .collect::<Vec<_>>(),
            moved,
        )
    };
    let wanted = seats
        .iter()
        .enumerate()
        .filter(|(_, seat)| seat.running && move_of(network, seat, |_| false) != Answer::NoWay)
        .fold(0u64, |all, (i, _)| all | 1 << (i % 64));
    let mut seen = BTreeSet::from([key(seats, 0)]);
    let mut open = vec![(seats.to_vec(), 0u64)];
    let mut most = 0u64;
    while let Some((seats, moved)) = open.pop() {
        if moved == wanted || seen.len() > FORESIGHT {
            return (wanted, wanted);
        }
        if enough != 0 && moved & enough == enough {
            return (wanted, moved);
        }
        if moved.count_ones() > most.count_ones() {
            most = moved;
        }
        // Trains that have not moved yet come last, so they are tried first.
        let mut order: Vec<usize> = (0..seats.len())
            .filter(|i| wanted >> (i % 64) & 1 == 1)
            .collect();
        order.sort_by_key(|i| (moved >> (i % 64) & 1 == 0, Reverse(*i)));
        for index in order {
            let me = seats[index].train;
            let taken = |segment| {
                seats
                    .iter()
                    .any(|seat| seat.train != me && seat.at.segment == segment)
            };
            if let Answer::Go(legs) = move_of(network, &seats[index], taken) {
                let mut next = seats.clone();
                next[index].arrive(*legs.last().expect("a way has legs"));
                let moved = moved | 1 << (index % 64);
                if seen.insert(key(&next, moved)) {
                    open.push((next, moved));
                }
            }
        }
    }
    (wanted, most)
}
