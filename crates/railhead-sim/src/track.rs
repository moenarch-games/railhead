//! The railway as a graph: nodes joined by segments.
//!
//! Every node has one tangent. Track leaves it either forward along the tangent or backward, and
//! a train passing the node goes from one side to the other, so a node with two tracks on a side
//! is a junction. A segment is also the block that one train holds at a time.

use std::collections::BTreeMap;

use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

use crate::bridge::Bridge;
use crate::geometry::Path;
use crate::hash::Hasher;
use crate::survey::{Money, Profile, Survey, rails};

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
const FANNING: f64 = 135.0;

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
}

impl Node {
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
    /// The nodes at its start and its end.
    pub nodes: [NodeId; 2],
    /// What it cost, for the refund.
    pub price: Money,
    /// The train that holds it.
    pub holder: Option<TrainId>,
    /// The station whose platform it is.
    pub station: Option<StationId>,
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

/// The whole railway.
#[derive(Clone, Debug, Default)]
pub struct Network {
    pub nodes: BTreeMap<NodeId, Node>,
    pub segments: BTreeMap<SegmentId, Segment>,
    next: u32,
    /// Counts every change of the graph or of what is held, so a train that could not go on
    /// knows when to ask again.
    pub epoch: u64,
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
            },
        );
        id
    }

    /// Lays what was surveyed between two nodes.
    pub(crate) fn add_segment(&mut self, survey: Survey, nodes: [NodeId; 2]) -> SegmentId {
        let Survey {
            path,
            profile,
            price,
            bridges,
            ..
        } = survey;
        self.join(path, profile, bridges, nodes, price)
    }

    fn join(
        &mut self,
        path: Path,
        profile: Profile,
        bridges: Vec<Bridge>,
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
                nodes,
                price,
                holder: None,
                station: None,
            },
        );
        id
    }

    pub(crate) fn remove(&mut self, id: SegmentId) -> Option<Segment> {
        let segment = self.segments.remove(&id)?;
        self.epoch += 1;
        for node in segment.nodes {
            let branches = &mut self.nodes.get_mut(&node).expect("known node").branches;
            branches.retain(|branch| branch.leg.segment != id);
            if branches.is_empty() {
                self.nodes.remove(&node);
            }
        }
        Some(segment)
    }

    /// Cuts the segment in two at `along`, which no bridge holds. It keeps its ID up to the cut; the new node and the
    /// rest are returned.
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
            nodes: segment.nodes,
            price: after_price,
            holder: segment.holder,
            station: None,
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
        (node, rest)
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
    /// no junction, end or station between them, for up to `reach` metres to either side.
    #[must_use]
    pub fn run(&self, segment: SegmentId, reach: f64) -> Vec<Leg> {
        let follow = |mut leg: Leg| {
            let mut legs: Vec<Leg> = Vec::new();
            let mut gone = 0.0;
            while gone < reach {
                let end = self.segments[&leg.segment].nodes[usize::from(leg.forward)];
                let mut onward = self.onward(leg);
                let (Some(next), 2) = (onward.next(), self.nodes[&end].branches.len()) else {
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
        let merged = self.join(path, profile, bridges, nodes, price);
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

    /// Whether `path` keeps clear of all other track, except where it leaves the places in
    /// `shared`, which lie on both.
    #[must_use]
    pub fn is_clear(&self, path: &Path, shared: &[DVec2]) -> bool {
        // Beside a shared place track may fan out, but not lie on top of other track.
        let joined = |at: DVec2| shared.iter().any(|place| place.distance(at) < 1.0);
        let apart = [0.0, 0.5, 1.0].into_iter().all(|share| {
            let at = path.at(path.length() * share).0;
            joined(at) || self.nearest(at, 0.5 * CLEARANCE).is_none()
        });
        if !apart {
            return false;
        }
        let steps = (path.length() / 6.0).ceil() as usize;
        let points: Vec<DVec2> = (0..=steps)
            .map(|i| path.at(path.length() * i as f64 / steps as f64).0)
            .collect();
        self.segments.values().all(|segment| {
            let count = (segment.length() / 6.0).ceil() as usize;
            let mut spots = (0..=count).map(|i| {
                segment
                    .path
                    .at(segment.length() * i as f64 / count as f64)
                    .0
            });
            spots.all(|other| {
                points.iter().all(|point| {
                    point.distance_squared(other) >= CLEARANCE * CLEARANCE
                        || shared.iter().any(|at| {
                            at.distance_squared(other) < FANNING * FANNING
                                && at.distance_squared(*point) < FANNING * FANNING
                        })
                })
            })
        })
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
            hasher.word(segment.holder.map_or(0, |train| u64::from(train.0)));
            hasher.word(segment.station.map_or(0, |station| u64::from(station.0)));
        }
    }
}
