//! Building worked out on a copy of the railway: a [`Draft`] is changed step by step, and what it
//! has become is a plan that can be shown, priced, thrown away or taken over by the world.

use glam::DVec2;

use crate::command::{
    Anchor, Course, LOOP_ASIDE, LOOP_LENGTH, PLATFORM, STATION_PRICE, StationSite,
};
use crate::crossing::{APART, Crossing};
use crate::geometry::{Path, turned};
use crate::signal::Post;
use crate::survey::{
    Ends, MAX_EARTH, MAX_GRADIENT, MIN_GRADIENT, Money, POUND, Pin, Refusal, Survey, survey_across,
    survey_level,
};
use crate::terrain::Terrain;
use crate::track::{Leg, Network, Node, NodeId, SegmentId, Spot, StationId};
use crate::tunnel::Through;
use crate::world::{Platform, World};

/// How far along the line a shaft may be moved out of the way.
const SHAFT_MOVES: [f64; 4] = [14.0, 28.0, 42.0, 60.0];

/// How long a loop's track takes to get from the line to where it runs beside it.
const LOOP_THROW: f64 = 110.0;
/// Track is not cut closer than this to its end; a cut there means the end itself.
pub const STUB: f64 = 24.0;
/// The steepest and the most curved track a platform stands on.
const PLATFORM_GRADIENT: f64 = 0.01;
const PLATFORM_RADIUS: f64 = 600.0;
/// The gradient a passing loop may have even where the track beside it is gentler.
const GENTLE_LOOP: f64 = 0.015;
/// What a second platform costs.
pub const PLATFORM_PRICE: Money = 3_500 * POUND;
/// The share of its price a track, a signal or a train is worth when it is given up, in percent.
pub const REFUND: Money = 40;

/// The railway as it would be.
#[derive(Clone, Debug)]
pub struct Works {
    pub network: Network,
    /// The segments that were cut, in order, and the ID the rest of each got.
    pub(crate) cuts: Vec<(SegmentId, SegmentId)>,
    /// The platforms of a new station.
    pub(crate) opened: Vec<Platform>,
    /// Platforms that stations gain.
    pub(crate) platforms: Vec<(StationId, Platform)>,
    /// Platforms that change to the other side of their track, given by the side.
    pub(crate) turned: Vec<(SegmentId, bool)>,
    /// Track that makes way.
    pub removed: Vec<SegmentId>,
    /// The signals placed.
    pub posts: Vec<Post>,
}

/// Where new track begins or ends.
#[derive(Clone, Copy, Debug)]
pub(crate) enum End {
    /// On open ground.
    Open,
    Node(NodeId),
    /// On track that is there, which is cut.
    On(DVec2),
}

pub(crate) struct Draft<'a> {
    pub land: &'a Terrain,
    pub world: &'a World,
    pub works: Works,
    pub surveys: Vec<Survey>,
    pub price: Money,
    /// Track a train holds that has to be clear before the works begin.
    pub clear: Vec<SegmentId>,
}

/// A part of plain track, which may run over several segments.
pub(crate) struct Stretch {
    pub run: Vec<Leg>,
    pub from: f64,
    pub to: f64,
}

impl Stretch {
    fn path(&self, network: &Network) -> Path {
        let run = network.path_of(&self.run);
        run.split(self.to).0.split(self.from).1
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

    /// What `test` finds at places from `from` to `to` metres along the run.
    fn is_any(
        &self,
        network: &Network,
        (from, to): (f64, f64),
        test: impl Fn(&Network, Spot) -> bool,
    ) -> bool {
        let steps = ((to - from) / 5.0).ceil().max(1.0) as usize;
        (0..=steps).any(|i| {
            let along = from + (to - from) * i as f64 / steps as f64;
            test(network, network.spot_in(&self.run, along))
        })
    }

    fn steepest(&self, network: &Network) -> f64 {
        let steps = 15;
        let place = |i| self.from + (self.to - self.from) * f64::from(i) / f64::from(steps);
        (0..=steps)
            .map(|i| {
                let spot = network.spot_in(&self.run, place(i));
                let profile = &network.segments[&spot.segment].profile;
                profile.gradient(spot.along).abs()
            })
            .fold(0.0, f64::max)
    }
}

pub(crate) fn is_bridge(network: &Network, spot: Spot) -> bool {
    network.segments[&spot.segment].is_bridge(spot.along)
}

pub(crate) fn is_tunnel(network: &Network, spot: Spot) -> bool {
    network.segments[&spot.segment].is_tunnel(spot.along)
}

impl<'a> Draft<'a> {
    pub fn new(world: &'a World) -> Self {
        Self {
            land: &world.land,
            world,
            works: Works {
                network: world.network.clone(),
                cuts: Vec::new(),
                opened: Vec::new(),
                platforms: Vec::new(),
                turned: Vec::new(),
                removed: Vec::new(),
                posts: Vec::new(),
            },
            surveys: Vec::new(),
            price: 0,
            clear: Vec::new(),
        }
    }

    pub fn network(&self) -> &Network {
        &self.works.network
    }

    // -- laying ------------------------------------------------------------------------------

    /// Lays what was surveyed from `from` to `to`.
    pub fn lay(&mut self, survey: Survey, from: End, to: End) -> SegmentId {
        self.price += survey.price;
        let length = survey.path.length();
        let nodes = [(from, 0.0), (to, length)].map(|(end, along)| {
            let (at, direction) = survey.path.at(along);
            match end {
                End::Open => {
                    let height = survey.profile.height(along);
                    self.works.network.add_node(at, height, direction)
                }
                End::Node(id) => id,
                End::On(at) => self.cut_at(at),
            }
        });
        self.surveys.push(survey.clone());
        let id = self.works.network.add_segment(survey, nodes);
        self.works.network.note_diamonds(id);
        id
    }

    /// Makes a node on the track at `at` and returns it.
    pub fn cut_at(&mut self, at: DVec2) -> NodeId {
        let spot = self
            .network()
            .nearest(at, 1.0)
            .expect("track is cut where it is");
        self.cut(spot)
    }

    /// Makes a node at the spot and returns it; at either end of the segment that is the node
    /// already there.
    pub fn cut(&mut self, spot: Spot) -> NodeId {
        let segment = &self.network().segments[&spot.segment];
        if spot.along < 1e-6 {
            return segment.nodes[0];
        }
        if spot.along > segment.length() - 1e-6 {
            return segment.nodes[1];
        }
        let (node, rest) = self.works.network.split(spot);
        self.works.cuts.push((spot.segment, rest));
        node
    }

    /// Whether track can be cut at the spot for a junction.
    pub fn check_cut(&self, spot: Spot) -> Result<(), Refusal> {
        let segment = self.network().segments.get(&spot.segment);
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
        if segment.is_tunnel(spot.along) {
            return Err(Refusal::InATunnel);
        }
        self.network().off_diamonds(spot, APART)
    }

    /// Takes up track that no train is on.
    pub fn take_up(&mut self, id: SegmentId) -> Result<(), Refusal> {
        let segment = &self.network().segments[&id];
        if segment.holder.is_some() {
            return Err(Refusal::TrainInTheWay);
        }
        self.make_way(id);
        Ok(())
    }

    /// Takes up track that makes way for other, once the train that holds it has gone.
    pub fn make_way(&mut self, id: SegmentId) {
        let segment = &self.network().segments[&id];
        let is_held = segment.holder.is_some();
        self.price -= segment.price * REFUND / 100;
        if is_held {
            self.clear.push(id);
        }
        self.works.network.remove(id);
        self.works.removed.push(id);
    }

    /// Where track may leave or reach `node` when it goes along `towards`: the free side of a
    /// track's end, else the side that lies that way.
    fn side_of(node: &Node, towards: DVec2) -> Result<DVec2, Refusal> {
        if node.has_signal() {
            return Err(Refusal::SignalHere);
        }
        let taken = |ahead| node.branches.iter().any(|branch| branch.ahead == ahead);
        let ahead = match (taken(true), taken(false)) {
            (true, false) => false,
            (false, true) => true,
            _ => towards.dot(node.direction) >= 0.0,
        };
        if !node.has_room(ahead) {
            return Err(Refusal::JunctionFull);
        }
        Ok(node.out(ahead))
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
                let node = self.network().nodes.get(&id).ok_or(Refusal::NoTrackHere)?;
                let side = Self::side_of(node, towards - node.at)?;
                Ok((node.at, Some(side), Some(node.height)))
            }
            Anchor::Track(spot) => {
                self.check_cut(spot)?;
                let segment = &self.network().segments[&spot.segment];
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
            Anchor::Node(id) => self.network().nodes.get(&id).map(|node| node.at),
            Anchor::Track(spot) => {
                let segment = self.network().segments.get(&spot.segment)?;
                Some(segment.path.at(spot.along).0)
            }
        }
    }

    /// Lays one piece of track between two anchors.
    pub fn track(
        &mut self,
        from: Anchor,
        to: Anchor,
        gradient: f64,
        crossing: Crossing,
        course: Course,
    ) -> Result<SegmentId, Refusal> {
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
        let hits = self.network().hits(&path, &shared);
        let wanted = course.lift.filter(|_| matches!(to, Anchor::Ground(_)));
        let wanted = wanted.map(|lift| self.land.height(end) + lift.clamp(-MAX_EARTH, MAX_EARTH));
        let ends = Ends {
            start: start_height,
            end: end_height.or(wanted),
        };
        let gradient = gradient.clamp(MIN_GRADIENT, MAX_GRADIENT);
        let survey = |pins: &[Pin], through| -> Result<Survey, Refusal> {
            let mut survey = survey_across(self.land, path.clone(), gradient, ends, pins, through)?;
            self.place_shafts(&mut survey);
            self.keep_off_sites(&survey)?;
            self.network().passes(&survey, &hits, &shared, &[])?;
            Ok(survey)
        };
        let over = || survey(&self.network().pins(&hits, crossing)?, course.through);
        let under = || survey(&[], Through::Tunnel);
        // Track in the way can be passed under as well as over.
        let mut survey = match course.through {
            _ if hits.is_empty() => over(),
            Through::Open => over(),
            Through::Auto => over().or_else(|why| under().map_err(|_| why)),
            Through::Tunnel => under().or_else(|why| over().map_err(|_| why)),
        }?;
        survey.price += self.diamonds_price(&survey, &hits);
        let end_of = |anchor: Anchor, at: DVec2| match anchor {
            Anchor::Ground(_) => End::Open,
            Anchor::Node(id) => End::Node(id),
            Anchor::Track(_) => End::On(at),
        };
        Ok(self.lay(survey, end_of(from, start), end_of(to, end)))
    }

    /// Moves the shafts of a surveyed track that would come up in a building or other track a little
    /// along it, where that helps.
    fn place_shafts(&self, survey: &mut Survey) {
        let path = &survey.path;
        for tunnel in &mut survey.tunnels {
            let ends = (tunnel.from + SHAFT_MOVES[0], tunnel.to - SHAFT_MOVES[0]);
            for shaft in &mut tunnel.shafts {
                let is_free = |along: &f64| {
                    let at = path.at(*along).0;
                    (ends.0..=ends.1).contains(along)
                        && self.world.sites.iter().all(|site| !site.blocks(at))
                        && self.network().is_free_for_shaft(at)
                };
                let moves = SHAFT_MOVES.iter().flat_map(|by| [*by, -by]);
                let mut places = std::iter::once(0.0).chain(moves).map(|by| *shaft + by);
                if let Some(place) = places.find(is_free) {
                    *shaft = place;
                }
            }
        }
    }

    /// What the level crossings of a surveyed track cost.
    pub fn diamonds_price(&self, survey: &Survey, hits: &[crate::crossing::Hit]) -> Money {
        let level = hits.iter().filter(|hit| {
            let height = survey.profile.height(hit.meeting.along[0]);
            !hit.bridged && (height - hit.height).abs() < 1.0
        });
        DIAMOND_PRICE * level.count() as Money
    }

    /// Whether no building stands in the way of the surveyed track. A tunnel runs under them; its
    /// shafts do not.
    pub fn keep_off_sites(&self, survey: &Survey) -> Result<(), Refusal> {
        let path = &survey.path;
        let steps = (path.length() / 8.0).ceil() as usize;
        let open = (0..=steps).map(|i| path.length() * i as f64 / steps as f64);
        let open = open.filter(|along| !survey.is_tunnel(*along));
        let shafts = survey.tunnels.iter().flat_map(|tunnel| &tunnel.shafts);
        for along in open.chain(shafts.copied()) {
            let at = path.at(along).0;
            if let Some(site) = self.world.sites.iter().find(|site| site.blocks(at)) {
                return Err(Refusal::BuildingInTheWay(site.name.clone()));
            }
        }
        Ok(())
    }

    // -- stations and loops ------------------------------------------------------------------

    pub fn station(&mut self, site: &StationSite) -> Result<(), Refusal> {
        match site {
            StationSite::Ground { at, heading } => {
                let half = turned(DVec2::X, *heading) * (PLATFORM / 2.0);
                let path = Path::straight(*at - half, *at + half).ok_or(Refusal::TooShort)?;
                let survey = survey_level(self.land, path)?;
                self.keep_off_sites(&survey)?;
                let hits = self.network().hits(&survey.path, &[]);
                if hits.iter().any(|hit| !hit.buried) {
                    return Err(Refusal::TrackInTheWay);
                }
                self.network().passes(&survey, &hits, &[], &[])?;
                let segment = self.lay(survey, End::Open, End::Open);
                self.works.opened.push(Platform {
                    segment,
                    left: true,
                });
            }
            StationSite::Track(spot) => {
                let middle = self.platform_on(*spot)?;
                // The track beside it, if there is one, gets a platform too, on its outer side.
                let beside = self.beside(middle, true).or(self.beside(middle, false));
                if let Some((other, left)) = beside {
                    let here = self.works.opened[0].segment;
                    let network = &self.works.network;
                    let way = network.segments[&here].path.at(0.0).1;
                    self.platform_on(other)?;
                    self.price += PLATFORM_PRICE;
                    let track = &self.network().segments[&self.works.opened[1].segment];
                    let same = track.path.at(0.0).1.dot(way) > 0.0;
                    // The other lies to the left of the first, or to its right.
                    self.works.opened[0].left = !left;
                    self.works.opened[1].left = left == same;
                }
            }
        }
        self.price += STATION_PRICE;
        Ok(())
    }

    /// Makes a platform of the track around the spot and returns the spot in its middle.
    fn platform_on(&mut self, spot: Spot) -> Result<Spot, Refusal> {
        let stretch = self.stretch(spot, PLATFORM)?;
        let (from, to) = (stretch.from, stretch.to);
        if stretch.is_any(self.network(), (from, to), is_bridge) {
            return Err(Refusal::OnABridge);
        }
        if stretch.is_any(self.network(), (from, to), is_tunnel) {
            return Err(Refusal::InATunnel);
        }
        if stretch.is_any(self.network(), (from, to), |network, spot| {
            network.to_diamond(spot) < APART
        }) {
            return Err(Refusal::CrossingHere);
        }
        let gradient = stretch.steepest(self.network());
        if gradient > PLATFORM_GRADIENT {
            return Err(Refusal::NotLevel { gradient });
        }
        if stretch.path(self.network()).tightest_radius() < PLATFORM_RADIUS {
            return Err(Refusal::Curved);
        }
        let segment = self.carve(&stretch);
        self.works.opened.push(Platform {
            segment,
            left: true,
        });
        let track = self.works.network.segments.get_mut(&segment);
        let track = track.expect("just carved");
        track.running = None;
        Ok(Spot {
            segment,
            along: track.length() / 2.0,
        })
    }

    pub fn loop_beside(&mut self, at: Spot, left: bool) -> Result<(), Refusal> {
        let stretch = self.stretch(at, LOOP_LENGTH)?;
        let Stretch { run, from, to } = &stretch;
        let line = self.network().path_of(run);
        let aside = if left { -LOOP_ASIDE } else { LOOP_ASIDE };
        let path = line
            .beside(*from, *to, aside, LOOP_THROW)
            .ok_or(Refusal::Curved)?;
        let height = |along| self.network().height(self.network().spot_in(run, along));
        let ends = Ends {
            start: Some(height(*from)),
            end: Some(height(*to)),
        };
        // As gentle as the track beside it, where the land allows that, and in the open where it can.
        let gentle = stretch.steepest(self.network()).max(GENTLE_LOOP);
        let survey =
            |limit, through| survey_across(self.land, path.clone(), limit, ends, &[], through);
        let survey = survey(gentle, Through::Open)
            .or_else(|_| survey(gentle, Through::Auto))
            .or_else(|_| survey(MAX_GRADIENT, Through::Auto))?;
        self.keep_off_sites(&survey)?;
        let shared = [line.at(*from).0, line.at(*to).0];
        let hits = self.network().hits(&survey.path, &shared);
        if hits.iter().any(|hit| !hit.buried) {
            return Err(Refusal::TrackInTheWay);
        }
        self.network().passes(&survey, &hits, &shared, &[])?;
        let line = self.carve(&stretch);
        let nodes = self.network().segments[&line].nodes;
        self.lay(survey, End::Node(nodes[0]), End::Node(nodes[1]));
        Ok(())
    }

    /// `needed` metres of plain track around the spot, shifted where a junction or an end is near.
    fn stretch(&self, spot: Spot, needed: f64) -> Result<Stretch, Refusal> {
        let network = self.network();
        let segment = network.segments.get(&spot.segment);
        if segment.ok_or(Refusal::NoTrackHere)?.station.is_some() {
            return Err(Refusal::StationHere);
        }
        let run = network.run(spot.segment, needed + STUB);
        let length_of = |leg: &Leg| network.segments[&leg.segment].length();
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
        let parts = stretch.parts(network);
        let held = |leg: &Leg| network.segments[&leg.segment].holder.is_some();
        if parts.len() > 1 && parts.iter().any(held) {
            return Err(Refusal::TrainInTheWay);
        }
        // It is cut out at both ends, and nothing is cut on a bridge, in a tunnel or on a crossing.
        for end in [stretch.from, stretch.to] {
            if stretch.is_any(network, (end, end), is_bridge) {
                return Err(Refusal::OnABridge);
            }
            if stretch.is_any(network, (end, end), is_tunnel) {
                return Err(Refusal::InATunnel);
            }
            network.off_diamonds(network.spot_in(&stretch.run, end), APART)?;
        }
        Ok(stretch)
    }

    /// Makes one segment of the stretch, cut out of the track around it.
    fn carve(&mut self, stretch: &Stretch) -> SegmentId {
        let line = self.network().path_of(&stretch.run);
        let middle = line.at(0.5 * (stretch.from + stretch.to)).0;
        for along in [stretch.from, stretch.to] {
            // The first cut may have moved the second place to a segment of its own.
            self.cut_at(line.at(along).0);
        }
        let network = &mut self.works.network;
        let inside = network
            .nearest(middle, 1.0)
            .expect("the stretch has a middle")
            .segment;
        let legs: Vec<Leg> = network
            .run(inside, stretch.to - stretch.from)
            .into_iter()
            .filter(|leg| {
                let track = &network.segments[&leg.segment];
                let along = line.nearest(track.path.at(0.5 * track.length()).0).0;
                along > stretch.from && along < stretch.to
            })
            .collect();
        network.merge(&legs)
    }
}

/// What a crossing on the level costs besides the track.
pub const DIAMOND_PRICE: Money = 900 * POUND;
