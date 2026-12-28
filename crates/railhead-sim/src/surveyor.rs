//! What a surveyor says who is asked for the ways between two places: round the hills, over them and
//! through them, each with its price, its climbs and what a train makes of them; and where trains run
//! already, the best place to better the line. Each way is a list of [`Command`]s, so ordering one is
//! nothing a player could not do by hand.

use glam::DVec2;

use crate::autoplay::{
    Aid, Fleet, Gain, Plan, Running, Style, aid, best_line, find_loop, find_station, room_for,
    suited,
};
use crate::bridge::Bridge;
use crate::build::Draft;
use crate::cargo::Cargo;
use crate::command::{self, Anchor, Command, Course};
use crate::crossing::Crossing;
use crate::errand::{Errand, at_once, pause};
use crate::forecast;
use crate::geometry::perp;
use crate::replay::Session;
use crate::savings::Savings;
use crate::survey::{Money, POUND, Refusal, Survey};
use crate::track::{Segment, Spot, StationId};
use crate::tunnel::Tunnel;
use crate::world::{REACH, World};

/// How far apart the places are that a cut-off is tried from, how short and how long it may be, and
/// how much higher than the straight way the line has to go between them, all in metres.
const APART: f64 = 130.0;
const SHORTEST: f64 = 300.0;
const LONGEST: f64 = 1_500.0;
const HUMP: f64 = 5.0;
/// How steep a cut-off may be, the gentlest first.
const GENTLE: [f64; 2] = [0.02, 0.03];
/// How far beside the straight way it may run, in metres, and after what share of it it does.
const ASIDE: [f64; 5] = [0.0, 45.0, -45.0, 100.0, -100.0];
const BENDS: f64 = 0.3;
/// The months a cut-off is given to pay back.
const PATIENT: f64 = 30.0;

/// Where a way is to begin or to end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Station(StationId),
    /// A place without a station: the surveyor finds room for one.
    Site(usize),
}

/// A way that could be laid.
#[derive(Clone, Debug)]
pub struct Proposal {
    /// How it gets past the hills: the name of its style, or "better" for a cut-off.
    pub name: &'static str,
    pub commands: Vec<Command>,
    pub price: Money,
    /// Metres of new track, how many of them in tunnels and on bridges, and how steep it gets.
    pub length: f64,
    pub bored: f64,
    pub bridged: f64,
    pub steepest: f64,
    /// The new track, and where the new stations are.
    pub tracks: Vec<Segment>,
    pub stations: Vec<DVec2>,
    /// The whole line from station to station.
    pub course: forecast::Course,
    /// The trains that would suit it best, if there is something to carry.
    pub service: Option<Service>,
    /// What it saves the trains there are.
    pub savings: Option<Savings>,
    /// What it brings, if it is something done to a line that is there.
    pub gain: Option<Gain>,
    /// Places along two tracks that are only ordered: they are to be signalled once they are laid.
    pub unsigned: Vec<DVec2>,
}

/// A way, or why there is none.
pub type Found = Result<Proposal, Refusal>;

/// The trains that suit a way best, and what it does for the company's charter.
#[derive(Clone, Debug)]
pub struct Service {
    pub cargo: Cargo,
    pub fleet: Fleet,
    pub aid: Option<Aid>,
}

/// Track from one place on a line to another, by way of others.
struct Cutoff {
    ends: [Spot; 2],
    places: Vec<DVec2>,
    gradient: f64,
}

impl World {
    /// Surveys a way in `style` between two places, with stations where there are none and a
    /// passing loop where there is room. Where no line leaves a station, for its track is taken at
    /// both ends, it gets another station beside it.
    ///
    /// # Errors
    ///
    /// Why there is none.
    pub fn propose(&self, from: End, to: End, style: &Style) -> Result<Proposal, Refusal> {
        at_once(self.look_for_way(from, to, style))
    }

    /// [`propose`](Self::propose), for the world as it is now, a bit at a time.
    #[must_use]
    pub fn proposing(&self, [from, to]: [End; 2], style: Style) -> Errand<Found> {
        let world = self.clone();
        Errand::new(async move { world.look_for_way(from, to, &style).await })
    }

    async fn look_for_way(&self, from: End, to: End, style: &Style) -> Found {
        let asked = self.propose_from(from, to, style).await;
        let Err(refusal) = asked else {
            return asked;
        };
        let [first, second] = [from, to].map(|end| self.beside(end));
        let others = [(first, Some(to)), (Some(from), second), (first, second)];
        for ends in others {
            if let (Some(from), Some(to)) = ends
                && let Ok(found) = self.propose_from(from, to, style).await
            {
                return Ok(found);
            }
        }
        Err(refusal)
    }

    /// The place a station serves, for another station there.
    fn beside(&self, end: End) -> Option<End> {
        let End::Station(id) = end else {
            return None;
        };
        let at = self.stations.get(&id)?.at;
        let sites = self.sites.iter().enumerate();
        let sites = sites.map(|(index, site)| (site.at.distance(at), index));
        let near = sites.filter(|(far, _)| *far < REACH);
        let (_, index) = near.min_by(|a, b| a.0.total_cmp(&b.0))?;
        Some(End::Site(index))
    }

    async fn propose_from(&self, from: End, to: End, style: &Style) -> Found {
        let mut trial = Session::of(self.clone());
        trial.world.cash = 1_000_000 * POUND;
        let before = trial.world.cash;
        let [a, b] = [from, to].map(|end| self.place_of(end));
        let aside = perp((b - a).normalize_or(DVec2::X)) * 0.1 * a.distance(b);
        let mut station = |end, towards| match end {
            End::Station(id) => Ok(id),
            End::Site(index) => find_station(&mut trial, index, towards).map(|(id, _)| id),
        };
        let (first, second) = (station(from, b + aside)?, station(to, a + aside)?);
        let line = best_line(&mut trial, first, second, style).await;
        let (line, _) = line.ok_or(Refusal::NoTrackHere)?;
        let loops = usize::from(find_loop(&mut trial, &line).is_some());
        let most = room_for(loops);
        let network = &trial.world.network;
        let known = &self.network.segments;
        let laid: Vec<&Segment> = network
            .segments
            .iter()
            .filter(|(id, _)| !known.contains_key(id))
            .map(|(_, track)| track)
            .collect();
        let sum = |what: &dyn Fn(&Segment) -> f64| laid.iter().map(|track| what(track)).sum();
        let is_new = |(id, _): &(&StationId, _)| !self.stations.contains_key(id);
        let course = trial
            .world
            .course(first, second)
            .ok_or(Refusal::NoTrackHere)?;
        let service = trial.world.service(first, second, &course, most);
        Ok(Proposal {
            name: style.name,
            price: before - trial.world.cash,
            length: sum(&|track| track.length()),
            bored: sum(&|track| track.tunnels.iter().map(Tunnel::length).sum()),
            bridged: sum(&|track| track.bridges.iter().map(Bridge::length).sum()),
            steepest: laid
                .iter()
                .map(|track| track.profile.steepest())
                .fold(0.0, f64::max),
            tracks: laid.iter().map(|track| (*track).clone()).collect(),
            stations: trial
                .world
                .stations
                .iter()
                .filter(is_new)
                .map(|(_, station)| station.at)
                .collect(),
            course,
            service,
            savings: None,
            gain: None,
            unsigned: Vec::new(),
            commands: trial
                .record()
                .commands
                .into_iter()
                .map(|(_, c)| c)
                .collect(),
        })
    }

    /// Where the line between two stations is best bettered: the track from one place on it to
    /// another that saves most for its price. `None` if no train runs there, or if the line has no
    /// climb worth the trouble.
    #[must_use]
    pub fn better(&self, from: StationId, to: StationId) -> Option<Proposal> {
        let line = Running::between(self, from, to, &Plan::ALLROUND)?;
        at_once(self.look_for_better(from, to, &line))
    }

    pub(crate) async fn look_for_better(
        &self,
        from: StationId,
        to: StationId,
        line: &Running<'_>,
    ) -> Option<Proposal> {
        let spots = self.spots(from, to)?;
        let mut best: Option<(f64, Cutoff, command::Plan, Savings)> = None;
        for (index, (start, one)) in spots.iter().enumerate() {
            let mut top: f64 = 0.0;
            for (end, other) in &spots[index + 1..] {
                let apart = start.0.distance(end.0);
                let straight = start.1.max(end.1);
                top = top.max(end.1);
                if !(SHORTEST..LONGEST).contains(&apart) || top - straight < HUMP {
                    continue;
                }
                pause().await;
                // Beside the old line where it runs straight on.
                let aside = |off: f64| {
                    let at =
                        |share| start.0.lerp(end.0, share) + perp(end.0 - start.0) / apart * off;
                    if off == 0.0 {
                        Vec::new()
                    } else {
                        vec![at(BENDS), at(1.0 - BENDS)]
                    }
                };
                let ways = ASIDE.into_iter().flat_map(|off| {
                    GENTLE.map(|gradient| Cutoff {
                        ends: [*one, *other],
                        places: aside(off),
                        gradient,
                    })
                });
                let found = ways.into_iter().find_map(|cutoff| {
                    let plan = self.plan_cutoff(&cutoff)?;
                    let works = plan.works.as_ref()?;
                    let gain = line.on(&works.network, false)?;
                    let savings = self.savings(&plan)?;
                    (gain.monthly() > 0).then_some((cutoff, gain, plan, savings))
                });
                let Some((cutoff, gain, plan, savings)) = found else {
                    continue;
                };
                let worth = gain.worth(plan.price, PATIENT);
                if best.as_ref().is_none_or(|(most, ..)| worth > *most) {
                    best = Some((worth, cutoff, plan, savings));
                }
            }
        }
        let (_, cutoff, plan, savings) = best?;
        let commands = self.commands_for(&cutoff)?;
        let surveys = plan.surveys;
        let works = plan.works?;
        let is_new = |track: &&Segment| {
            let same = |survey: &Survey| (survey.path.length() - track.length()).abs() < 0.01;
            surveys.iter().any(same)
        };
        let tracks = works.network.segments.values().filter(is_new);
        let tracks = tracks.cloned().collect();
        let course = self.course_on(&works.network, from, to)?;
        let sum = |what: &dyn Fn(&Survey) -> f64| surveys.iter().map(what).sum();
        let steepest = surveys.iter().map(|survey| survey.profile.steepest());
        let gain = line.on(&works.network, true)?;
        let service = self
            .service(from, to, &course, room_for(1))
            .map(|service| Service {
                fleet: gain.then.clone(),
                ..service
            });
        Some(Proposal {
            name: "better",
            commands,
            price: plan.price,
            length: sum(&|survey| survey.path.length()),
            bored: sum(&|survey| survey.tunnels.iter().map(Tunnel::length).sum()),
            bridged: sum(&|survey| survey.bridges.iter().map(Bridge::length).sum()),
            steepest: steepest.fold(0.0, f64::max),
            stations: Vec::new(),
            service,
            course,
            tracks,
            savings: Some(savings),
            gain: Some(gain),
            unsigned: Vec::new(),
        })
    }

    /// The whole of a cut-off as one plan.
    fn plan_cutoff(&self, cutoff: &Cutoff) -> Option<command::Plan> {
        let mut draft = Draft::new(self);
        let mut at = Anchor::Track(cutoff.ends[0]);
        let course = Course::default();
        for place in &cutoff.places {
            let next = Anchor::Ground(*place);
            draft
                .track(at, next, cutoff.gradient, Crossing::Level, course)
                .ok()?;
            at = Anchor::Node(draft.network().nearest_node(*place, 1.0)?);
        }
        // The track it ends on may have been cut where it began.
        let end = self.network.segments[&cutoff.ends[1].segment]
            .path
            .at(cutoff.ends[1].along)
            .0;
        let end = Anchor::Track(draft.network().nearest(end, 1.0)?);
        draft
            .track(at, end, cutoff.gradient, Crossing::Level, course)
            .ok()?;
        draft.works.network.settle();
        Some(command::Plan {
            surveys: draft.surveys,
            price: draft.price,
            works: Some(Box::new(draft.works)),
            clear: Vec::new(),
        })
    }

    /// The commands that lay a cut-off.
    fn commands_for(&self, cutoff: &Cutoff) -> Option<Vec<Command>> {
        let mut trial = Session::of(self.clone());
        trial.world.cash = 1_000_000 * POUND;
        let last = cutoff.ends[1];
        let last = self.network.segments[&last.segment].path.at(last.along).0;
        let mut at = Anchor::Track(cutoff.ends[0]);
        for place in cutoff.places.iter().chain([&last]) {
            let network = &trial.world.network;
            let to = if *place == last {
                Anchor::Track(network.nearest(last, 1.0)?)
            } else {
                Anchor::Ground(*place)
            };
            let command = Command::LayTrack {
                from: at,
                to,
                gradient: cutoff.gradient,
                crossing: Crossing::Level,
                double: false,
                course: Course::default(),
            };
            trial.apply(command).ok()?;
            at = Anchor::Node(trial.world.network.nearest_node(*place, 1.0)?);
        }
        Some(
            trial
                .record()
                .commands
                .into_iter()
                .map(|(_, c)| c)
                .collect(),
        )
    }

    /// The line there is between two stations, as far as trains care: its course and what suits it.
    #[must_use]
    pub fn line(
        &self,
        from: StationId,
        to: StationId,
    ) -> Option<(forecast::Course, Option<Service>)> {
        let course = self.course(from, to)?;
        let service = self.service(from, to, &course, room_for(1));
        Some((course, service))
    }

    fn service(
        &self,
        from: StationId,
        to: StationId,
        course: &forecast::Course,
        most: usize,
    ) -> Option<Service> {
        let [one, other] = [from, to].map(|id| &self.stations[&id]);
        let serves = [one.serves.clone(), other.serves.clone()];
        let distance = one.at.distance(other.at);
        let (cargo, _, fleet) = suited(self, course, &serves, distance, most)?;
        let aid = aid(self, course, &serves, distance, most);
        Some(Service { cargo, fleet, aid })
    }

    fn place_of(&self, end: End) -> DVec2 {
        match end {
            End::Station(id) => self.stations[&id].at,
            End::Site(index) => self.sites[index].at,
        }
    }

    /// Places along the line between two stations, each with its height.
    fn spots(&self, from: StationId, to: StationId) -> Option<Vec<((DVec2, f64), Spot)>> {
        let mut spots = Vec::new();
        for leg in self.legs(from, to)? {
            let track = &self.network.segments[&leg.segment];
            // Where signals stand a cut-off without any would make one long block of the line.
            if track.station.is_some() || self.network.blocks.around(leg.segment).signalled {
                continue;
            }
            let count = (track.length() / APART).ceil() as usize;
            for index in 0..count {
                let along = track.length() * (index as f64 + 0.5) / count as f64;
                let along = if leg.forward {
                    along
                } else {
                    track.length() - along
                };
                let spot = Spot {
                    segment: leg.segment,
                    along,
                };
                let place = (track.path.at(along).0, track.profile.height(along));
                spots.push((place, spot));
            }
        }
        Some(spots)
    }
}

impl Proposal {
    /// Builds it.
    ///
    /// # Errors
    ///
    /// Why it cannot be: there is not the money, or something has come in the way since. The session
    /// is then unchanged.
    pub fn lay(&self, session: &mut Session) -> Result<(), Refusal> {
        if session.world.cash < self.price {
            return Err(Refusal::TooExpensive {
                price: self.price,
                cash: session.world.cash,
            });
        }
        let mut trial = session.clone();
        for command in &self.commands {
            trial.apply(command.clone())?;
        }
        *session = trial;
        Ok(())
    }
}
