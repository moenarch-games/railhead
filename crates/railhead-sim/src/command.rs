//! What a player can do: every action is one of these, applied to the simulation.

use glam::DVec2;
use serde::{Deserialize, Serialize};

use crate::cargo::Wagon;
use crate::geometry::{Path, turned};
use crate::survey::{
    Ends, MAX_GRADIENT, MIN_GRADIENT, Money, POUND, Refusal, Survey, survey, survey_level,
};
use crate::track::{Leg, Network, Node, NodeId, SegmentId, Spot, StationId, TrainId};
use crate::train::{MAX_WAGONS, Stop, price_of};
use crate::world::World;

/// The length of a platform's track.
pub const PLATFORM: f64 = 150.0;
/// What a station costs besides its track.
pub const STATION_PRICE: Money = 6_000 * POUND;
/// How long a passing loop is, how far it lies beside the line, and how long it takes to get there.
pub const LOOP_LENGTH: f64 = 330.0;
pub const LOOP_ASIDE: f64 = 14.0;
const LOOP_THROW: f64 = 110.0;
/// Track is not cut closer than this to its end; a cut there means the end itself.
const STUB: f64 = 24.0;
/// The steepest and the most curved track a platform stands on.
const PLATFORM_GRADIENT: f64 = 0.01;
const PLATFORM_RADIUS: f64 = 600.0;
/// The share of its price a track or a train is worth when it is given up, in percent.
const REFUND: Money = 40;

/// Where a stretch of track begins or ends.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Anchor {
    /// On open ground.
    Ground(DVec2),
    /// At the end of a track, or a junction.
    Node(NodeId),
    /// Somewhere along a track, which gets a junction there.
    Track(Spot),
}

/// Where a station goes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum StationSite {
    /// On open ground, its track along `heading` radians from east towards south.
    Ground { at: DVec2, heading: f64 },
    /// On track that is already there, around the spot.
    Track(Spot),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Command {
    LayTrack {
        from: Anchor,
        to: Anchor,
        /// The steepest gradient the surveyor may use.
        gradient: f64,
    },
    BuildStation(StationSite),
    /// A second track beside the line, around the spot; to its left or right.
    BuildLoop {
        at: Spot,
        left: bool,
    },
    Remove(SegmentId),
    BuyTrain {
        station: StationId,
        wagons: Vec<Wagon>,
    },
    SetRoute {
        train: TrainId,
        stops: Vec<Stop>,
    },
    SetRunning {
        train: TrainId,
        running: bool,
    },
    SellTrain(TrainId),
}

/// What a command would build and cost, worked out without doing it.
#[derive(Clone, Debug)]
pub struct Plan {
    /// The new track, if any.
    pub survey: Option<Survey>,
    pub price: Money,
}

/// A part of plain track, which may run over several segments.
struct Stretch {
    run: Vec<Leg>,
    from: f64,
    to: f64,
}

impl Stretch {
    fn path(&self, network: &Network) -> Path {
        network
            .path_of(&self.run)
            .split(self.to)
            .0
            .split(self.from)
            .1
    }

    /// The legs it touches.
    fn parts(&self, network: &Network) -> Vec<Leg> {
        let mut start = 0.0;
        self.run
            .iter()
            .filter(|leg| {
                let end = start + network.segments[&leg.segment].length();
                let touches = end > self.from + 1e-6 && start < self.to - 1e-6;
                start = end;
                touches
            })
            .copied()
            .collect()
    }

    /// Whether any bridge lies between `from` and `to` metres along the run.
    fn is_bridge_between(&self, network: &Network, from: f64, to: f64) -> bool {
        let steps = ((to - from) / 5.0).ceil().max(1.0) as usize;
        (0..=steps).any(|i| {
            let along = from + (to - from) * i as f64 / steps as f64;
            let spot = network.spot_in(&self.run, along);
            network.segments[&spot.segment].is_bridge(spot.along)
        })
    }

    fn steepest(&self, network: &Network) -> f64 {
        let steps = 15;
        let place = |i| self.from + (self.to - self.from) * f64::from(i) / f64::from(steps);
        (0..=steps)
            .map(|i| {
                let spot = network.spot_in(&self.run, place(i));
                network.segments[&spot.segment]
                    .profile
                    .gradient(spot.along)
                    .abs()
            })
            .fold(0.0, f64::max)
    }
}

impl World {
    /// Works out `command`: what it would build, or why it cannot be done.
    ///
    /// # Errors
    ///
    /// Why the command is refused.
    pub fn plan(&self, command: &Command) -> Result<Plan, Refusal> {
        if !self.outcome.is_playing() {
            return Err(Refusal::GameOver);
        }
        let plan = self.plan_freely(command)?;
        if plan.price > 0 && plan.price > self.cash {
            return Err(Refusal::TooExpensive {
                price: plan.price,
                cash: self.cash,
            });
        }
        Ok(plan)
    }

    fn plan_freely(&self, command: &Command) -> Result<Plan, Refusal> {
        let free = Plan {
            survey: None,
            price: 0,
        };
        match command {
            Command::LayTrack { from, to, gradient } => {
                let survey = self.survey_track(*from, *to, *gradient)?;
                Ok(Plan {
                    price: survey.price,
                    survey: Some(survey),
                })
            }
            Command::BuildStation(StationSite::Ground { at, heading }) => {
                let half = turned(DVec2::X, *heading) * (PLATFORM / 2.0);
                let path = Path::straight(*at - half, *at + half).ok_or(Refusal::TooShort)?;
                let survey = survey_level(&self.land, path)?;
                self.keep_clear(&survey.path, &[])?;
                Ok(Plan {
                    price: survey.price + STATION_PRICE,
                    survey: Some(survey),
                })
            }
            Command::BuildStation(StationSite::Track(spot)) => {
                let stretch = self.stretch(*spot, PLATFORM)?;
                let (from, to) = (stretch.from, stretch.to);
                if stretch.is_bridge_between(&self.network, from, to) {
                    return Err(Refusal::OnABridge);
                }
                let gradient = stretch.steepest(&self.network);
                if gradient > PLATFORM_GRADIENT {
                    return Err(Refusal::NotLevel { gradient });
                }
                if stretch.path(&self.network).tightest_radius() < PLATFORM_RADIUS {
                    return Err(Refusal::Curved);
                }
                Ok(Plan {
                    survey: None,
                    price: STATION_PRICE,
                })
            }
            Command::BuildLoop { at, left } => {
                let survey = self.survey_loop(*at, *left)?;
                Ok(Plan {
                    price: survey.price,
                    survey: Some(survey),
                })
            }
            Command::Remove(id) => {
                let segment = self.network.segments.get(id).ok_or(Refusal::NoTrackHere)?;
                if segment.holder.is_some() {
                    return Err(Refusal::TrainInTheWay);
                }
                Ok(Plan {
                    survey: None,
                    price: -segment.price * REFUND / 100,
                })
            }
            Command::BuyTrain { station, wagons } => {
                let station = self.stations.get(station).ok_or(Refusal::UnknownStation)?;
                if wagons.is_empty() {
                    return Err(Refusal::NoWagons);
                }
                if wagons.len() > MAX_WAGONS {
                    return Err(Refusal::TooManyWagons { most: MAX_WAGONS });
                }
                if self.network.segments[&station.segment].holder.is_some() {
                    return Err(Refusal::StationBusy);
                }
                Ok(Plan {
                    survey: None,
                    price: price_of(wagons),
                })
            }
            Command::SetRoute { train, stops } => {
                let train = self.trains.get(train).ok_or(Refusal::UnknownTrain)?;
                self.check_route(train, stops)?;
                Ok(free)
            }
            Command::SetRunning { train, .. } => {
                self.trains.get(train).ok_or(Refusal::UnknownTrain)?;
                Ok(free)
            }
            Command::SellTrain(id) => {
                let train = self.trains.get(id).ok_or(Refusal::UnknownTrain)?;
                if train.standing_at().is_none() {
                    return Err(Refusal::OnTheLine);
                }
                Ok(Plan {
                    survey: None,
                    price: -price_of(&train.wagons) * REFUND / 100,
                })
            }
        }
    }

    /// Applies `command`.
    ///
    /// # Errors
    ///
    /// Why it is refused; the state is then unchanged.
    pub fn apply(&mut self, command: &Command) -> Result<(), Refusal> {
        let plan = self.plan(command)?;
        match command {
            Command::LayTrack { from, to, .. } => {
                let survey = plan.survey.expect("laying track is surveyed");
                let length = survey.path.length();
                let [start, end] = [(from, 0.0), (to, length)].map(|(anchor, along)| {
                    let (at, direction) = survey.path.at(along);
                    match *anchor {
                        Anchor::Ground(_) => {
                            let height = survey.profile.height(along);
                            self.network.add_node(at, height, direction)
                        }
                        Anchor::Node(id) => id,
                        Anchor::Track(spot) => self.cut(self.follow(spot, at)),
                    }
                });
                self.network.add_segment(survey, [start, end]);
            }
            Command::BuildStation(site) => {
                let segment = match (site, plan.survey) {
                    (StationSite::Ground { .. }, Some(survey)) => self.lay(survey),
                    (StationSite::Track(spot), _) => {
                        let stretch = self.stretch(*spot, PLATFORM)?;
                        self.carve(&stretch)
                    }
                    _ => unreachable!("a station on the ground is surveyed"),
                };
                self.open_station(segment);
            }
            Command::BuildLoop { at, .. } => {
                let survey = plan.survey.expect("a loop is surveyed");
                let stretch = self.stretch(*at, LOOP_LENGTH)?;
                let line = self.carve(&stretch);
                let nodes = self.network.segments[&line].nodes;
                self.network.add_segment(survey, nodes);
            }
            Command::Remove(id) => self.remove_track(*id),
            Command::BuyTrain { station, wagons } => self.add_train(*station, wagons),
            Command::SetRoute { train, stops } => {
                let train = self.trains.get_mut(train).expect("checked");
                train.route = stops.clone();
                train.next = 0;
                train.asked = None;
                train.running = !stops.is_empty();
                if let Some(at) = train.standing_at() {
                    let here = stops.iter().position(|stop| stop.station == at);
                    train.next = here.map_or(0, |here| (here + 1) % stops.len());
                }
            }
            Command::SetRunning { train, running } => {
                let train = self.trains.get_mut(train).expect("checked");
                train.running = *running;
                train.asked = None;
            }
            Command::SellTrain(id) => {
                let train = self.trains.remove(id).expect("checked");
                for leg in train.trail {
                    let segment = self.network.segments.get_mut(&leg.segment);
                    segment.expect("known segment").holder = None;
                }
                self.network.epoch += 1;
            }
        }
        self.cash -= plan.price;
        self.books.last_mut().expect("a year is open").built += plan.price;
        Ok(())
    }

    /// Where track may leave or reach `node` when it goes along `towards`: the free side of a
    /// track's end, else the side that lies that way.
    fn side_of(node: &Node, towards: DVec2) -> Result<DVec2, Refusal> {
        let taken = |ahead| node.branches.iter().any(|branch| branch.ahead == ahead);
        let ahead = match (taken(true), taken(false)) {
            (true, false) => false,
            (false, true) => true,
            _ => towards.dot(node.direction) >= 0.0,
        };
        if !node.has_room(ahead) {
            return Err(Refusal::JunctionFull);
        }
        Ok(if ahead {
            node.direction
        } else {
            -node.direction
        })
    }

    /// The place, the direction out of it towards `towards`, and the height of an anchor.
    fn resolve(
        &self,
        anchor: Anchor,
        towards: DVec2,
    ) -> Result<(DVec2, Option<DVec2>, Option<f64>), Refusal> {
        match anchor {
            Anchor::Ground(at) => Ok((at, None, None)),
            Anchor::Node(id) => {
                let node = self.network.nodes.get(&id).ok_or(Refusal::NoTrackHere)?;
                let side = Self::side_of(node, towards - node.at)?;
                Ok((node.at, Some(side), Some(node.height)))
            }
            Anchor::Track(spot) => {
                let segment = self.network.segments.get(&spot.segment);
                let segment = segment.ok_or(Refusal::NoTrackHere)?;
                if segment.station.is_some() {
                    return Err(Refusal::StationHere);
                }
                if spot.along < STUB || spot.along > segment.length() - STUB {
                    return Err(Refusal::NoRoom { needed: 2.0 * STUB });
                }
                if segment.is_bridge(spot.along) {
                    return Err(Refusal::OnABridge);
                }
                let (at, direction) = segment.path.at(spot.along);
                let side = if (towards - at).dot(direction) >= 0.0 {
                    direction
                } else {
                    -direction
                };
                Ok((at, Some(side), Some(segment.profile.height(spot.along))))
            }
        }
    }

    fn anchor_place(&self, anchor: Anchor) -> Option<DVec2> {
        match anchor {
            Anchor::Ground(at) => Some(at),
            Anchor::Node(id) => self.network.nodes.get(&id).map(|node| node.at),
            Anchor::Track(spot) => {
                let segment = self.network.segments.get(&spot.segment)?;
                Some(segment.path.at(spot.along).0)
            }
        }
    }

    fn survey_track(&self, from: Anchor, to: Anchor, gradient: f64) -> Result<Survey, Refusal> {
        let end = self.anchor_place(to).ok_or(Refusal::NoTrackHere)?;
        let (start, leave, start_height) = self.resolve(from, end)?;
        let (end, arrive, end_height) = self.resolve(to, start)?;
        if start.distance(end) < 1.0 {
            return Err(Refusal::TooShort);
        }
        let path =
            Path::between(start, leave, end, arrive.map(|out| -out)).ok_or(Refusal::TurnsBack)?;
        let shared: Vec<DVec2> = [(from, start), (to, end)]
            .into_iter()
            .filter(|(anchor, _)| !matches!(anchor, Anchor::Ground(_)))
            .map(|(_, at)| at)
            .collect();
        let ends = Ends {
            start: start_height,
            end: end_height,
        };
        let survey = survey(
            &self.land,
            path,
            gradient.clamp(MIN_GRADIENT, MAX_GRADIENT),
            ends,
        )?;
        self.keep_clear(&survey.path, &shared)?;
        Ok(survey)
    }

    fn survey_loop(&self, at: Spot, left: bool) -> Result<Survey, Refusal> {
        let Stretch { run, from, to } = self.stretch(at, LOOP_LENGTH)?;
        let line = self.network.path_of(&run);
        let aside = if left { -LOOP_ASIDE } else { LOOP_ASIDE };
        let path = line
            .beside(from, to, aside, LOOP_THROW)
            .ok_or(Refusal::Curved)?;
        let height = |along| self.network.height(self.network.spot_in(&run, along));
        let ends = Ends {
            start: Some(height(from)),
            end: Some(height(to)),
        };
        let survey = survey(&self.land, path, MAX_GRADIENT, ends)?;
        self.keep_clear(&survey.path, &[line.at(from).0, line.at(to).0])?;
        Ok(survey)
    }

    /// Whether nothing stands in the way of `path`, which joins other track at `shared`.
    fn keep_clear(&self, path: &Path, shared: &[DVec2]) -> Result<(), Refusal> {
        let steps = (path.length() / 8.0).ceil() as usize;
        for i in 0..=steps {
            let at = path.at(path.length() * i as f64 / steps as f64).0;
            if let Some(site) = self.sites.iter().find(|site| site.blocks(at)) {
                return Err(Refusal::BuildingInTheWay(site.name.clone()));
            }
        }
        if self.network.is_clear(path, shared) {
            Ok(())
        } else {
            Err(Refusal::TrackInTheWay)
        }
    }

    /// `needed` metres of plain track around the spot, shifted where a junction or an end is near.
    fn stretch(&self, spot: Spot, needed: f64) -> Result<Stretch, Refusal> {
        let segment = self
            .network
            .segments
            .get(&spot.segment)
            .ok_or(Refusal::NoTrackHere)?;
        if segment.station.is_some() {
            return Err(Refusal::StationHere);
        }
        let run = self.network.run(spot.segment, needed + STUB);
        let length_of = |leg: &Leg| self.network.segments[&leg.segment].length();
        let length: f64 = run.iter().map(length_of).sum();
        if length < needed {
            return Err(Refusal::NoRoom { needed });
        }
        let here: f64 = run
            .iter()
            .take_while(|leg| leg.segment != spot.segment)
            .map(length_of)
            .sum::<f64>()
            + spot.along;
        let mut from = (here - needed / 2.0).clamp(0.0, length - needed);
        // No stubs too short to build on.
        if from < STUB {
            from = 0.0;
        } else if length - needed - from < STUB {
            from = length - needed;
        }
        let stretch = Stretch {
            run,
            from,
            to: from + needed,
        };
        let parts = stretch.parts(&self.network);
        let held = |leg: &Leg| self.network.segments[&leg.segment].holder.is_some();
        if parts.len() > 1 && parts.iter().any(held) {
            return Err(Refusal::TrainInTheWay);
        }
        // It is cut out at both ends, and nothing is cut on a bridge.
        if [stretch.from, stretch.to]
            .into_iter()
            .any(|end| stretch.is_bridge_between(&self.network, end, end))
        {
            return Err(Refusal::OnABridge);
        }
        Ok(stretch)
    }

    /// Makes one segment of the stretch, cut out of the track around it.
    fn carve(&mut self, stretch: &Stretch) -> SegmentId {
        let line = self.network.path_of(&stretch.run);
        let [from, to] = [stretch.from, stretch.to].map(|along| line.at(along).0);
        let middle = line.at(0.5 * (stretch.from + stretch.to)).0;
        for (along, at) in [(stretch.from, from), (stretch.to, to)] {
            let spot = self.network.spot_in(&stretch.run, along);
            // The first cut may have moved the second place to a segment of its own.
            self.cut(self.follow(spot, at));
        }
        let inside = self
            .network
            .nearest(middle, 1.0)
            .expect("the stretch has a middle")
            .segment;
        let legs: Vec<Leg> = self
            .network
            .run(inside, stretch.to - stretch.from)
            .into_iter()
            .filter(|leg| {
                let track = &self.network.segments[&leg.segment];
                let along = line.nearest(track.path.at(0.5 * track.length()).0).0;
                along > stretch.from && along < stretch.to
            })
            .collect();
        self.network.merge(&legs)
    }

    /// Finds `at` again on what `spot`'s segment has become since the spot was named.
    fn follow(&self, spot: Spot, at: DVec2) -> Spot {
        self.network.nearest(at, 1.0).unwrap_or(spot)
    }

    /// Makes a node at the spot and returns it; at either end of the segment that is the node
    /// already there.
    fn cut(&mut self, spot: Spot) -> NodeId {
        let segment = &self.network.segments[&spot.segment];
        if spot.along < 1e-6 {
            return segment.nodes[0];
        }
        if spot.along > segment.length() - 1e-6 {
            return segment.nodes[1];
        }
        let (node, rest) = self.network.split(spot);
        for train in self.trains.values_mut() {
            train.follow_split(spot.segment, rest);
        }
        node
    }

    fn lay(&mut self, survey: Survey) -> SegmentId {
        let length = survey.path.length();
        let nodes = [0.0, length].map(|along| {
            let (at, direction) = survey.path.at(along);
            self.network
                .add_node(at, survey.profile.height(along), direction)
        });
        self.network.add_segment(survey, nodes)
    }
}
