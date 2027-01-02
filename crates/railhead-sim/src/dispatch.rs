//! Who may go where: finding a way over the graph and holding the track ahead.
//!
//! A segment is held by one train at a time, which is why two trains never meet on one. A train
//! asks for all the track up to the next place where it can stand: the station it goes to, a
//! signal, or on track without signals a passing place. It gets all of it or none.
//!
//! Two things decide. The first is what the track and the signals allow. Where signals stand, a block
//! is entered only while no other train is in it, a junction signal also asks for the way out of the
//! block behind it, and nobody is sent against an oncoming train on a single line. Where none
//! stands, only the track itself has to be free. A platform belongs to neither: that is where the
//! two meet.
//!
//! The second is the same everywhere: a train goes only where all of them can still go on for ever
//! afterwards ([`outlook`]). If they could not, it takes another way that is free, and if there is
//! none it waits. So a clear signal may be passed later than it could be, and never sooner. Games
//! begun before that looked only whether each train can go on once more, and not at all where
//! signals stand ([`Foresight`]).

mod outlook;

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use crate::signal::SignalKind;
use crate::track::{Leg, Network, SegmentId, StationId, TrainId};
use crate::train::{Hold, Why};

pub(crate) use outlook::Outlook;

/// How far before a junction a train in a passing place stands, so that it does not foul the
/// other track.
pub const FOULING: f64 = 48.0;
/// What passing a segment held by another train is worth in detours, in metres.
const HELD: u64 = 2_500;
/// How far before a signal a train stands.
pub const SIGNAL_STOP: f64 = 8.0;
/// What running against the way of one of two tracks is worth: so many metres, and its length so
/// many times.
const WRONG_WAY: u64 = 200;
const WRONG_LENGTH: f64 = 8.0;
/// How far the dispatcher looks ahead: at how many positions at most, and whether it hopes for the
/// best about the trains that have not gone on in any of them.
#[derive(Clone, Copy)]
struct Sight {
    most: usize,
    hopes: bool,
}

/// Before it lets a train go on. Were it not to hope, all might wait for nothing.
const GOING: Sight = Sight {
    most: 300,
    hopes: true,
};
/// Before a train more is sold, which is seldom, and never pressing.
const SELLING: Sight = Sight {
    most: 3_000,
    hopes: false,
};

/// The cheapest way from one of `starts` to a segment that is the `target`, the start included.
/// Track that `held` names is avoided where a detour is not much longer, and so is the wrong track
/// of two; climbs count as longer. Signals for the other way close track, if `signals`.
fn way(
    network: &Network,
    starts: &[Leg],
    target: impl Fn(SegmentId) -> bool,
    held: impl Fn(SegmentId) -> bool,
    signals: bool,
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
        if target(leg.segment) && before.is_some() {
            let mut legs = vec![leg];
            let mut at = before;
            while let Some(leg) = at {
                legs.push(leg);
                at = best[&leg].1;
            }
            legs.reverse();
            return Some(legs);
        }
        if signals && network.is_barred(leg) {
            continue;
        }
        for next in network.onward(leg) {
            let mut total = cost + step_cost(network, next);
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

/// What a leg of a way costs: its length, more for a climb and for the wrong track of two.
fn step_cost(network: &Network, leg: Leg) -> u64 {
    let segment = &network.segments[&leg.segment];
    let rise = segment.profile.height(segment.length()) - segment.profile.height(0.0);
    let climb = if leg.forward { rise } else { -rise }.max(0.0);
    let cost = (segment.length() + 20.0 * climb) as u64 + 1;
    if segment.running.is_some_and(|way| way != leg.forward) {
        cost + WRONG_WAY + (segment.length() * WRONG_LENGTH) as u64
    } else {
        cost
    }
}

/// Whether some way leads from one of `starts` to the station.
#[must_use]
pub fn is_reachable(network: &Network, starts: &[Leg], station: StationId) -> bool {
    route(network, starts, station).is_some()
}

/// The way a train takes from one of `starts` to the station while no other is on the line.
#[must_use]
pub fn route(network: &Network, starts: &[Leg], station: StationId) -> Option<Vec<Leg>> {
    let target = |id| is_platform_of(network, id, station);
    way(network, starts, target, |_| false, true)
}

/// The station a train that goes on along `leg` comes to first.
#[must_use]
pub fn next_station(network: &Network, leg: Leg) -> Option<StationId> {
    let target = |id: SegmentId| network.segments[&id].station.is_some();
    let legs = way(network, &[leg], target, |_| false, true)?;
    network.segments[&legs.last()?.segment].station
}

/// Whether a train that goes on along `leg` comes to `station` without turning.
#[must_use]
pub fn is_ahead(network: &Network, leg: Leg, station: StationId) -> bool {
    let target = |id| is_platform_of(network, id, station);
    way(network, &[leg], target, |_| false, true).is_some()
}

fn is_platform_of(network: &Network, segment: SegmentId, station: StationId) -> bool {
    network.segments[&segment].station == Some(station)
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
    /// All the track it holds, that leg the last of it.
    pub trail: Vec<Leg>,
    pub length: f64,
    pub stops: Vec<StationId>,
    /// The stop it goes to next.
    pub next: usize,
    /// The station it was sent back to, before it goes on with its route.
    pub refuge: Option<StationId>,
    /// Whether it is under way at all; one that is not only stands in the way.
    pub running: bool,
    /// Whether it stands whole on one segment, so that its engine can run round at a platform.
    pub settled: bool,
}

impl Seat {
    fn here(&self, network: &Network) -> Option<StationId> {
        network.segments[&self.at.segment].station
    }

    /// The index of the stop it goes to, past the one the train stands at.
    fn heading_for(&self, network: &Network) -> usize {
        let next = self.next % self.stops.len().max(1);
        if self.stops.len() > 1 && self.stops.get(next).copied() == self.here(network) {
            (next + 1) % self.stops.len()
        } else {
            next
        }
    }

    fn target(&self, network: &Network) -> Option<StationId> {
        let next = || self.stops.get(self.heading_for(network)).copied();
        self.refuge.or_else(next)
    }

    /// The train has come to stand at `leg`.
    fn arrive(&mut self, network: &Network, leg: Leg) {
        if self.refuge.is_none() {
            self.next = self.heading_for(network);
        }
        self.at = leg;
        self.settled = true;
        if self.refuge == self.here(network) {
            self.refuge = None;
        }
        self.next = self.heading_for(network);
    }

    /// Whether it may come to stand at the end of `legs`, of which it was asked about all but the last
    /// before; `junction` is the junction it must be able to leave, once it has entered one, and the last
    /// leg in it.
    fn stops_after(
        &self,
        network: &Network,
        legs: &[Leg],
        junction: &mut Option<(usize, usize)>,
        target: StationId,
    ) -> bool {
        let blocks = &network.blocks;
        let index = legs.len() - 1;
        let leg = legs[index];
        let block = blocks.of(leg.segment);
        let station = network.segments[&leg.segment].station;
        if block != blocks.of(legs[index - 1].segment) && station.is_none() {
            // Out of a station and off track without signals a train goes as if by a junction
            // signal: it does not come to stand across what others need.
            let signal = network.signal_after(legs[index - 1]);
            let kind = signal.map_or(SignalKind::Junction, |(_, signal)| signal.kind);
            if blocks.list[block].signalled && kind == SignalKind::Junction {
                *junction = Some((block, index));
            }
        }
        if let Some((entered, last)) = junction
            && *entered == block
        {
            *last = index;
        }
        let clear = junction.is_none_or(|(_, last)| {
            let beyond = legs[last + 1..=index].iter();
            let room: f64 = beyond
                .map(|leg| network.segments[&leg.segment].length())
                .sum();
            room >= self.length + SIGNAL_STOP
        });
        let stands = network.signal_after(leg).is_some()
            || (station.is_none()
                && !blocks.list[block].signalled
                && is_passing_place(network, leg, self.length));
        station == Some(target) || (clear && stands)
    }

    /// The ways out: a train standing at a platform may leave it at either end.
    fn starts(&self, network: &Network) -> Vec<Leg> {
        if self.settled && self.here(network).is_some() {
            vec![self.at, self.at.reversed()]
        } else {
            vec![self.at]
        }
    }
}

/// Which train is on a segment, and which way it runs there.
pub type Holders = BTreeMap<SegmentId, (TrainId, Leg)>;

/// What the dispatcher says to a train that wants to go on.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    /// The legs it now may take. The first is where it stands, turned the way it leaves.
    Go(Vec<Leg>),
    /// Track ahead is held, or going would close the line, or no way leads there.
    Wait(Hold),
}

impl Answer {
    fn is_no_way(&self) -> bool {
        matches!(self, Self::Wait(hold) if matches!(hold.why, Why::NoWay | Why::Barred))
    }
}

/// The legs to the next place the train can stand.
fn move_of(network: &Network, seat: &Seat, holders: &Holders) -> Answer {
    let wait = |why, by, post| Answer::Wait(Hold { why, by, post });
    let Some(station) = seat
        .target(network)
        .filter(|station| seat.here(network) != Some(*station))
    else {
        return wait(Why::NoWay, None, None);
    };
    let target = |id| is_platform_of(network, id, station);
    let held = |id: SegmentId| holders.contains_key(&id);
    let starts = seat.starts(network);
    let Some(mut legs) = way(network, &starts, target, held, true) else {
        let open = way(network, &starts, target, held, false).is_some();
        return wait(if open { Why::Barred } else { Why::NoWay }, None, None);
    };
    let blocks = &network.blocks;
    let post = network.signal_after(legs[0]).map(|(post, _)| post);
    let mut junction = None;
    let stop = (1..legs.len())
        .find(|index| seat.stops_after(network, &legs[..=*index], &mut junction, station));
    let stop = stop.unwrap_or(legs.len() - 1);
    let other = |id: SegmentId| {
        let holder = holders.get(&id).map(|(train, _)| *train);
        holder.filter(|train| *train != seat.train)
    };
    let home = blocks.of(seat.at.segment);
    for leg in &legs[1..=stop] {
        if let Some((train, _)) = holders.get(&leg.segment) {
            return wait(Why::Held, Some(*train), post);
        }
        if let Some(train) = network.crossed(leg.segment).find_map(other) {
            return wait(Why::Held, Some(train), post);
        }
        let block = blocks.of(leg.segment);
        let list = &blocks.list[block];
        // A train that is in the block already, for a signal was placed around it, goes on.
        if list.signalled
            && block != home
            && let Some(train) = list.segments.iter().copied().find_map(other)
        {
            return wait(Why::Held, Some(train), post);
        }
    }
    // On a single line nobody comes to stand where an oncoming train has to pass.
    for index in stop + 1..legs.len() {
        let (before, leg) = (legs[index - 1], legs[index]);
        let one_way = network.is_barred(leg.reversed());
        let choice = network.onward(before).count() > 1;
        let is_platform = |leg: Leg| network.segments[&leg.segment].station.is_some();
        if is_platform(before) || is_platform(leg) || one_way || choice {
            break;
        }
        if let Some((train, way)) = holders.get(&leg.segment)
            && *way == leg.reversed()
            && *train != seat.train
        {
            return wait(Why::Oncoming, Some(*train), post);
        }
    }
    legs.truncate(stop + 1);
    Answer::Go(legs)
}

/// Whom the dispatcher thinks of before it lets a train go on by its own rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Foresight {
    /// Every train of the company, and so not far ahead where there are many. Games were played like
    /// this up to version 10 ([`crate::replay`]).
    All,
    /// The trains it can meet, and those these can meet. Games were played like this in version 11.
    Circle,
    /// Those, too, and whether they all can go on for ever, not only once ([`Outlook`]).
    Ever,
}

/// Whether the train at `index` of `seats` may go on, and how far; `holders` tells what every
/// train holds.
#[must_use]
pub fn ask(
    network: &Network,
    seats: &[Seat],
    index: usize,
    holders: &Holders,
    foresight: Foresight,
) -> Answer {
    // Its own track counts too: a train must not run into its own tail on a loop.
    let answer = move_of(network, &seats[index], holders);
    let Answer::Go(legs) = &answer else {
        return answer;
    };
    let by_rule = |leg: &Leg| {
        let segment = &network.segments[&leg.segment];
        segment.station.is_none() && !network.blocks.around(leg.segment).signalled
    };
    if !legs[1..].iter().any(by_rule) {
        return answer;
    }
    let circle = match foresight {
        Foresight::All => (0..seats.len()).collect(),
        Foresight::Circle | Foresight::Ever => circle(network, seats, index),
    };
    let index = circle.iter().position(|place| *place == index);
    let index = index.expect("it is among them");
    let seats: Vec<Seat> = circle.iter().map(|place| seats[*place].clone()).collect();
    let mut after = seats.clone();
    after[index].arrive(network, *legs.last().expect("a way has legs"));
    let all = |seats: &[Seat]| movers(network, seats, 0, GOING);
    let (wanted, could) = all(&after);
    if could == wanted {
        return answer;
    }
    // Trains that are stuck already, perhaps on a line of their own, hold nobody else back.
    let (_, before) = all(&seats);
    let could = if could & before == before {
        return answer;
    } else {
        movers(network, &after, before, GOING).1
    };
    let lost = before & !could;
    if lost == 0 {
        return answer;
    }
    let by = seats
        .iter()
        .enumerate()
        .find(|(place, _)| *place != index && lost >> (place % 64) & 1 == 1)
        .map(|(_, seat)| seat.train);
    let post = network.signal_after(legs[0]).map(|(post, _)| post);
    Answer::Wait(Hold {
        why: Why::Closing,
        by,
        post,
    })
}

/// Whether the last of `seats`, which is new there, closes the line: it or another that could go on
/// without it no longer can, in whatever order they go.
#[must_use]
pub fn closes(network: &Network, seats: &[Seat]) -> bool {
    let Some(new) = seats.len().checked_sub(1) else {
        return false;
    };
    // It is the last of its circle, too.
    let circle = circle(network, seats, new);
    let seats: Vec<Seat> = circle.iter().map(|place| seats[*place].clone()).collect();
    let others = &seats[..seats.len() - 1];
    let (_, before) = movers(network, others, 0, SELLING);
    let (wanted, could) = movers(network, &seats, 0, SELLING);
    (before | wanted & 1 << (others.len() % 64)) & !could != 0
}

/// The trains that may come to wait for the one at `index` of `seats` or for one of these, itself
/// among them: their rounds have track, a block or a station in common. A railway of several lines
/// falls into as many circles, and what happens on one is no matter of the others.
fn circle(network: &Network, seats: &[Seat], index: usize) -> Vec<usize> {
    let rounds: Vec<BTreeSet<Ground>> = seats.iter().map(|seat| round(network, seat)).collect();
    let mut found = BTreeSet::from([index]);
    let mut open = vec![index];
    while let Some(at) = open.pop() {
        for (other, round) in rounds.iter().enumerate() {
            if !found.contains(&other) && !round.is_disjoint(&rounds[at]) {
                found.insert(other);
                open.push(other);
            }
        }
    }
    found.into_iter().collect()
}

/// What only one train or a few can use at a time: the tracks of a station, a block between signals, a
/// piece of track where there are none.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Ground {
    Station(StationId),
    Block(usize),
    Track(SegmentId),
}

/// All that a train comes over on its round.
fn round(network: &Network, seat: &Seat) -> BTreeSet<Ground> {
    let ground = |id: SegmentId| match network.segments[&id].station {
        Some(station) => Ground::Station(station),
        None if network.blocks.around(id).signalled => Ground::Block(network.blocks.of(id)),
        None => Ground::Track(id),
    };
    // Whoever crosses on the level is gone again, unless it may come to stand there.
    let may_stand = |segment: SegmentId| {
        let place = |forward| is_passing_place(network, Leg { segment, forward }, 0.0);
        network.blocks.around(segment).signalled || place(true) || place(false)
    };
    let mut all = BTreeSet::from([ground(seat.at.segment)]);
    let mut starts = seat.starts(network);
    let next = seat.heading_for(network);
    let stops = (0..seat.stops.len()).map(|step| seat.stops[(next + step) % seat.stops.len()]);
    for station in seat.refuge.into_iter().chain(stops) {
        let target = |id| is_platform_of(network, id, station);
        let legs = way(network, &starts, target, |_| false, true).unwrap_or_default();
        // The other track of a loop, too: which one it takes depends on who is where.
        let beside = legs.iter().flat_map(|leg| network.onward(*leg));
        for leg in legs.iter().copied().chain(beside) {
            all.insert(ground(leg.segment));
            let crossed = network.crossed(leg.segment);
            let waits = crossed.filter(|id| may_stand(*id) || may_stand(leg.segment));
            all.extend(waits.map(ground));
        }
        let platforms = network.segments.iter();
        let platforms = platforms.filter(|(_, track)| track.station == Some(station));
        starts = platforms
            .flat_map(|(id, _)| {
                [true, false].map(|forward| Leg {
                    segment: *id,
                    forward,
                })
            })
            .collect();
    }
    all
}

/// Which running trains have a way at all, and the most of them that some order of moves lets go
/// on at least once, a bit for each. The search ends early once all in `enough`, if any, do, or
/// when it has seen as much as `sight` allows.
fn movers(network: &Network, seats: &[Seat], enough: u64, sight: Sight) -> (u64, u64) {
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
        .filter(|(_, seat)| seat.running && !move_of(network, seat, &Holders::new()).is_no_way())
        .fold(0u64, |all, (i, _)| all | 1 << (i % 64));
    let mut seen = BTreeSet::from([key(seats, 0)]);
    let mut open = vec![(seats.to_vec(), 0u64)];
    let mut most = 0u64;
    while let Some((seats, moved)) = open.pop() {
        if moved == wanted {
            return (wanted, wanted);
        }
        if seen.len() > sight.most {
            return (wanted, if sight.hopes { wanted } else { most });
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
            let others = seats.iter().enumerate().filter(|(i, _)| *i != index);
            let taken = others
                .map(|(_, seat)| (seat.at.segment, (seat.train, seat.at)))
                .collect();
            if let Answer::Go(legs) = move_of(network, &seats[index], &taken) {
                let mut next = seats.clone();
                next[index].arrive(network, *legs.last().expect("a way has legs"));
                let moved = moved | 1 << (index % 64);
                if seen.insert(key(&next, moved)) {
                    open.push((next, moved));
                }
            }
        }
    }
    (wanted, most)
}
