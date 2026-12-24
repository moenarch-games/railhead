//! The railway as a graph: nodes joined by segments.
//!
//! Every node has one tangent. Track leaves it either forward along the tangent or backward, and
//! a train passing the node goes from one side to the other, so a node with two tracks on a side
//! is a junction. A segment is held by one train at a time; signals join segments to blocks
//! ([`crate::signal`]).

use std::collections::BTreeMap;

use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

use crate::bridge::Bridge;
use crate::geometry::Path;
use crate::hash::Hasher;
use crate::signal::{Blocks, Signal};
use crate::survey::{Money, Profile, Survey, rails};
use crate::tunnel::Tunnel;

macro_rules! id {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub struct $name(pub u32);
    };
}

id!(NodeId);
id!(SegmentId);
id!(StationId);
id!(TrainId);

/// How many tracks may leave a node on one side.
const MAX_BRANCHES: usize = 2;
/// How close the middles of two tracks may come.
pub const CLEARANCE: f64 = 9.0;
/// How far from a shared node two tracks may run closer than that.
pub(crate) const FANNING: f64 = 135.0;

/// A segment travelled in one direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Leg {
    pub segment: SegmentId,
    /// From the segment's start to its end.
    pub forward: bool,
}

impl Leg {
    #[must_use]
    pub fn reversed(self) -> Self {
        Self {
            forward: !self.forward,
            ..self
        }
    }
}

/// One track's hold on a node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Branch {
    /// The leg that leaves the node along the track.
    pub leg: Leg,
    /// Whether it leaves along the node's direction, or against it.
    pub ahead: bool,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub at: DVec2,
    pub height: f64,
    pub direction: DVec2,
    pub branches: Vec<Branch>,
    /// The signals here: for trains that go against its direction, and for those along it.
    pub signals: [Option<Signal>; 2],
}

impl Node {
    #[must_use]
    pub fn has_signal(&self) -> bool {
        self.signals.iter().any(Option::is_some)
    }

    /// Whether one track comes and one leaves: no end and no junction.
    #[must_use]
    pub fn is_plain(&self) -> bool {
        matches!(&self.branches[..], [a, b] if a.ahead != b.ahead)
    }

    /// The direction out of it on one side.
    #[must_use]
    pub fn out(&self, ahead: bool) -> DVec2 {
        if ahead {
            self.direction
        } else {
            -self.direction
        }
    }

    #[must_use]
    pub fn has_room(&self, ahead: bool) -> bool {
        self.branches
            .iter()
            .filter(|branch| branch.ahead == ahead)
            .count()
            < MAX_BRANCHES
    }
}

#[derive(Clone, Debug)]
pub struct Segment {
    pub path: Path,
    pub profile: Profile,
    pub bridges: Vec<Bridge>,
    pub tunnels: Vec<Tunnel>,
    /// The nodes at its start and its end.
    pub nodes: [NodeId; 2],
    /// What it cost, for the refund.
    pub price: Money,
    /// The train that holds it.
    pub holder: Option<TrainId>,
    /// The station whose platform it is.
    pub station: Option<StationId>,
    /// The way trains run on it where it is one track of two: from its start to its end, or back.
    pub running: Option<bool>,
}

impl Segment {
    #[must_use]
    pub fn length(&self) -> f64 {
        self.path.length()
    }

    /// Whether the place `along` metres in is on a bridge.
    #[must_use]
    pub fn is_bridge(&self, along: f64) -> bool {
        self.bridges.iter().any(|bridge| bridge.holds(along))
    }

    /// Whether the place `along` metres in is in a tunnel.
    #[must_use]
    pub fn is_tunnel(&self, along: f64) -> bool {
        self.tunnels.iter().any(|tunnel| tunnel.holds(along))
    }

    /// The rails' place, x east, y up, z south, and the direction travelled, `along` metres in.
    #[must_use]
    pub fn rails(&self, along: f64) -> (DVec3, DVec3) {
        rails(&self.path, &self.profile, along)
    }
}

/// A place on the railway.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    pub segment: SegmentId,
    pub along: f64,
}

/// Where two tracks cross on the level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Diamond {
    pub at: DVec2,
    pub height: f64,
    pub segments: [SegmentId; 2],
    /// How far along each segment.
    pub along: [f64; 2],
}

/// The whole railway.
#[derive(Clone, Debug, Default)]
pub struct Network {
    pub nodes: BTreeMap<NodeId, Node>,
    pub segments: BTreeMap<SegmentId, Segment>,
    pub diamonds: Vec<Diamond>,
    /// What the signals make of it, as of the last change.
    pub blocks: Blocks,
    next: u32,
    /// The number the last signal was given.
    pub(crate) numbered: u32,
    /// Counts every change of the graph or of what is held, so a train that could not go on
    /// knows when to ask again.
    pub epoch: u64,
    /// Raised whenever something is built or taken up.
    pub shape: u64,
}

impl Network {
    fn fresh(&mut self) -> u32 {
        self.next += 1;
        self.epoch += 1;
        self.next
    }

    pub(crate) fn add_node(&mut self, at: DVec2, height: f64, direction: DVec2) -> NodeId {
        let id = NodeId(self.fresh());
        self.nodes.insert(
            id,
            Node {
                at,
                height,
                direction,
                branches: Vec::new(),
                signals: [None; 2],
            },
        );
        id
    }

    /// Finds the blocks anew after track or signals have changed.
    pub(crate) fn settle(&mut self) {
        self.shape += 1;
        self.epoch += 1;
        self.blocks = Blocks::derive(self);
    }

    /// Lays what was surveyed between two nodes.
    pub(crate) fn add_segment(&mut self, survey: Survey, nodes: [NodeId; 2]) -> SegmentId {
        let Survey {
            path,
            profile,
            price,
            bridges,
            tunnels,
            ..
        } = survey;
        self.join(path, profile, (bridges, tunnels), nodes, price)
    }

    fn join(
        &mut self,
        path: Path,
        profile: Profile,
        (bridges, tunnels): (Vec<Bridge>, Vec<Tunnel>),
        nodes: [NodeId; 2],
        price: Money,
    ) -> SegmentId {
        let id = SegmentId(self.fresh());
        let (_, leave) = path.at(0.0);
        let (_, arrive) = path.at(path.length());
        for (node, out, forward) in [(nodes[0], leave, true), (nodes[1], -arrive, false)] {
            let node = self
                .nodes
                .get_mut(&node)
                .expect("a segment joins known nodes");
            let ahead = out.dot(node.direction) > 0.0;
            node.branches.push(Branch {
                leg: Leg {
                    segment: id,
                    forward,
                },
                ahead,
            });
        }
        self.segments.insert(
            id,
            Segment {
                path,
                profile,
                bridges,
                tunnels,
                nodes,
                price,
                holder: None,
                station: None,
                running: None,
            },
        );
        id
    }

    pub(crate) fn remove(&mut self, id: SegmentId) -> Option<Segment> {
        let segment = self.segments.remove(&id)?;
        self.epoch += 1;
        for node in segment.nodes {
            if !self.nodes.contains_key(&node) {
                continue;
            }
            let branches = &mut self.nodes.get_mut(&node).expect("known node").branches;
            branches.retain(|branch| branch.leg.segment != id);
            if branches.is_empty() {
                self.nodes.remove(&node);
            } else {
                // A signal does not outlive the plain track it stood at.
                let node = self.nodes.get_mut(&node).expect("known node");
                if !node.is_plain() {
                    node.signals = [None; 2];
                }
            }
        }
        self.diamonds
            .retain(|diamond| !diamond.segments.contains(&id));
        Some(segment)
    }

    /// Cuts the segment in two at `along`, which neither a bridge nor a tunnel holds. It keeps its ID
    /// up to the cut; the new node and the rest are returned.
    pub(crate) fn split(&mut self, spot: Spot) -> (NodeId, SegmentId) {
        let rest = SegmentId(self.fresh());
        let segment = self
            .segments
            .get_mut(&spot.segment)
            .expect("splitting known track");
        let length = segment.length();
        let (at, direction) = segment.path.at(spot.along);
        let height = segment.profile.height(spot.along);
        let (before, after) = segment.path.split(spot.along);
        let after_price = (segment.price as f64 * (length - spot.along) / length) as Money;
        let second = Segment {
            path: after,
            profile: segment.profile.part(spot.along, length),
            bridges: segment
                .bridges
                .extract_if(.., |bridge| bridge.from >= spot.along - 1e-6)
                .map(|bridge| bridge.shifted(-spot.along))
                .collect(),
            tunnels: segment
                .tunnels
                .extract_if(.., |tunnel| tunnel.from >= spot.along - 1e-6)
                .map(|tunnel| tunnel.mapped(|at| at - spot.along))
                .collect(),
            nodes: segment.nodes,
            price: after_price,
            holder: segment.holder,
            station: None,
            running: segment.running,
        };
        segment.path = before;
        segment.profile = segment.profile.part(0.0, spot.along);
        segment.price -= after_price;
        let far = segment.nodes[1];
        let node = self.add_node(at, height, direction);
        let first = self.segments.get_mut(&spot.segment).expect("known segment");
        first.nodes[1] = node;
        self.segments.insert(
            rest,
            Segment {
                nodes: [node, far],
                ..second
            },
        );
        self.nodes.get_mut(&node).expect("just made").branches = vec![
            Branch {
                leg: Leg {
                    segment: spot.segment,
                    forward: false,
                },
                ahead: false,
            },
            Branch {
                leg: Leg {
                    segment: rest,
                    forward: true,
                },
                ahead: true,
            },
        ];
        for branch in &mut self.nodes.get_mut(&far).expect("known node").branches {
            if branch.leg
                == (Leg {
                    segment: spot.segment,
                    forward: false,
                })
            {
                branch.leg.segment = rest;
            }
        }
        for diamond in &mut self.diamonds {
            for (id, along) in diamond.segments.iter_mut().zip(&mut diamond.along) {
                if *id == spot.segment && *along > spot.along {
                    (*id, *along) = (rest, *along - spot.along);
                }
            }
        }
        (node, rest)
    }

    /// The tracks that cross `segment` on the level.
    pub fn crossed(&self, segment: SegmentId) -> impl Iterator<Item = SegmentId> + '_ {
        self.diamonds.iter().filter_map(move |diamond| {
            let place = diamond.segments.iter().position(|id| *id == segment)?;
            Some(diamond.segments[1 - place])
        })
    }

    /// How near the closest level crossing is to a place along `segment`.
    #[must_use]
    pub fn to_diamond(&self, spot: Spot) -> f64 {
        let here = self
            .diamonds
            .iter()
            .flat_map(|diamond| diamond.segments.iter().zip(&diamond.along));
        here.filter(|(id, _)| **id == spot.segment)
            .map(|(_, along)| (along - spot.along).abs())
            .fold(f64::INFINITY, f64::min)
    }

    /// The legs a train may take after `leg`.
    pub fn onward(&self, leg: Leg) -> impl Iterator<Item = Leg> + '_ {
        let node = &self.nodes[&self.segments[&leg.segment].nodes[usize::from(leg.forward)]];
        let arriving = node
            .branches
            .iter()
            .find(|branch| branch.leg == leg.reversed())
            .map(|branch| branch.ahead);
        node.branches
            .iter()
            .filter(move |branch| arriving.is_some_and(|side| branch.ahead != side))
            .map(|branch| branch.leg)
    }

    /// The plain track through `segment`: the legs, in its direction, that follow each other with
    /// no junction, signal, end or station between them, for up to `reach` metres to either side.
    #[must_use]
    pub fn run(&self, segment: SegmentId, reach: f64) -> Vec<Leg> {
        self.plain_track(segment, reach, false)
    }

    /// As [`Network::run`], but on past signals if `past_signals`.
    #[must_use]
    pub fn plain_track(&self, segment: SegmentId, reach: f64, past_signals: bool) -> Vec<Leg> {
        let follow = |mut leg: Leg| {
            let mut legs: Vec<Leg> = Vec::new();
            let mut gone = 0.0;
            while gone < reach {
                let end = self.segments[&leg.segment].nodes[usize::from(leg.forward)];
                let mut onward = self.onward(leg);
                let node = &self.nodes[&end];
                let (Some(next), 2, false) = (
                    onward.next(),
                    node.branches.len(),
                    node.has_signal() && !past_signals,
                ) else {
                    break;
                };
                let track = &self.segments[&next.segment];
                if track.station.is_some()
                    || next.segment == segment
                    || legs.iter().any(|leg| leg.segment == next.segment)
                {
                    break;
                }
                gone += track.length();
                legs.push(next);
                leg = next;
            }
            legs
        };
        let here = Leg {
            segment,
            forward: true,
        };
        let ahead = follow(here);
        let mut run: Vec<Leg> = follow(here.reversed())
            .into_iter()
            .map(Leg::reversed)
            .collect();
        run.retain(|leg| ahead.iter().all(|other| other.segment != leg.segment));
        run.reverse();
        run.push(here);
        run.extend(ahead);
        run
    }

    /// The way along `legs`.
    #[must_use]
    pub fn path_of(&self, legs: &[Leg]) -> Path {
        Path::joined(legs.iter().map(|leg| {
            let path = &self.segments[&leg.segment].path;
            if leg.forward {
                path.clone()
            } else {
                path.reversed()
            }
        }))
    }

    /// The place `along` metres into `legs`.
    #[must_use]
    pub fn spot_in(&self, legs: &[Leg], along: f64) -> Spot {
        let mut rest = along.max(0.0);
        for (index, leg) in legs.iter().enumerate() {
            let length = self.segments[&leg.segment].length();
            if rest <= length || index + 1 == legs.len() {
                let rest = rest.min(length);
                let along = if leg.forward { rest } else { length - rest };
                return Spot {
                    segment: leg.segment,
                    along,
                };
            }
            rest -= length;
        }
        unreachable!("a run has a leg")
    }

    /// The bridges along `legs`.
    #[must_use]
    pub fn bridges_in(&self, legs: &[Leg]) -> Vec<Bridge> {
        let mut bridges = Vec::new();
        let mut start = 0.0;
        for leg in legs {
            let segment = &self.segments[&leg.segment];
            let length = segment.length();
            let mut here: Vec<Bridge> = segment
                .bridges
                .iter()
                .map(|bridge| {
                    if leg.forward {
                        bridge.shifted(start)
                    } else {
                        bridge.reversed(length).shifted(start)
                    }
                })
                .collect();
            if !leg.forward {
                here.reverse();
            }
            bridges.append(&mut here);
            start += length;
        }
        bridges
    }

    /// The tunnels along `legs`.
    #[must_use]
    pub fn tunnels_in(&self, legs: &[Leg]) -> Vec<Tunnel> {
        let mut tunnels = Vec::new();
        let mut start = 0.0;
        for leg in legs {
            let segment = &self.segments[&leg.segment];
            let length = segment.length();
            for tunnel in &segment.tunnels {
                tunnels.push(if leg.forward {
                    tunnel.mapped(|at| start + at)
                } else {
                    let mut turned = tunnel.mapped(|at| start + length - at);
                    std::mem::swap(&mut turned.from, &mut turned.to);
                    turned.shafts.reverse();
                    turned
                });
            }
            start += length;
        }
        tunnels.sort_by(|a, b| a.from.total_cmp(&b.from));
        tunnels
    }

    /// The height of the rails at the spot.
    #[must_use]
    pub fn height(&self, spot: Spot) -> f64 {
        self.segments[&spot.segment].profile.height(spot.along)
    }

    /// Makes one segment of `legs`, which follow each other and are not held.
    pub(crate) fn merge(&mut self, legs: &[Leg]) -> SegmentId {
        if let [leg] = legs {
            return leg.segment;
        }
        let path = self.path_of(legs);
        let profile = Profile::sampled(path.length(), |along| {
            self.height(self.spot_in(legs, along))
        });
        let price = legs
            .iter()
            .map(|leg| self.segments[&leg.segment].price)
            .sum();
        let end =
            |leg: &Leg, last| self.segments[&leg.segment].nodes[usize::from(leg.forward == last)];
        let nodes = [end(&legs[0], false), end(&legs[legs.len() - 1], true)];
        let carried = (self.bridges_in(legs), self.tunnels_in(legs));
        let mut start = 0.0;
        let mut crossed = Vec::new();
        for leg in legs {
            let length = self.segments[&leg.segment].length();
            for (index, diamond) in self.diamonds.iter().enumerate() {
                for (side, id) in diamond.segments.iter().enumerate() {
                    if *id == leg.segment {
                        let along = diamond.along[side];
                        let along = if leg.forward { along } else { length - along };
                        crossed.push((index, side, start + along));
                    }
                }
            }
            start += length;
        }
        let running = self.segments[&legs[0].segment]
            .running
            .map(|way| way == legs[0].forward);
        let merged = self.join(path, profile, carried, nodes, price);
        self.segments.get_mut(&merged).expect("just joined").running = running;
        for (index, side, along) in crossed {
            self.diamonds[index].segments[side] = merged;
            self.diamonds[index].along[side] = along;
        }
        for leg in legs {
            self.remove(leg.segment);
        }
        merged
    }

    /// The nearest place on any track within `reach` metres of `point`.
    #[must_use]
    pub fn nearest(&self, point: DVec2, reach: f64) -> Option<Spot> {
        self.segments
            .iter()
            .filter(|(_, segment)| {
                segment.path.at(0.0).0.distance(point) < segment.length() + reach
            })
            .map(|(id, segment)| (*id, segment.path.nearest(point)))
            .filter(|(_, (_, off))| *off <= reach)
            .min_by(|a, b| a.1.1.total_cmp(&b.1.1))
            .map(|(segment, (along, _))| Spot { segment, along })
    }

    /// The nearest node within `reach` metres of `point`.
    #[must_use]
    pub fn nearest_node(&self, point: DVec2, reach: f64) -> Option<NodeId> {
        self.nodes
            .iter()
            .map(|(id, node)| (*id, node.at.distance(point)))
            .filter(|(_, off)| *off <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }

    pub(crate) fn digest(&self, hasher: &mut Hasher) {
        hasher.word(u64::from(self.next));
        for (id, node) in &self.nodes {
            hasher.word(u64::from(id.0));
            for value in [
                node.at.x,
                node.at.y,
                node.height,
                node.direction.x,
                node.direction.y,
            ] {
                hasher.real(value);
            }
        }
        for (id, segment) in &self.segments {
            hasher.word(u64::from(id.0));
            hasher.real(segment.length());
            hasher.word(u64::from(segment.nodes[0].0) << 32 | u64::from(segment.nodes[1].0));
            hasher.word(segment.price as u64);
            for bridge in &segment.bridges {
                hasher.real(bridge.from);
                hasher.real(bridge.to);
                hasher.word(bridge.spans.len() as u64);
            }
            for tunnel in &segment.tunnels {
                hasher.real(tunnel.from);
                hasher.real(tunnel.to);
                hasher.word(tunnel.shafts.len() as u64);
            }
            hasher.word(segment.holder.map_or(0, |train| u64::from(train.0)));
            hasher.word(segment.station.map_or(0, |station| u64::from(station.0)));
            hasher.word(segment.running.map_or(2, u64::from));
        }
        for (post, signal) in self.signals() {
            hasher.word(u64::from(post.node.0) << 1 | u64::from(post.ahead));
            hasher.word(u64::from(signal.number) << 8 | signal.kind as u64);
        }
        for diamond in &self.diamonds {
            hasher.real(diamond.at.x);
            hasher.real(diamond.at.y);
            for (id, along) in diamond.segments.iter().zip(diamond.along) {
                hasher.word(u64::from(id.0));
                hasher.real(along);
            }
        }
    }
}
