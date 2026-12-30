//! Signals the player places, and the blocks they divide the railway into.
//!
//! A signal stands at a node of plain track and is meant for the trains that go one way past it.
//! Track that holds together without passing a signal is one block; a platform is always a block
//! of its own, and lines that cross on the level belong to one block, unless only one of them has
//! signals. A block with a signal at its border is given to one train at a time, whole. Where no
//! signal stands the dispatcher hands out segments by its own rule ([`crate::dispatch`]).

use std::collections::{BTreeMap, BTreeSet};

use glam::DVec2;
use serde::{Deserialize, Serialize};

use crate::build::{Draft, REFUND};
use crate::command::Command;
use crate::dispatch;
use crate::double::SPACING;
use crate::geometry::perp;
use crate::survey::{Money, POUND, Refusal};
use crate::track::{Leg, Network, NodeId, SegmentId, Spot, StationId};
use crate::world::World;

/// What a signal asks before it lets a train pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SignalKind {
    /// The block behind it is clear.
    Block,
    /// The block behind it is clear, and the train can leave it whole on the other side: for the
    /// approach to junctions, crossings and stations, which a waiting train must not close.
    Junction,
}

impl SignalKind {
    pub const ALL: [Self; 2] = [Self::Block, Self::Junction];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Block => "Block signal",
            Self::Junction => "Junction signal",
        }
    }

    #[must_use]
    pub fn price(self) -> Money {
        match self {
            Self::Block => 350 * POUND,
            Self::Junction => 550 * POUND,
        }
    }
}

/// A signal for one way past its node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Signal {
    /// What the player knows it by.
    pub number: u32,
    pub kind: SignalKind,
}

/// Where a signal stands: its node, and whether it is for trains that go along the node's
/// direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Post {
    pub node: NodeId,
    pub ahead: bool,
}

/// Track that holds together without passing a signal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Block {
    pub segments: Vec<SegmentId>,
    /// Whether a signal stands at its border: one train has all of it.
    pub signalled: bool,
}

/// The blocks of a network.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Blocks {
    pub list: Vec<Block>,
    of: BTreeMap<SegmentId, usize>,
}

impl Blocks {
    /// The number of the block `segment` belongs to.
    #[must_use]
    pub fn of(&self, segment: SegmentId) -> usize {
        self.of[&segment]
    }

    #[must_use]
    pub fn around(&self, segment: SegmentId) -> &Block {
        &self.list[self.of(segment)]
    }

    pub(crate) fn derive(network: &Network) -> Self {
        let ids: Vec<SegmentId> = network.segments.keys().copied().collect();
        let place: BTreeMap<SegmentId, usize> = ids.iter().copied().zip(0..).collect();
        // Every segment points to another of its block, the first of them to itself.
        let mut leader: Vec<usize> = (0..ids.len()).collect();
        fn find(leader: &mut [usize], mut at: usize) -> usize {
            while leader[at] != at {
                leader[at] = leader[leader[at]];
                at = leader[at];
            }
            at
        }
        let join = |leader: &mut Vec<usize>, a: SegmentId, b: SegmentId| {
            let (a, b) = (find(leader, place[&a]), find(leader, place[&b]));
            let (low, high) = (a.min(b), a.max(b));
            leader[high] = low;
        };
        let is_platform = |id: SegmentId| network.segments[&id].station.is_some();
        for node in network.nodes.values().filter(|node| !node.has_signal()) {
            let mut open = node
                .branches
                .iter()
                .map(|branch| branch.leg.segment)
                .filter(|id| !is_platform(*id));
            if let Some(first) = open.next() {
                for other in open {
                    join(&mut leader, first, other);
                }
            }
        }
        let posts = network.nodes.values().filter(|node| node.has_signal());
        let beside = posts.flat_map(|node| node.branches.iter().map(|branch| branch.leg.segment));
        let signalled: BTreeSet<usize> = beside.map(|id| find(&mut leader, place[&id])).collect();
        let is_signalled: Vec<bool> = (0..ids.len())
            .map(|index| signalled.contains(&find(&mut leader, index)))
            .collect();
        for diamond in &network.diamonds {
            // A line without signals that crosses one with them keeps its own rule, and its loops.
            // Who runs over the crossing asks for the track that it crosses in any case.
            let [one, other] = diamond.segments;
            if is_signalled[place[&one]] == is_signalled[place[&other]] {
                join(&mut leader, one, other);
            }
        }
        let mut blocks = Self::default();
        let mut number = BTreeMap::new();
        for (index, id) in ids.iter().enumerate() {
            let first = find(&mut leader, index);
            let block = *number.entry(first).or_insert_with(|| {
                blocks.list.push(Block::default());
                blocks.list.len() - 1
            });
            blocks.list[block].segments.push(*id);
            blocks.of.insert(*id, block);
        }
        for node in network.nodes.values().filter(|node| node.has_signal()) {
            for branch in &node.branches {
                let block = blocks.of(branch.leg.segment);
                blocks.list[block].signalled = true;
            }
        }
        blocks
    }
}

impl Network {
    /// Where a signal stands for a train that comes to the end of `leg`, and where it would.
    #[must_use]
    pub fn post_after(&self, leg: Leg) -> Option<Post> {
        let node = self.segments[&leg.segment].nodes[usize::from(leg.forward)];
        let came = self.nodes[&node]
            .branches
            .iter()
            .find(|branch| branch.leg == leg.reversed())?;
        Some(Post {
            node,
            ahead: !came.ahead,
        })
    }

    #[must_use]
    pub fn signal(&self, post: Post) -> Option<&Signal> {
        self.nodes.get(&post.node)?.signals[usize::from(post.ahead)].as_ref()
    }

    /// The signal a train meets at the end of `leg`.
    #[must_use]
    pub fn signal_after(&self, leg: Leg) -> Option<(Post, Signal)> {
        let post = self.post_after(leg)?;
        self.signal(post).map(|signal| (post, *signal))
    }

    /// Whether signals forbid to go on at the end of `leg`: one stands there, but only for trains
    /// that come the other way.
    #[must_use]
    pub fn is_barred(&self, leg: Leg) -> bool {
        self.post_after(leg).is_some_and(|post| {
            let other = Post {
                ahead: !post.ahead,
                ..post
            };
            self.signal(post).is_none() && self.signal(other).is_some()
        })
    }

    /// The legs a train may take after `leg` by the signals.
    pub fn allowed(&self, leg: Leg) -> impl Iterator<Item = Leg> + '_ {
        self.onward(leg).filter(move |_| !self.is_barred(leg))
    }

    /// Every signal and where it stands.
    pub fn signals(&self) -> impl Iterator<Item = (Post, &Signal)> {
        self.nodes.iter().flat_map(|(id, node)| {
            [false, true].into_iter().filter_map(move |ahead| {
                let signal = node.signals[usize::from(ahead)].as_ref()?;
                Some((Post { node: *id, ahead }, signal))
            })
        })
    }
}

/// How far apart signals stand that are placed along two tracks at once.
pub(crate) const SIGHT: f64 = 300.0;

impl World {
    /// The commands that place signals along both of two tracks, each for the way trains run there,
    /// where the most of them lies between two crossovers; `line` are places along them. Beside a
    /// platform trains run both ways up to the crossover. `None` if there is no room for them, no
    /// money, or if they would close a platform's way to another station.
    pub(crate) fn signals_along(&self, line: &[DVec2]) -> Option<Vec<Command>> {
        let network = &self.network;
        let run = |place: &DVec2| -> Option<f64> {
            let at = network.nearest(*place, 1.0)?;
            network.segments[&at.segment].running?;
            let legs = network.plain_track(at.segment, f64::INFINITY, true);
            let lengths = legs
                .iter()
                .map(|leg| network.segments[&leg.segment].length());
            Some(lengths.sum())
        };
        let lengths = line.iter().filter_map(|place| Some((*place, run(place)?)));
        let (place, _) = lengths.max_by(|a, b| a.1.total_cmp(&b.1))?;
        let first = network.nearest(place, 1.0).expect("just found");
        let aside = perp(network.segments[&first.segment].path.at(first.along).1) * SPACING;
        let mut trial = self.clone();
        let mut placed = Vec::new();
        for place in [place, place + aside, place - aside] {
            let Some(at) = trial.network.nearest(place, 1.5) else {
                continue;
            };
            let Some(forward) = trial.network.segments[&at.segment].running else {
                continue;
            };
            let signals = Command::PlaceSignal {
                at,
                forward,
                kind: SignalKind::Block,
                every: Some(SIGHT),
            };
            if trial.apply(&signals).is_ok() {
                placed.push(signals);
            }
        }
        let is_right = placed.len() == 2 && trial.reached().is_superset(&self.reached());
        is_right.then_some(placed)
    }

    /// The stations a train gets to from each platform.
    fn reached(&self) -> BTreeSet<(SegmentId, StationId)> {
        let stations = self.stations.values();
        let platforms = stations.flat_map(|station| &station.platforms);
        let ways = platforms.flat_map(|platform| {
            let segment = platform.segment;
            let starts = [true, false].map(|forward| Leg { segment, forward });
            let stations = self.stations.keys().copied();
            stations
                .filter(move |to| dispatch::is_reachable(&self.network, &starts, *to))
                .map(move |to| (segment, to))
        });
        ways.collect()
    }
}

/// How far a signal stands from a junction where tracks come together, so that a train before it
/// does not foul the other track; from the points where they part; and from a level crossing.
const FOULS: f64 = crate::dispatch::FOULING;
const POINTS: f64 = 14.0;
const CROSSES: f64 = 30.0;
/// A signal asked for this near to a node of plain track stands at it.
const SNAP: f64 = 14.0;
/// Signals for one way are not repeated closer than this.
const SPARSE: f64 = 90.0;

impl Draft<'_> {
    /// Where a signal at the spot stands, for trains that run from the segment's start to its end
    /// if `forward`.
    fn post_at(&self, spot: Spot, forward: bool) -> Result<Place, Refusal> {
        let network = self.network();
        let segment = network.segments.get(&spot.segment);
        let segment = segment.ok_or(Refusal::NoTrackHere)?;
        let leg = Leg {
            segment: spot.segment,
            forward,
        };
        let at_node = |node: NodeId, leg: Leg| {
            let post = network.post_after(leg).expect("the leg ends at the node");
            debug_assert_eq!(post.node, node);
            Place::Node(post)
        };
        if segment.station.is_some() {
            // At a platform it stands at the end trains leave by.
            let post = network.post_after(leg).expect("a leg ends at a node");
            return if network.nodes[&post.node].is_plain() {
                Ok(Place::Node(post))
            } else {
                Err(Refusal::SignalTooNear { needed: POINTS })
            };
        }
        let length = segment.length();
        for (end, off) in [(0, spot.along), (1, length - spot.along)] {
            let id = segment.nodes[end];
            if network.nodes[&id].is_plain() {
                if off < SNAP {
                    let to_end = Leg {
                        segment: spot.segment,
                        forward: end == 1,
                    };
                    let Place::Node(post) = at_node(id, to_end) else {
                        unreachable!("it stands at a node");
                    };
                    // Trains that leave the segment here, or the ones that come in.
                    let ahead = post.ahead == (forward == (end == 1));
                    return Ok(Place::Node(Post { ahead, ..post }));
                }
            } else {
                let needed = self.keeps_off(spot.segment, end);
                if off < needed {
                    return Err(Refusal::SignalTooNear { needed });
                }
            }
        }
        if segment.is_bridge(spot.along) {
            return Err(Refusal::OnABridge);
        }
        if segment.is_tunnel(spot.along) {
            return Err(Refusal::InATunnel);
        }
        if network.to_diamond(spot) < CROSSES {
            return Err(Refusal::SignalTooNear { needed: CROSSES });
        }
        Ok(Place::Track(spot))
    }

    /// How far a signal on `segment` keeps from its node at the start (0) or the end (1).
    fn keeps_off(&self, segment: SegmentId, end: usize) -> f64 {
        let network = self.network();
        let node = &network.nodes[&network.segments[&segment].nodes[end]];
        let leg = Leg {
            segment,
            forward: end == 0,
        };
        let side = node.branches.iter().find(|branch| branch.leg == leg);
        let side = side.map(|branch| branch.ahead);
        let together = node
            .branches
            .iter()
            .filter(|b| Some(b.ahead) == side)
            .count();
        if together > 1 { FOULS } else { POINTS }
    }

    fn post(&mut self, place: Place, forward: bool, kind: SignalKind) -> Result<(), Refusal> {
        let post = match place {
            Place::Node(post) => post,
            Place::Track(spot) => Post {
                // The node looks the way the segment runs.
                node: self.cut(spot),
                ahead: forward,
            },
        };
        let network = &mut self.works.network;
        let number = network.numbered + 1;
        let node = network.nodes.get_mut(&post.node).expect("known node");
        let slot = &mut node.signals[usize::from(post.ahead)];
        let number = match slot {
            Some(signal) if signal.kind == kind => return Err(Refusal::SignalHere),
            Some(signal) => signal.number,
            None => number,
        };
        *slot = Some(Signal { number, kind });
        network.numbered = network.numbered.max(number);
        self.price += kind.price();
        self.works.posts.push(post);
        Ok(())
    }

    /// Places a signal at the spot; and with `every`, along all the plain track through it, one
    /// each that many metres, with a junction signal before what the line runs into.
    pub fn signals(
        &mut self,
        at: Spot,
        forward: bool,
        kind: SignalKind,
        every: Option<f64>,
    ) -> Result<(), Refusal> {
        let place = self.post_at(at, forward);
        let Some(every) = every else {
            return self.post(place?, forward, kind);
        };
        let every = every.max(SPARSE);
        let network = self.network();
        let segment = network.segments.get(&at.segment);
        if segment.ok_or(Refusal::NoTrackHere)?.station.is_some() {
            return Err(Refusal::StationHere);
        }
        let mut run = network.plain_track(at.segment, 20_000.0, true);
        if !forward {
            run = run.iter().rev().map(|leg| leg.reversed()).collect();
        }
        let line = network.path_of(&run);
        // Where no signal stands: on bridges and in tunnels.
        let bridges = network.bridges_in(&run).into_iter().map(|b| (b.from, b.to));
        let tunnels = network.tunnels_in(&run).into_iter().map(|t| (t.from, t.to));
        let closed: Vec<(f64, f64)> = bridges.chain(tunnels).collect();
        // What the line comes from and runs into: its ends, and the crossings between.
        let ends = [
            (run[0], usize::from(!run[0].forward)),
            (run[run.len() - 1], usize::from(run[run.len() - 1].forward)),
        ];
        let is_open = ends.map(|(leg, end)| {
            let node = network.segments[&leg.segment].nodes[end];
            network.nodes[&node].branches.len() == 1
        });
        // A little more than needed, or rounding leaves out the one behind the points. Without that
        // one a train that has left a platform blocks the way in for the next.
        let margins = ends.map(|(leg, end)| self.keeps_off(leg.segment, end) + 0.5);
        let mut crossings = Vec::new();
        let mut known = Vec::new();
        let mut start = 0.0;
        for leg in &run {
            let length = network.segments[&leg.segment].length();
            for diamond in &network.diamonds {
                for (id, along) in diamond.segments.iter().zip(diamond.along) {
                    if *id == leg.segment {
                        let along = if leg.forward { along } else { length - along };
                        crossings.push(start + along);
                    }
                }
            }
            start += length;
            if network.signal_after(*leg).is_some() {
                known.push(start);
            }
        }
        crossings.sort_by(f64::total_cmp);
        // From where to where signals stand, and whether something follows that must stay clear.
        let mut parts = Vec::new();
        let mut from = margins[0];
        for crossing in crossings {
            parts.push((from, crossing - CROSSES, true));
            from = crossing + CROSSES;
        }
        parts.push((from, line.length() - margins[1], !is_open[1]));
        let mut wanted = Vec::new();
        for (index, (from, to, closes)) in parts.into_iter().enumerate() {
            if to < from {
                continue;
            }
            let steps = ((to - from) / every).round().max(1.0) as usize;
            for step in 0..=steps {
                let along = from + (to - from) * step as f64 / steps as f64;
                let last = step == steps;
                if (last && !closes) || (step == 0 && index == 0 && is_open[0]) {
                    continue;
                }
                if step == 0 && to - from < 2.0 * SPARSE {
                    continue;
                }
                let kind = if last { SignalKind::Junction } else { kind };
                wanted.push((along, kind));
            }
        }
        let mut places: Vec<(DVec2, DVec2, SignalKind)> = Vec::new();
        for (along, kind) in wanted {
            let on = |part: &&(f64, f64)| part.0 - 6.0 < along && along < part.1 + 6.0;
            let along = closed.iter().find(on).map_or(along, |part| part.0 - 8.0);
            if along < margins[0] || known.iter().any(|at| (at - along).abs() < 0.6 * SPARSE) {
                continue;
            }
            known.push(along);
            let (at, way) = line.at(along);
            places.push((at, way, kind));
        }
        let mut placed = false;
        for (at, way, kind) in places {
            let Some(spot) = self.network().nearest(at, 1.0) else {
                continue;
            };
            let track = &self.network().segments[&spot.segment];
            let forward = track.path.at(spot.along).1.dot(way) > 0.0;
            if let Ok(place) = self.post_at(spot, forward) {
                placed |= self.post(place, forward, kind).is_ok();
            }
        }
        if placed {
            Ok(())
        } else {
            Err(Refusal::SignalHere)
        }
    }

    pub fn remove_signal(&mut self, post: Post) -> Result<(), Refusal> {
        let node = self.works.network.nodes.get_mut(&post.node);
        let slot = node.map(|node| &mut node.signals[usize::from(post.ahead)]);
        let signal = slot.and_then(Option::take).ok_or(Refusal::NoSignalHere)?;
        self.price -= signal.kind.price() * REFUND / 100;
        Ok(())
    }
}

/// Where a signal goes.
#[derive(Clone, Copy, Debug)]
enum Place {
    /// At a node that is there.
    Node(Post),
    /// Along a segment, which is cut.
    Track(Spot),
}
