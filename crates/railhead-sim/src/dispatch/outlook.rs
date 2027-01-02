//! Whether all trains can go on for ever, which is what the dispatcher looks at before it lets one go.
//!
//! Everything a train can do is a hop: from where it stands to the next place where it can come to
//! stand, over track that no other may be on. The places of all trains together are a position, and a
//! hop leads from one to another. Trains can go on for ever if hops lead round in a circle in which
//! each of them comes to a station. [`Outlook::lasts`] looks for such a circle (Couvreur's search for
//! the connected parts of a graph); it leaves out at once what shows to be lost: trains that stand in
//! each other's way already, and two that could never get past each other.
//!
//! What was worked out about the places is kept until the railway changes. That saves time and changes
//! nothing else, so a copy of a world begins without it.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::sync::Arc;

use super::{
    Answer, FOULING, HELD, Holders, SIGNAL_STOP, Seat, is_platform_of, move_of, step_cost,
};
use crate::track::{Leg, Network, SegmentId, StationId, TrainId};
use crate::train::{Hold, PLATFORM_END, Why};

/// How many ways on from one place are looked at, and how much longer than the best they may be.
const WAYS: usize = 24;
const DETOUR: u64 = 4 * HELD;
/// How many positions are looked at before a train goes on, and for two trains by themselves.
const MOST: usize = 2_000;
const MOST_OF_TWO: usize = 5_000;
/// What is kept at most, so that it does not grow for ever.
const KEPT: usize = 200_000;
const NOWHERE: u64 = u64::MAX;

/// A set of legs, one bit for each way over each segment.
#[derive(Clone, Debug, Default)]
struct Legs(Vec<u64>);

impl Legs {
    fn none(segments: usize) -> Self {
        Self(vec![0; (2 * segments).div_ceil(64)])
    }

    fn has(&self, code: usize) -> bool {
        self.0[code / 64] >> (code % 64) & 1 == 1
    }

    fn add(&mut self, code: usize) {
        self.0[code / 64] |= 1 << (code % 64);
    }

    fn add_all(&mut self, other: &Self) {
        for (all, more) in self.0.iter_mut().zip(&other.0) {
            *all |= more;
        }
    }

    fn meets(&self, other: &Self) -> bool {
        self.0.iter().zip(&other.0).any(|(a, b)| a & b != 0)
    }
}

/// Trains that do the same: as long as each other, with the same stops.
#[derive(Clone, Debug, PartialEq)]
struct Kind {
    length: f64,
    stops: Vec<StationId>,
}

/// Where a train stands, and where it goes from there.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Place {
    kind: usize,
    /// The track it stands on, its front on the last of it.
    trail: Vec<Leg>,
    next: usize,
    refuge: Option<StationId>,
}

/// A way from one place to the next.
#[derive(Debug)]
struct Hop {
    legs: Vec<Leg>,
    /// The legs on which no other train may be.
    closed: Legs,
    to: usize,
    /// Whether it ends at the station the train goes to.
    arrives: bool,
}

/// What there is to know about a place.
#[derive(Debug)]
struct Known {
    place: Place,
    /// The legs the train stands on.
    takes: Vec<usize>,
    /// Worked out when it is asked for the first time.
    hops: Option<Arc<Vec<Hop>>>,
    /// All the track it may ever stand on from here, and all that it needs free.
    range: Option<Arc<[Legs; 2]>>,
}

/// What the trains at their places can do. A train is known by its index in the position.
type Position = Vec<usize>;
/// Some of the trains of a position, a bit for each.
type Trains = u64;

fn bit(train: usize) -> Trains {
    1 << (train % 64)
}

#[derive(Debug, Default)]
pub struct Outlook {
    /// The state of the railway all this is about ([`Network::shape`]).
    shape: u64,
    number: BTreeMap<SegmentId, usize>,
    /// What each leg still costs to a station.
    costs: BTreeMap<StationId, Arc<Vec<u64>>>,
    kinds: Vec<Kind>,
    places: Vec<Known>,
    index: BTreeMap<Place, usize>,
    /// Whether two trains at their places can go on for ever, with those that stay where they are.
    pairs: BTreeMap<Vec<usize>, bool>,
    /// What was asked about already: a position, the trains that move and those it was about, and
    /// whether these are lost.
    asked: BTreeMap<(Position, Trains, Trains), bool>,
    /// The positions from which a way round was found, for the trains that move and those it is about.
    /// A search that comes to one is done. That never changes an answer, only how soon it is there:
    /// without it the search would find a way round as well, or give up, and both mean go.
    good: BTreeMap<(Trains, Trains), BTreeSet<Position>>,
}

/// Nothing of it is state: a copy works it out anew.
impl Clone for Outlook {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl Outlook {
    /// Whether the train at `index` of `seats` may go on, and how far, so that all that can go on for
    /// ever still can afterwards.
    pub(crate) fn ask(
        &mut self,
        network: &Network,
        seats: &[Seat],
        index: usize,
        holders: &Holders,
    ) -> Answer {
        let answer = move_of(network, &seats[index], holders);
        if answer.is_no_way() {
            return answer;
        }
        self.settle(network);
        let now = self.position(network, seats);
        let circle = self.circle(network, &now, index);
        let train = circle.iter().position(|at| *at == index);
        let train = train.expect("it is among them");
        let seats: Vec<&Seat> = circle.iter().map(|at| &seats[*at]).collect();
        let now: Position = circle.iter().map(|at| now[*at]).collect();
        // The way it would like best, then every other that is free.
        let mut ways: Vec<Vec<Leg>> = Vec::new();
        if let Answer::Go(legs) = &answer {
            ways.push(legs.clone());
        }
        ways.extend(self.free(network, now[train], seats[train].train, holders));
        if ways.is_empty() {
            return answer;
        }
        let wanted = self.wanted(network, &seats, &now);
        let mut blame = None;
        let mut first = |outlook: &mut Self, those: Trains| {
            ways.iter().position(|legs| {
                let after = outlook.after(network, seats[train], &now, train, legs);
                let lost = outlook.is_lost(network, &after, wanted, those);
                if lost && blame.is_none() {
                    blame = outlook.lost_with(network, &after, wanted, those, train);
                }
                !lost
            })
        };
        let mut found = first(self, wanted);
        let mut why = Why::Closing;
        if found.is_none() && self.is_lost(network, &now, wanted, wanted) {
            // Trains that are stuck already hold nobody else back.
            let rest = self.salvage(network, &now, wanted);
            found = first(self, rest);
            if rest & bit(train) == 0 {
                why = Why::Shut;
            }
        }
        if let Some(way) = found {
            return Answer::Go(ways.swap_remove(way));
        }
        let Answer::Go(legs) = answer else {
            return answer;
        };
        Answer::Wait(Hold {
            why,
            by: blame.map(|other| seats[other].train),
            post: network.signal_after(legs[0]).map(|(post, _)| post),
        })
    }

    /// The trains that want to go on and cannot for ever, whatever is done. Those of which that is not
    /// known for sure are not among them.
    pub(crate) fn lost(&mut self, network: &Network, seats: &[Seat]) -> Vec<TrainId> {
        self.settle(network);
        let all = self.position(network, seats);
        let mut seen = BTreeSet::new();
        let mut lost = Vec::new();
        for index in 0..all.len() {
            if seen.contains(&index) {
                continue;
            }
            let circle = self.circle(network, &all, index);
            seen.extend(circle.iter().copied());
            let seats: Vec<&Seat> = circle.iter().map(|at| &seats[*at]).collect();
            let now: Position = circle.iter().map(|at| all[*at]).collect();
            let wanted = self.wanted(network, &seats, &now);
            if self.is_lost(network, &now, wanted, wanted) {
                let rest = self.salvage(network, &now, wanted);
                let is_lost = |at: &usize| (wanted & !rest) & bit(*at) != 0;
                let those = (0..now.len()).filter(is_lost).map(|at| seats[at].train);
                lost.extend(those);
            }
        }
        lost
    }

    /// Forgets what is no longer so.
    fn settle(&mut self, network: &Network) {
        if self.shape != network.shape || self.kept() > KEPT {
            *self = Self {
                shape: network.shape,
                number: network.segments.keys().copied().zip(0..).collect(),
                ..Self::default()
            };
        }
    }

    fn kept(&self) -> usize {
        let good = self.good.values().map(BTreeSet::len).sum::<usize>();
        self.places.len() + self.pairs.len() + self.asked.len() + good
    }

    // -- places -----------------------------------------------------------------------------

    fn code(&self, leg: Leg) -> usize {
        2 * self.number[&leg.segment] + usize::from(leg.forward)
    }

    /// Where every train stands once it has come to the end of the track it holds.
    fn position(&mut self, network: &Network, seats: &[Seat]) -> Position {
        let places = seats.iter().map(|seat| {
            let here = network.segments[&seat.at.segment].station;
            let refuge = seat.refuge.filter(|to| here != Some(*to));
            (seat, seat.next, refuge)
        });
        let places: Vec<_> = places.collect();
        places
            .into_iter()
            .map(|(seat, next, refuge)| {
                let kind = self.kind(seat);
                self.place(network, kind, &seat.trail, next, refuge)
            })
            .collect()
    }

    fn kind(&mut self, seat: &Seat) -> usize {
        let is_it = |kind: &Kind| kind.length == seat.length && kind.stops == seat.stops;
        self.kinds.iter().position(is_it).unwrap_or_else(|| {
            self.kinds.push(Kind {
                length: seat.length,
                stops: seat.stops.clone(),
            });
            self.kinds.len() - 1
        })
    }

    /// The place of a train whose front has come to the end of `trail`.
    fn place(
        &mut self,
        network: &Network,
        kind: usize,
        trail: &[Leg],
        next: usize,
        refuge: Option<StationId>,
    ) -> usize {
        let last = *trail.last().expect("a train stands on track");
        let short = if network.segments[&last.segment].station.is_some() {
            PLATFORM_END
        } else if network.signal_after(last).is_some() {
            SIGNAL_STOP
        } else {
            FOULING
        };
        let mut room = -short;
        let mut from = trail.len();
        while from > 0 && room < self.kinds[kind].length {
            from -= 1;
            room += network.segments[&trail[from].segment].length();
        }
        let place = Place {
            kind,
            trail: trail[from..].to_vec(),
            next,
            refuge,
        };
        if let Some(index) = self.index.get(&place) {
            return *index;
        }
        let index = self.places.len();
        self.index.insert(place.clone(), index);
        self.places.push(Known {
            takes: place.trail.iter().map(|leg| self.code(*leg)).collect(),
            place,
            hops: None,
            range: None,
        });
        index
    }

    /// The train at a place as [`move_of`] sees it.
    fn seat(&self, place: &Place) -> Seat {
        let kind = &self.kinds[place.kind];
        Seat {
            train: TrainId(u32::MAX),
            at: *place.trail.last().expect("a train stands on track"),
            trail: place.trail.clone(),
            length: kind.length,
            stops: kind.stops.clone(),
            next: place.next,
            refuge: place.refuge,
            running: true,
            settled: place.trail.len() == 1,
        }
    }

    /// How it is when one train has gone `legs`.
    fn after(
        &mut self,
        network: &Network,
        seat: &Seat,
        now: &Position,
        train: usize,
        legs: &[Leg],
    ) -> Position {
        let mut after = now.clone();
        after[train] = self.came(network, seat, legs);
        after
    }

    /// Where a train is once it has gone `legs`, the first of which is the one it stood on last.
    fn came(&mut self, network: &Network, seat: &Seat, legs: &[Leg]) -> usize {
        let kind = self.kind(seat);
        let mut trail = seat.trail[..seat.trail.len() - 1].to_vec();
        trail.extend(legs);
        let mut came = seat.clone();
        came.arrive(network, *legs.last().expect("a way has legs"));
        self.place(network, kind, &trail, came.next, came.refuge)
    }

    // -- hops -------------------------------------------------------------------------------

    /// What is still to go to the station from the end of each leg.
    fn costs_to(&mut self, network: &Network, station: StationId) -> Arc<Vec<u64>> {
        if let Some(costs) = self.costs.get(&station) {
            return costs.clone();
        }
        let mut costs = vec![NOWHERE; 2 * self.number.len()];
        let mut queue = BinaryHeap::new();
        let platforms = network.segments.iter();
        for (id, _) in platforms.filter(|(id, _)| is_platform_of(network, **id, station)) {
            for forward in [false, true] {
                let segment = *id;
                let leg = Leg { segment, forward };
                costs[self.code(leg)] = 0;
                queue.push(Reverse((0, leg)));
            }
        }
        while let Some(Reverse((cost, leg))) = queue.pop() {
            if costs[self.code(leg)] < cost {
                continue;
            }
            let total = cost + step_cost(network, leg);
            for before in network.onward(leg.reversed()).map(Leg::reversed) {
                let code = self.code(before);
                if total < costs[code] && !network.is_barred(before) {
                    costs[code] = total;
                    queue.push(Reverse((total, before)));
                }
            }
        }
        let costs = Arc::new(costs);
        self.costs.insert(station, costs.clone());
        costs
    }

    fn hops(&mut self, network: &Network, place: usize) -> Arc<Vec<Hop>> {
        if let Some(hops) = &self.places[place].hops {
            return hops.clone();
        }
        let seat = self.seat(&self.places[place].place);
        let ways = self.ways(network, &seat);
        let station = seat.target(network);
        let hops = ways.into_iter().map(|legs| {
            let last = legs.last().expect("a way has legs").segment;
            Hop {
                closed: self.closed(network, &legs),
                to: self.came(network, &seat, &legs),
                arrives: network.segments[&last].station == station,
                legs,
            }
        });
        let hops = Arc::new(hops.collect::<Vec<_>>());
        self.places[place].hops = Some(hops.clone());
        hops
    }

    /// The ways to every place where the train can come to stand next on its way, the best first.
    fn ways(&mut self, network: &Network, seat: &Seat) -> Vec<Vec<Leg>> {
        let here = network.segments[&seat.at.segment].station;
        let Some(station) = seat.target(network).filter(|to| here != Some(*to)) else {
            return Vec::new();
        };
        let costs = self.costs_to(network, station);
        let to_go = |leg: Leg| costs[self.code(leg)];
        let onward = |legs: &[Leg], gone: u64| {
            let last = *legs.last().expect("it begins somewhere");
            let next = network.onward(last).filter(|_| !network.is_barred(last));
            let fresh = next.filter(|next| {
                to_go(*next) != NOWHERE && legs.iter().all(|leg| leg.segment != next.segment)
            });
            let mut next: Vec<(u64, Leg)> = fresh
                .map(|next| (gone + step_cost(network, next), next))
                .collect();
            next.sort_by_key(|(gone, next)| Reverse((gone + to_go(*next), *next)));
            next
        };
        let starts = seat.starts(network);
        let firsts = starts.iter().flat_map(|start| onward(&[*start], 0));
        let Some(best) = firsts.map(|(gone, leg)| gone + to_go(leg)).min() else {
            return Vec::new();
        };
        let mut found: Vec<(u64, Vec<Leg>)> = Vec::new();
        for start in starts {
            let mut open = vec![(0, vec![start], None)];
            while let Some((gone, legs, junction)) = open.pop() {
                for (gone, leg) in onward(&legs, gone) {
                    let cost = gone + to_go(leg);
                    if cost > best + DETOUR {
                        continue;
                    }
                    let mut legs = legs.clone();
                    legs.push(leg);
                    let mut junction = junction;
                    if seat.stops_after(network, &legs, &mut junction, station) {
                        found.push((cost, legs));
                    } else {
                        open.push((gone, legs, junction));
                    }
                }
                if found.len() >= WAYS {
                    break;
                }
            }
        }
        found.sort();
        found.into_iter().map(|(_, legs)| legs).collect()
    }

    /// The legs no other train may be on when one goes `legs`: what [`move_of`] asks for.
    fn closed(&self, network: &Network, legs: &[Leg]) -> Legs {
        let blocks = &network.blocks;
        let mut closed = Legs::none(self.number.len());
        let mut close = |segment: SegmentId| {
            for forward in [false, true] {
                closed.add(self.code(Leg { segment, forward }));
            }
        };
        let home = blocks.of(legs[0].segment);
        for leg in &legs[1..] {
            close(leg.segment);
            network.crossed(leg.segment).for_each(&mut close);
            let block = blocks.of(leg.segment);
            let list = &blocks.list[block];
            if list.signalled && block != home {
                list.segments.iter().copied().for_each(&mut close);
            }
        }
        // On a single line nobody comes to stand where an oncoming train has to pass.
        let is_platform = |leg: Leg| network.segments[&leg.segment].station.is_some();
        let mut last = *legs.last().expect("a way has legs");
        for _ in 0..self.number.len() {
            let mut onward = network.onward(last);
            let (Some(leg), None) = (onward.next(), onward.next()) else {
                break;
            };
            if is_platform(last) || is_platform(leg) || network.is_barred(leg.reversed()) {
                break;
            }
            closed.add(self.code(leg.reversed()));
            last = leg;
        }
        closed
    }

    /// The ways on that are free while the trains hold what they hold.
    fn free(
        &mut self,
        network: &Network,
        place: usize,
        train: TrainId,
        holders: &Holders,
    ) -> Vec<Vec<Leg>> {
        let hops = self.hops(network, place);
        let is_free = |hop: &&Hop| {
            holders.values().all(|(by, leg)| {
                if *by == train {
                    hop.legs[1..].iter().all(|own| own.segment != leg.segment)
                } else {
                    !hop.closed.has(self.code(*leg))
                }
            })
        };
        let free = hops.iter().filter(is_free);
        free.map(|hop| hop.legs.clone()).collect()
    }

    // -- who meets whom ---------------------------------------------------------------------

    /// All the track a train may ever stand on from a place, and all it needs free.
    fn range(&mut self, network: &Network, place: usize) -> Arc<[Legs; 2]> {
        if let Some(range) = &self.places[place].range {
            return range.clone();
        }
        let none = || Legs::none(self.number.len());
        let mut range = [none(), none()];
        let mut seen = BTreeSet::from([place]);
        let mut open = vec![place];
        while let Some(at) = open.pop() {
            if let Some(known) = self.places[at].range.clone() {
                range[0].add_all(&known[0]);
                range[1].add_all(&known[1]);
                continue;
            }
            for code in &self.places[at].takes {
                range[0].add(*code);
            }
            for hop in self.hops(network, at).iter() {
                range[1].add_all(&hop.closed);
                if seen.insert(hop.to) {
                    open.push(hop.to);
                }
            }
        }
        let range = Arc::new(range);
        self.places[place].range = Some(range.clone());
        range
    }

    /// The trains that may come to stand in the way of the one at `index` or of one of these, itself
    /// among them. A railway of several lines falls into as many circles, and what happens on one is
    /// no matter of the others.
    fn circle(&mut self, network: &Network, all: &Position, index: usize) -> Vec<usize> {
        let ranges: Vec<_> = all.iter().map(|at| self.range(network, *at)).collect();
        let meets = |a: usize, b: usize| {
            ranges[a][0].meets(&ranges[b][1]) || ranges[b][0].meets(&ranges[a][1])
        };
        let mut found = BTreeSet::from([index]);
        let mut open = vec![index];
        while let Some(at) = open.pop() {
            for other in 0..all.len() {
                if !found.contains(&other) && meets(at, other) {
                    found.insert(other);
                    open.push(other);
                }
            }
        }
        found.into_iter().collect()
    }

    /// The trains that are under way and have a way.
    fn wanted(&mut self, network: &Network, seats: &[&Seat], now: &Position) -> Trains {
        let trains = (0..now.len())
            .filter(|train| seats[*train].running && !self.hops(network, now[*train]).is_empty());
        trains.fold(0, |all, train| all | bit(train))
    }

    // -- for ever ---------------------------------------------------------------------------

    /// Whether any hop is free for a train while `others` are where they are.
    fn is_free(&self, hop: &Hop, train: usize, others: impl Iterator<Item = usize>) -> bool {
        // Its own tail must be clear of it, too: it may come round to it.
        let own = &self.places[train].takes;
        let has_own = |leg: &Leg| own.iter().any(|code| code / 2 == self.code(*leg) / 2);
        if hop.legs[1..].iter().any(has_own) {
            return false;
        }
        let mut takes = others.flat_map(|at| &self.places[at].takes);
        takes.all(|code| !hop.closed.has(*code))
    }

    /// The trains among `those` that cannot go on even if all of them that can were gone.
    fn stuck(&mut self, network: &Network, at: &Position, wanted: Trains, those: Trains) -> Trains {
        let mut left = those;
        loop {
            let goes = (0..at.len()).filter(|train| left & bit(*train) != 0);
            let goes = goes.collect::<Vec<_>>().into_iter().find(|train| {
                let hops = self.hops(network, at[*train]);
                let there = |other: &usize| {
                    other != train && (left & bit(*other) != 0 || wanted & bit(*other) == 0)
                };
                let is_free = |hop: &Hop| {
                    let others = (0..at.len()).filter(there).map(|other| at[other]);
                    self.is_free(hop, at[*train], others)
                };
                hops.iter().any(is_free)
            });
            match goes {
                Some(train) => left &= !bit(train),
                None => return left,
            }
        }
    }

    /// Whether two trains could go on for ever if only they and those that stay were there.
    fn are_two_fine(&mut self, network: &Network, two: [usize; 2], stay: &[usize]) -> bool {
        let position: Position = two.iter().chain(stay).copied().collect();
        if let Some(known) = self.pairs.get(&position) {
            return *known;
        }
        let fine = self.lasts(network, &position, 0b11, 0b11, MOST_OF_TWO) != Some(false);
        self.pairs.insert(position, fine);
        fine
    }

    /// Two or more of `those` of which it shows at once that they cannot all go on for ever. Where only
    /// `moved` is at another place than before, only what is new is looked at.
    fn shows_lost(
        &mut self,
        network: &Network,
        at: &Position,
        wanted: Trains,
        those: Trains,
        moved: Option<usize>,
    ) -> Trains {
        let stuck = self.stuck(network, at, wanted, those);
        if stuck != 0 || those.count_ones() < 3 {
            return stuck;
        }
        let stay = (0..at.len()).filter(|train| wanted & bit(*train) == 0);
        let stay: Vec<usize> = stay.map(|train| at[train]).collect();
        let among: Vec<usize> = (0..at.len()).filter(|i| those & bit(*i) != 0).collect();
        for (place, one) in among.iter().enumerate() {
            for other in &among[place + 1..] {
                let is_new = moved.is_none_or(|moved| moved == *one || moved == *other);
                if is_new && !self.are_two_fine(network, [at[*one], at[*other]], &stay) {
                    return bit(*one) | bit(*other);
                }
            }
        }
        0
    }

    /// Another train that `train` would lock itself in with.
    fn lost_with(
        &mut self,
        network: &Network,
        at: &Position,
        wanted: Trains,
        those: Trains,
        train: usize,
    ) -> Option<usize> {
        let lost = self.shows_lost(network, at, wanted, those, None);
        let others = (0..at.len()).filter(|other| *other != train && those & bit(*other) != 0);
        let others: Vec<usize> = others
            .filter(|other| lost == 0 || lost & bit(*other) != 0)
            .collect();
        let here = self.range(network, at[train]);
        // Rather one of its own line than one of a line that only crosses it.
        let near = others.iter().copied().find(|other| {
            let there = self.range(network, at[*other]);
            here[0].meets(&there[0])
        });
        near.or(others.first().copied())
    }

    /// As many of the trains `wanted` as can go on for ever, where not all can.
    fn salvage(&mut self, network: &Network, now: &Position, wanted: Trains) -> Trains {
        let mut those = wanted;
        while those != 0 && self.is_lost(network, now, wanted, those) {
            let mut lost = self.shows_lost(network, now, wanted, those, None);
            if lost == 0 {
                // The one without which the others can, or else any.
                let among = (0..now.len()).map(bit).filter(|one| those & one != 0);
                let among: Vec<Trains> = among.collect();
                let one = among.iter().copied().find(|one| {
                    let rest = those & !one;
                    !self.is_lost(network, now, wanted, rest)
                });
                lost = one.unwrap_or(among[0]);
            }
            those &= !lost;
        }
        those
    }

    /// Whether it is certain that not all trains `those` can go on for ever from a position.
    fn is_lost(&mut self, network: &Network, at: &Position, wanted: Trains, those: Trains) -> bool {
        let question = (at.clone(), wanted, those);
        if let Some(known) = self.asked.get(&question) {
            return *known;
        }
        let lasts = self.lasts(network, at, wanted, those, MOST);
        // Lines that only cross make many positions together, and few each.
        let is_lost = lasts.map_or_else(
            || self.is_line_lost(network, at, wanted, those),
            |lasts| !lasts,
        );
        self.asked.insert(question, is_lost);
        is_lost
    }

    /// Whether the trains of one line, which may come to stand on the same track, could not go on for
    /// ever even if those of the other lines were gone.
    fn is_line_lost(
        &mut self,
        network: &Network,
        at: &Position,
        wanted: Trains,
        those: Trains,
    ) -> bool {
        let stands: Vec<_> = at.iter().map(|at| self.range(network, *at)).collect();
        let mut left: BTreeSet<usize> = (0..at.len()).filter(|i| wanted & bit(*i) != 0).collect();
        while let Some(one) = left.pop_first() {
            let mut line = vec![one];
            let mut looked = 0;
            while looked < line.len() {
                let shares = |other: &usize| stands[line[looked]][0].meets(&stands[*other][0]);
                let more: Vec<usize> = left.iter().copied().filter(shares).collect();
                left.retain(|other| !more.contains(other));
                line.extend(more);
                looked += 1;
            }
            if left.is_empty() && line.len() as u32 == wanted.count_ones() {
                return false;
            }
            line.sort_unstable();
            let stay = (0..at.len()).filter(|train| wanted & bit(*train) == 0);
            let here: Position = line.iter().copied().chain(stay).map(|i| at[i]).collect();
            let of_line = |trains: Trains| {
                let bits = line.iter().enumerate();
                bits.filter(|(_, train)| trains & bit(**train) != 0)
                    .fold(0, |all, (index, _)| all | bit(index))
            };
            if self.is_lost(network, &here, of_line(wanted), of_line(those)) {
                return true;
            }
        }
        false
    }

    /// Whether the trains `those` can go on for ever from a position, with all `wanted` moving and the
    /// others staying where they are. `None` if it is not known after `most` positions.
    fn lasts(
        &mut self,
        network: &Network,
        begin: &Position,
        wanted: Trains,
        those: Trains,
        most: usize,
    ) -> Option<bool> {
        if those == 0 {
            return Some(true);
        }
        let has_way = |outlook: &mut Self, train: usize| {
            those & bit(train) == 0 || !outlook.hops(network, begin[train]).is_empty()
        };
        if !(0..begin.len()).all(|train| has_way(self, train))
            || self.shows_lost(network, begin, wanted, those, None) != 0
        {
            return Some(false);
        }
        let good = self.good.remove(&(wanted, those)).unwrap_or_default();
        let mut search = Search {
            good,
            ..Search::default()
        };
        let lasts = self.search(network, &mut search, begin, wanted, those, most);
        if lasts == Some(true) {
            let way = search
                .path
                .iter()
                .map(|(at, _)| search.positions[*at].clone());
            search.good.extend(way);
        }
        self.good.insert((wanted, those), search.good);
        lasts
    }

    fn search(
        &mut self,
        network: &Network,
        search: &mut Search,
        begin: &Position,
        wanted: Trains,
        those: Trains,
        most: usize,
    ) -> Option<bool> {
        if search.good.contains(begin) {
            return Some(true);
        }
        search.come(self, network, begin.clone(), None, 0, wanted);
        while let Some((from, open)) = search.path.last_mut() {
            let from = *from;
            let Some((train, to, arrives)) = open.pop() else {
                search.leave();
                continue;
            };
            let mut position = search.positions[from].clone();
            position[train] = to;
            let round = if arrives { bit(train) } else { 0 };
            match search.numbers.get(&position) {
                Some(None) => {}
                Some(Some(back)) => {
                    let back = *back;
                    if search.close(back, round) & those == those {
                        return Some(true);
                    }
                }
                None => {
                    if search.numbers.len() >= most {
                        return None;
                    }
                    if search.good.contains(&position) {
                        return Some(true);
                    }
                    if self.shows_lost(network, &position, wanted, those, Some(train)) == 0 {
                        search.come(self, network, position, Some(train), round, wanted);
                    } else {
                        search.numbers.insert(position, None);
                    }
                }
            }
        }
        Some(false)
    }
}

/// A hop that can be tried: the train, its place afterwards and whether it arrives.
type Open = (usize, usize, bool);

/// A search through the positions: from each to the next until one comes round again.
#[derive(Default)]
struct Search {
    /// From these it is known that a way leads round.
    good: BTreeSet<Position>,
    positions: Vec<Position>,
    /// Each position seen and its number; none once it is known that it leads nowhere.
    numbers: BTreeMap<Position, Option<usize>>,
    /// The positions on the way to where it is, and the hops from each that were not tried yet.
    path: Vec<(usize, Vec<Open>)>,
    /// The parts of the way that lead round, each from one position on: the trains that come to a
    /// station in it, and the one that does on the hop into it.
    rounds: Vec<(usize, Trains, Trains)>,
    /// The positions that may still lead round.
    live: Vec<usize>,
}

impl Search {
    /// Comes to a new position, by a hop of `moved` after which those in `round` have arrived.
    fn come(
        &mut self,
        outlook: &mut Outlook,
        network: &Network,
        position: Position,
        moved: Option<usize>,
        round: Trains,
        wanted: Trains,
    ) {
        let number = self.positions.len();
        self.rounds.push((number, 0, round));
        let arrived = self.rounds.iter().fold(0, |all, (_, a, b)| all | a | b);
        let trains = (0..position.len()).filter(|train| wanted & bit(*train) != 0);
        let mut trains: Vec<usize> = trains.collect();
        // Tried first is who comes last here: who moved, then who has not arrived on the way so far.
        trains.sort_by_key(|train| {
            let waits = arrived & bit(*train) == 0;
            (Some(*train) == moved, waits, Reverse(*train))
        });
        let mut open = Vec::new();
        for train in trains {
            let hops = outlook.hops(network, position[train]);
            let others = || (0..position.len()).filter(|other| *other != train);
            let free = hops.iter().rev().filter(|hop| {
                let others = others().map(|other| position[other]);
                outlook.is_free(hop, position[train], others)
            });
            open.extend(free.map(|hop| (train, hop.to, hop.arrives)));
        }
        self.numbers.insert(position.clone(), Some(number));
        self.positions.push(position);
        self.live.push(number);
        self.path.push((number, open));
    }

    /// A hop leads back to a position on the way: everything since leads round. The trains that
    /// arrive in it.
    fn close(&mut self, back: usize, round: Trains) -> Trains {
        let mut all = round;
        while let Some((from, arrive, into)) = self.rounds.pop() {
            all |= arrive;
            if from <= back {
                self.rounds.push((from, all, into));
                break;
            }
            all |= into;
        }
        all
    }

    /// Everything from the last position was tried.
    fn leave(&mut self) {
        let Some((number, _)) = self.path.pop() else {
            return;
        };
        if self.rounds.last().is_some_and(|(from, ..)| *from == number) {
            self.rounds.pop();
            while let Some(at) = self.live.pop() {
                self.numbers.insert(self.positions[at].clone(), None);
                if at == number {
                    break;
                }
            }
        }
    }
}
