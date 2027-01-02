//! What becomes of the trains when a line gets its second track: those on the wrong one of the two,
//! and those on a passing loop that makes way, go on from the same place on the track for their way.

use std::collections::{BTreeMap, BTreeSet};

use glam::DVec2;

use crate::build::Works;
use crate::command::Command;
use crate::dispatch::Foresight;
use crate::track::{Diamond, Leg, Network, NodeId, SegmentId, TrainId};
use crate::train::Train;
use crate::world::World;

/// How far a train may be set over, in metres: a little more than to the next track.
const ASIDE: f64 = 14.0;
/// How nearly the two tracks run the same way there.
const SAME_WAY: f64 = 0.9;

/// A train that is set over: the track it holds from now on, and how far its front is along it.
#[derive(Clone, Debug)]
pub struct Move {
    pub train: TrainId,
    pub trail: Vec<Leg>,
    pub front: f64,
}

/// Trains that stand where they can neither stay nor go over yet.
pub type Blocked = Vec<TrainId>;

/// The new railway, and the old one the trains still are on.
struct Changeover<'a> {
    world: &'a World,
    works: &'a Works,
}

/// Where the trains go that `works` leave on the wrong track, or which of them are in the way.
pub fn plan(world: &World, works: &Works) -> Result<Vec<Move>, Blocked> {
    let over = Changeover { world, works };
    let mut moves = Vec::new();
    let mut blocked = Blocked::new();
    let mut trails: BTreeMap<TrainId, Vec<Leg>> = BTreeMap::new();
    for (id, train) in &world.trains {
        let mut follows = train.clone();
        for (cut, rest) in &works.cuts {
            follows.follow_split(*cut, *rest);
        }
        trails.insert(*id, follows.trail.clone());
        if !follows.trail.iter().any(|leg| over.is_wrong(*leg)) {
            continue;
        }
        match over.set_over(train, &follows.trail) {
            Some((trail, front)) => {
                trails.insert(*id, trail.clone());
                moves.push(Move {
                    train: *id,
                    trail,
                    front,
                });
            }
            None => blocked.push(*id),
        }
    }
    let mut held: BTreeMap<SegmentId, TrainId> = BTreeMap::new();
    for (id, trail) in &trails {
        for leg in trail {
            if held.insert(leg.segment, *id).is_some_and(|by| by != *id) {
                blocked.push(*id);
            }
        }
    }
    for (id, trail) in &trails {
        let last = trail.last().expect("a train stands on track");
        if over.shuts_in(*last, *id, &held) {
            blocked.push(*id);
        }
    }
    if blocked.is_empty() {
        Ok(moves)
    } else {
        Err(blocked)
    }
}

/// The trains that can go on for ever now and no longer could if `works` were done at once and signals
/// placed along the places in `sign`: they would be set over where another can no longer get past them.
pub fn locks_in(world: &World, works: &Works, sign: &[DVec2]) -> Blocked {
    if world.trains.len() < 2 || world.foresight() != Foresight::Ever {
        return Blocked::new();
    }
    let mut after = world.clone();
    after.take_over(works.clone());
    for signal in after.signals_along(sign).unwrap_or_default() {
        if after.apply(&signal).is_err() {
            break;
        }
    }
    let mut lost = after.lost();
    if !lost.is_empty() {
        let before = world.lost();
        lost.retain(|id| !before.contains(id));
    }
    lost
}

/// Whether `command` gives another railway or other trains than before version 9 of the game
/// ([`crate::replay`]): trains were not set over then, a second track ended where two loops touch, and
/// a line without signals was one block with a line with signals that it crosses.
pub(crate) fn is_other_now(world: &World, command: &Command) -> bool {
    let Ok(plan) = world.plan(command) else {
        return true;
    };
    let Some(works) = &plan.works else {
        return false;
    };
    let ends = |id: &SegmentId| world.network.segments.get(id).map(|track| track.nodes);
    let gone: Vec<_> = works.removed.iter().filter_map(ends).collect();
    let touch = |(index, one): (usize, &[NodeId; 2])| {
        let mut others = gone[index + 1..].iter().flatten();
        others.any(|node| one.contains(node))
    };
    let is_mixed = |diamond: &Diamond| {
        let [one, other] = diamond.segments;
        let blocks = &works.network.blocks;
        blocks.around(one).signalled != blocks.around(other).signalled
    };
    !plan.clear.is_empty()
        || !works.moves.is_empty()
        || gone.iter().enumerate().any(touch)
        || works.network.diamonds.iter().any(is_mixed)
}

impl Changeover<'_> {
    fn network(&self) -> &Network {
        &self.works.network
    }

    fn is_platform(&self, id: SegmentId) -> bool {
        self.network().segments[&id].station.is_some()
            || self.works.platforms.iter().any(|(_, p)| p.segment == id)
    }

    /// Whether the track was not there before, not even as a part of other. New track that has no way
    /// of its own is a crossover, and may lead back to the wrong one of the two.
    fn is_new(&self, id: SegmentId) -> bool {
        !self.world.network.segments.contains_key(&id)
            && self.works.cuts.iter().all(|(_, rest)| *rest != id)
    }

    /// Whether `leg` is no more, or now runs against the way of its track.
    fn is_wrong(&self, leg: Leg) -> bool {
        let Some(track) = self.network().segments.get(&leg.segment) else {
            return true;
        };
        let had = self.world.network.segments.get(&leg.segment);
        track.running == Some(!leg.forward) && had.is_none_or(|had| had.running.is_none())
    }

    /// The same train on the track for its way. `trail` is what it holds, cuts and all.
    fn set_over(&self, train: &Train, trail: &[Leg]) -> Option<(Vec<Leg>, f64)> {
        let (leg, along) = train.locate(&self.world.network, train.front);
        let (at, way) = self.world.network.segments[&leg.segment].path.at(along);
        let way = if leg.forward { way } else { -way };
        let (_, first, along) = self
            .network()
            .segments
            .iter()
            .filter_map(|(id, track)| {
                let (along, off) = track.path.nearest(at);
                let same = track.path.at(along).1.dot(way);
                let forward = same > 0.0;
                let is_right = track.running.map_or_else(
                    || !self.is_new(*id) || self.is_platform(*id),
                    |running| running == forward,
                );
                let leg = Leg {
                    segment: *id,
                    forward,
                };
                (off < ASIDE && same.abs() > SAME_WAY && is_right).then_some((off, leg, along))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))?;
        let length = |leg: Leg| self.network().segments[&leg.segment].length();
        let mut front = if first.forward {
            along
        } else {
            length(first) - along
        };
        let mut legs = vec![first];
        // Back to where its tail is, best along the track it is on or the one for its way.
        while front < train.length() {
            let behind = self.network().onward(legs[0].reversed());
            let rank = |leg: &Leg| match self.network().segments[&leg.segment].running {
                _ if trail.contains(leg) => 0,
                Some(way) if way == leg.forward => 1,
                Some(_) => 4,
                None if self.is_platform(leg.segment) => 2,
                None => 3,
            };
            let next = behind.map(Leg::reversed).min_by_key(rank)?;
            if legs.contains(&next) || rank(&next) == 4 {
                return None;
            }
            front += length(next);
            legs.insert(0, next);
        }
        Some((legs, front))
    }

    /// Whether a train that comes to stand on `last` keeps another in at the platform before it:
    /// it is past the points already.
    fn shuts_in(&self, last: Leg, id: TrainId, held: &BTreeMap<SegmentId, TrainId>) -> bool {
        // A train whose track goes and that finds no other is in the way as it is.
        let Some(track) = self.network().segments.get(&last.segment) else {
            return false;
        };
        let had = self.world.network.segments.get(&last.segment);
        let is_doubled = track.running.is_some() && had.is_none_or(|had| had.running.is_none());
        if self.is_platform(last.segment) || !is_doubled {
            return false;
        }
        let onward: BTreeSet<Leg> = self.network().onward(last).collect();
        let is_taken = |leg: &Leg| {
            self.is_platform(leg.segment) && held.get(&leg.segment).is_some_and(|by| *by != id)
        };
        !onward.is_empty() && onward.iter().all(is_taken)
    }
}
