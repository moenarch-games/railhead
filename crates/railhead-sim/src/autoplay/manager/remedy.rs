//! What can be done about a line that trains run on already: other or more trains, more passing
//! loops, a second track, a gentler or shorter way past a climb. Each is surveyed with its price and
//! reckoned like the others, so that they can be held against each other, and against leaving the
//! line as it is.

use glam::DVec2;

use super::trial::{self, Deed, Left, More, Ran};
use super::{
    Fleet, HORIZON, MORE, Plan, Trade, aid, fit, may_grow, monthly, prize, reckon_running, room_for,
};
use crate::autoplay::{double_line, loop_in};
use crate::bridge::Bridge;
use crate::cargo::Cargo;
use crate::command::{Command, refit_price};
use crate::dispatch::is_passing_place;
use crate::errand::{Errand, at_once};
use crate::places::SiteKind;
use crate::replay::Session;
use crate::signal::SIGHT;
use crate::survey::{Money, POUND, Refusal};
use crate::surveyor::{Found, Proposal, Service};
use crate::track::{Leg, Network, Segment, SegmentId, StationId, TrainId};
use crate::train::{MAX_WAGONS, Train, length_of};
use crate::tunnel::Tunnel;
use crate::world::World;

/// More than any of it costs, so that it can be tried.
pub(super) const PLENTY: Money = 1_000_000 * POUND;

/// What can be done about a line that is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remedy {
    /// Other engines and wagons, or another train.
    Trains,
    /// One or two more passing loops.
    Loops,
    /// A second track beside all of it.
    Second,
    /// Another way for a part of it.
    CutOff,
}

impl Remedy {
    pub const ALL: [Self; 4] = [Self::Trains, Self::Loops, Self::Second, Self::CutOff];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Trains => "Trains",
            Self::Loops => "Loops",
            Self::Second => "Second",
            Self::CutOff => "Cut-off",
        }
    }
}

/// What a remedy brings: the trains there are, those that suit the line best afterwards, and what
/// it costs to get from the ones to the others.
#[derive(Clone, Debug)]
pub struct Gain {
    pub now: Fleet,
    pub then: Fleet,
    pub trains: Money,
    /// The passing places the line then has, and whether it is double.
    pub loops: usize,
    pub is_double: bool,
    /// What came of it when it was tried on paper. Until then it is only reckoned.
    pub more: Option<More>,
    /// What a unit more for the charter is worth, in pounds.
    pub(super) prized: f64,
}

impl Gain {
    /// What the company makes a month more than now.
    #[must_use]
    pub fn monthly(&self) -> Money {
        let reckoned = || self.then.monthly - self.now.monthly;
        self.more.as_ref().map_or_else(reckoned, More::monthly)
    }

    /// The months in which that pays for track of `price` and for the trains, if it ever does.
    #[must_use]
    pub fn months(&self, price: Money) -> Option<f64> {
        let price = price + self.trains;
        match &self.more {
            Some(more) => more.repays(price),
            None => (self.monthly() > 0).then(|| price as f64 / self.monthly() as f64),
        }
    }

    /// What the company has more after [`MONTHS`](trial::MONTHS) than without it, `price` paid.
    #[must_use]
    pub fn ahead(&self, price: Money) -> Money {
        self.monthly() * trial::MONTHS as Money - price - self.trains
    }

    /// What is left of it after so many months, the charter's part included.
    pub(crate) fn worth(&self, price: Money, months: f64) -> f64 {
        let price = (price + self.trains) as f64;
        match &self.more {
            Some(more) => {
                let units = more.done * months / trial::MONTHS as f64;
                more.over(months) + units * self.prized * POUND as f64 - price
            }
            None => (self.then.worth() - self.now.worth()) as f64 * months - price,
        }
    }
}

/// A line and the trains that run on it.
pub(crate) struct Running<'a> {
    world: &'a World,
    /// The stations, the one the loads come from first, and what is carried.
    ends: [StationId; 2],
    cargo: Cargo,
    trains: Vec<(TrainId, &'a Train)>,
    /// What may be bought for it.
    plan: &'a Plan,
}

impl<'a> Running<'a> {
    /// The line between two stations. `None` if no train has anything to carry there.
    pub fn between(
        world: &'a World,
        from: StationId,
        to: StationId,
        plan: &'a Plan,
    ) -> Option<Self> {
        let calls = |train: &Train, id| train.route.iter().any(|stop| stop.station == id);
        let all = world.trains.iter().map(|(id, train)| (*id, train));
        let trains: Vec<_> = all
            .filter(|(_, train)| train.running && calls(train, from) && calls(train, to))
            .collect();
        let (_, first) = trains.first()?;
        let wagon = first.wagons.first()?;
        let sites = |id: StationId| world.stations[&id].serves.iter().map(|(site, _)| *site);
        let mut ways = Cargo::ALL
            .into_iter()
            .filter(|cargo| wagon.carries(*cargo))
            .flat_map(|cargo| [(cargo, [from, to]), (cargo, [to, from])]);
        let (cargo, ends) = ways.find(|(cargo, [from, to])| {
            sites(*from).any(|site| world.sites[site].offers(*cargo))
                && sites(*to).any(|site| world.sites[site].accepts(*cargo))
        })?;
        Some(Self {
            world,
            plan,
            ends,
            cargo,
            trains,
        })
    }

    /// What the trains there are bring.
    fn now(&self) -> Option<Fleet> {
        let network = &self.world.network;
        let course = self.world.course(self.ends[0], self.ends[1])?;
        let (engine, wagons) = self.trains[0].1.make();
        let count = self.trains.len();
        let trade = self.trade(network, count)?;
        Some(reckon_running(&course, trade, engine, wagons, count))
    }

    fn legs(&self, network: &Network) -> Option<Vec<Leg>> {
        self.world.legs_on(network, self.ends[0], self.ends[1])
    }

    fn distance(&self) -> f64 {
        let [from, to] = self.ends.map(|id| self.world.stations[&id].at);
        from.distance(to)
    }

    fn serves(&self) -> [Vec<(usize, f64)>; 2] {
        self.ends.map(|id| self.world.stations[&id].serves.clone())
    }

    /// What there is to carry, and how the trains get past each other on `network`.
    fn trade(&self, network: &Network, most: usize) -> Option<Trade> {
        let legs = self.legs(network)?;
        let longest = length_of(MAX_WAGONS);
        let track = |leg: &Leg| &network.segments[&leg.segment];
        // On two tracks nobody has to wait for whom they meet.
        let is_place = |leg: &&Leg| {
            let is_plain = track(leg).station.is_none() && track(leg).running.is_none();
            is_plain && is_passing_place(network, **leg, longest)
        };
        let serves = self.serves();
        let sites = &self.world.sites;
        let offers = |(site, _): &&(usize, f64)| sites[*site].offers(self.cargo);
        let (site, _) = serves[0].iter().find(offers)?;
        Some(Trade {
            cargo: self.cargo,
            supply: monthly(self.world, &serves, self.cargo, &sites[*site]),
            distance: self.distance(),
            most,
            loops: legs.iter().filter(is_place).count(),
            crowds: true,
            is_double: legs.iter().any(|leg| track(leg).running.is_some()),
            grows: may_grow(&sites[*site]),
            prize: prize(self.world, &serves, self.cargo),
        })
    }

    /// The best that trains can make of the line on `network`: those there are, or, if `refits`
    /// and the plan has it, others for them, and as many more as the line then has room for.
    pub fn on(&self, network: &Network, refits: bool) -> Option<Gain> {
        let refits = refits && self.plan.mends.contains(&Remedy::Trains);
        let course = self.world.course_on(network, self.ends[0], self.ends[1])?;
        let trade = self.trade(network, 1)?;
        let count = self.trains.len();
        let most = if trade.is_double {
            // Where a station keeps one platform, more trains than there are blocks would jam.
            let blocks = (2.0 * trade.distance / SIGHT) as usize;
            (count + MORE).min(blocks)
        } else {
            room_for(trade.loops)
        };
        let trade = Trade {
            most: most.max(count),
            ..trade
        };
        let price = |fleet: &Fleet| {
            let other = |(_, train): &(TrainId, &Train)| {
                refit_price(train, fleet.engine, &fleet.wagons).max(0)
            };
            let refits: Money = self.trains.iter().map(other).sum();
            refits + fleet.each() * (fleet.trains - count) as Money
        };
        let (engine, wagons) = self.trains[0].1.make();
        let same = (count..=trade.most)
            .map(|trains| reckon_running(&course, trade, engine, wagons, trains));
        let others = refits.then(|| fit(&course, trade, self.plan, count));
        let worth = |fleet: &Fleet| fleet.worth() as f64 * HORIZON - price(fleet) as f64;
        let then = same
            .chain(others.flatten())
            .max_by(|a, b| worth(a).total_cmp(&worth(b)))?;
        Some(Gain {
            now: self.now()?,
            trains: price(&then),
            loops: trade.loops,
            is_double: trade.is_double,
            more: None,
            prized: trade.prize.each,
            then,
        })
    }

    fn is_double(&self) -> bool {
        let network = &self.world.network;
        let legs = self.legs(network).unwrap_or_default();
        let mut tracks = legs.iter().map(|leg| &network.segments[&leg.segment]);
        tracks.any(|track| track.running.is_some())
    }

    /// What lies on the line, without its platforms.
    fn open_track(&self) -> Vec<SegmentId> {
        let network = &self.world.network;
        let legs = self.legs(network).unwrap_or_default();
        let ids = legs.into_iter().map(|leg| leg.segment);
        ids.filter(|id| network.segments[id].station.is_none())
            .collect()
    }

    fn trial(&self) -> Session {
        let mut trial = Session::of(self.world.clone());
        trial.world.cash = PLENTY;
        trial
    }

    /// The proposal that what was done in `trial` makes of the railway `network`.
    fn proposal(
        &self,
        remedy: Remedy,
        trial: &Session,
        network: &Network,
        price: Money,
        gain: Gain,
    ) -> Found {
        let world = self.world;
        let [from, to] = self.ends;
        let course = world
            .course_on(network, from, to)
            .ok_or(Refusal::NoTrackHere)?;
        // Pieces of track that was only cut are not new.
        let is_new = |(id, track): &(&SegmentId, &Segment)| {
            let middle = track.path.at(track.length() / 2.0).0;
            !world.network.segments.contains_key(id) && world.network.nearest(middle, 1.0).is_none()
        };
        let tracks: Vec<Segment> = network
            .segments
            .iter()
            .filter(is_new)
            .map(|(_, track)| track.clone())
            .collect();
        let sum = |what: &dyn Fn(&Segment) -> f64| tracks.iter().map(what).sum();
        let steepest = tracks.iter().map(|track| track.profile.steepest());
        let commands = trial.record().commands;
        Ok(Proposal {
            name: remedy.name(),
            commands: commands.into_iter().map(|(_, command)| command).collect(),
            price,
            length: sum(&Segment::length),
            bored: sum(&|track| track.tunnels.iter().map(Tunnel::length).sum()),
            bridged: sum(&|track| track.bridges.iter().map(Bridge::length).sum()),
            steepest: steepest.fold(0.0, f64::max),
            stations: Vec::new(),
            service: Some(Service {
                cargo: self.cargo,
                aid: aid(
                    world,
                    &course,
                    &self.serves(),
                    self.distance(),
                    gain.then.trains,
                ),
                fleet: gain.then.clone(),
            }),
            course,
            tracks,
            savings: None,
            gain: Some(gain),
        })
    }

    fn trains(&self) -> Found {
        let network = &self.world.network;
        let gain = self.on(network, true).ok_or(Refusal::NoTrackHere)?;
        let mut trial = self.trial();
        for (train, had) in &self.trains {
            let (engine, wagons) = (gain.then.engine, gain.then.wagons.clone());
            if had.make() != (engine, wagons.as_slice()) {
                trial.apply(Command::Refit {
                    train: *train,
                    engine,
                    wagons,
                })?;
            }
        }
        // The others are bought once there is room for them.
        let price = PLENTY - trial.world.cash;
        let trains = gain.trains - price.max(0);
        let gain = Gain { trains, ..gain };
        self.proposal(Remedy::Trains, &trial, network, price, gain)
    }

    fn loops(&self) -> Found {
        let network = &self.world.network;
        let order = self.open_track();
        let mut trial = self.trial();
        let mut best: Option<(f64, Session, Gain)> = None;
        let (one, other) = order.split_at(order.len() / 2);
        for part in [one, other] {
            // The longest piece of plain track there has most room.
            let mut part = part.to_vec();
            let length = |id: &SegmentId| network.segments[id].length();
            part.sort_by(|a, b| length(b).total_cmp(&length(a)));
            if loop_in(&mut trial, part).is_none() {
                continue;
            }
            let Some(gain) = self.on(&trial.world.network, true) else {
                continue;
            };
            let worth = gain.worth(PLENTY - trial.world.cash, HORIZON);
            if best.as_ref().is_none_or(|(most, ..)| worth > *most) {
                best = Some((worth, trial.clone(), gain));
            }
        }
        let (_, trial, gain) = best.ok_or(Refusal::NoRoom {
            needed: length_of(MAX_WAGONS),
        })?;
        let price = PLENTY - trial.world.cash;
        self.proposal(Remedy::Loops, &trial, &trial.world.network, price, gain)
    }

    fn second(&self) -> Found {
        let places: Vec<DVec2> = self
            .open_track()
            .iter()
            .map(|id| &self.world.network.segments[id])
            .map(|track| track.path.at(track.length() / 2.0).0)
            .collect();
        // As it will be, wherever the trains are: while one is in the way the track is an order.
        let mut trial = Session::of(self.world.without_trains());
        trial.world.cash = PLENTY;
        double_line(&mut trial, &places)?;
        let network = &trial.world.network;
        let gain = self.on(network, true).ok_or(Refusal::NoTrackHere)?;
        is_whole(&gain)?;
        let price = PLENTY - trial.world.cash;
        self.proposal(Remedy::Second, &trial, network, price, gain)
    }
}

impl Running<'_> {
    /// Runs the company on with what was found, to see what comes of it: with the trains it was
    /// reckoned with, and with fewer or more of them and the engine and wagons there are.
    pub(super) async fn try_out(&self, mut found: Proposal, left: &Left) -> Found {
        let gain = found.gain.take().ok_or(Refusal::NothingCarried)?;
        let ids: Vec<TrainId> = self.trains.iter().map(|(id, _)| *id).collect();
        let stops = &self.trains[0].1.route;
        // Commands that change trains are given with those of each fleet.
        let is_track = |command: &&Command| !matches!(command, Command::Refit { .. });
        let track: Vec<Command> = found.commands.iter().filter(is_track).cloned().collect();
        let deed = |fleet: Fleet| Deed {
            commands: &track,
            trains: &ids,
            fleet,
            stops,
        };
        let count = self.trains.len();
        let least = count.max(1);
        let most = if gain.is_double {
            gain.then.trains.max(count + 1)
        } else {
            room_for(gain.loops).max(count) + 1
        };
        let (engine, wagons) = self.trains[0].1.make();
        let is_same = (gain.then.engine, gain.then.wagons.as_slice()) == (engine, wagons);
        let mut best: Option<(f64, Gain, Ran)> = None;
        for make in [&gain.then, &gain.now] {
            if is_same && best.is_some() {
                break;
            }
            let mut worse = 0;
            for trains in least..=most {
                let fleet = Fleet {
                    trains,
                    ..make.clone()
                };
                if found.tracks.is_empty() && self.is_now(&fleet) {
                    continue;
                }
                let tried = trial::once(self.world, &deed(fleet.clone()), left).await;
                let Some((more, ran)) = tried else { continue };
                let tried = Gain {
                    trains: self.price_of(&fleet),
                    more: Some(more),
                    then: fleet,
                    ..gain.clone()
                };
                let worth = tried.worth(found.price, HORIZON);
                if best.as_ref().is_none_or(|(most, ..)| worth > *most) {
                    best = Some((worth, tried, ran));
                    worse = 0;
                } else {
                    worse += 1;
                }
                if worse > 1 {
                    break;
                }
            }
        }
        let (_, mut gain, first) = best.ok_or(Refusal::NothingGained)?;
        let fleet = gain.then.clone();
        let (deed, towns) = (deed(fleet.clone()), self.towns());
        let more = trial::often(self.world, &deed, left, first, &towns, self.feeds()).await;
        gain.more = Some(more);
        // Refits are ordered with the track, the others are bought once there is room for them.
        found.commands = track;
        for (id, had) in &self.trains {
            if had.make() != (fleet.engine, fleet.wagons.as_slice()) {
                found.commands.push(Command::Refit {
                    train: *id,
                    engine: fleet.engine,
                    wagons: fleet.wagons.clone(),
                });
                let price = refit_price(had, fleet.engine, &fleet.wagons);
                found.price += price;
                gain.trains -= price;
            }
        }
        if let Some(service) = &mut found.service {
            service.fleet = fleet;
        }
        found.gain = Some(gain);
        Ok(found)
    }

    /// The towns whose people it carries.
    fn towns(&self) -> Vec<usize> {
        if self.cargo != Cargo::Passengers {
            return Vec::new();
        }
        let serves = self.serves();
        let sites = serves.iter().flatten().map(|(site, _)| *site);
        let is_town = |site: &usize| self.world.sites[*site].kind == SiteKind::Town;
        sites.filter(is_town).collect()
    }

    /// Whether it brings a mill what that works, and no train carries on what comes of it.
    fn feeds(&self) -> bool {
        let world = self.world;
        let fetched = world.fetched();
        let is_fetched = |site: usize, cargo: Cargo| {
            let mut stations = world.stations.iter();
            stations.any(|(id, station)| {
                station.serves.iter().any(|(index, _)| *index == site)
                    && fetched.get(id).is_some_and(|list| list.contains(&cargo))
            })
        };
        let [_, brought] = self.serves();
        brought.into_iter().any(|(site, _)| {
            let recipe = world.sites[site].kind.recipe();
            recipe.is_some_and(|r| r.from == self.cargo && !is_fetched(site, r.makes))
        })
    }

    fn is_now(&self, fleet: &Fleet) -> bool {
        let make = (fleet.engine, fleet.wagons.as_slice());
        self.trains.len() == fleet.trains && self.trains.iter().all(|(_, t)| t.make() == make)
    }

    /// What it costs to get from the trains there are to `fleet`.
    fn price_of(&self, fleet: &Fleet) -> Money {
        let refit =
            |(_, train): &(TrainId, &Train)| refit_price(train, fleet.engine, &fleet.wagons);
        let refits: Money = self.trains.iter().map(refit).sum();
        refits + fleet.each() * fleet.trains.saturating_sub(self.trains.len()) as Money
    }
}

impl World {
    /// Works out one thing that can be done about the line between two stations, and tries on paper
    /// what comes of it.
    ///
    /// # Errors
    ///
    /// Why it cannot be done, or that the company would make no more for it.
    pub fn remedy(&self, from: StationId, to: StationId, remedy: Remedy) -> Found {
        at_once(async {
            let left = self.leave_line(from, to).await;
            self.look_and_try(from, to, remedy, &left).await
        })
    }

    /// How the company fares if the line between two stations is left as it is, a bit at a time: what
    /// every [`remedying`](Self::remedying) is held against.
    #[must_use]
    pub fn leaving(&self, from: StationId, to: StationId) -> Errand<Left> {
        let world = self.clone();
        Errand::new(async move { world.leave_line(from, to).await })
    }

    async fn leave_line(&self, from: StationId, to: StationId) -> Left {
        let line = Running::between(self, from, to, &Plan::ALLROUND);
        let towns = line.map(|line| line.towns()).unwrap_or_default();
        trial::leave_line(self, &towns).await
    }

    /// [`remedy`](Self::remedy), for the world as it is now, a bit at a time. `left` is how that very
    /// world fares if it is left alone.
    #[must_use]
    pub fn remedying(
        &self,
        from: StationId,
        to: StationId,
        remedy: Remedy,
        left: &Left,
    ) -> Errand<Found> {
        let (world, left) = (self.clone(), left.clone());
        Errand::new(async move { world.look_and_try(from, to, remedy, &left).await })
    }

    async fn look_and_try(
        &self,
        from: StationId,
        to: StationId,
        remedy: Remedy,
        left: &Left,
    ) -> Found {
        let found = self.look_for_remedy(from, to, remedy, &Plan::ALLROUND);
        let line = Running::between(self, from, to, &Plan::ALLROUND);
        let line = line.ok_or(Refusal::NothingCarried)?;
        line.try_out(found.await?, left).await.and_then(gained)
    }

    /// The same whether or not it brings anything, with what `plan` buys.
    pub(super) async fn look_for_remedy(
        &self,
        from: StationId,
        to: StationId,
        remedy: Remedy,
        plan: &Plan,
    ) -> Found {
        let line = Running::between(self, from, to, plan).ok_or(Refusal::NothingCarried)?;
        match remedy {
            Remedy::CutOff => {
                let better = self.look_for_better(from, to, &line).await;
                better.ok_or(Refusal::NoTrackHere)
            }
            Remedy::Trains => line.trains(),
            _ if line.is_double() => Err(Refusal::Doubled),
            Remedy::Loops => line.loops(),
            Remedy::Second => line.second(),
        }
    }
}

/// Signals along a second track that ends where a loop begins would make one block of the rest, loop
/// and all: such a line carries less than before.
fn is_whole(gain: &Gain) -> Result<(), Refusal> {
    if gain.loops == 0 {
        Ok(())
    } else {
        Err(Refusal::NoRoom {
            needed: length_of(MAX_WAGONS),
        })
    }
}

fn gained(found: Proposal) -> Found {
    let brings = |gain: &Gain| gain.monthly() > 0;
    if found.gain.as_ref().is_some_and(brings) {
        Ok(found)
    } else {
        Err(Refusal::NothingGained)
    }
}
