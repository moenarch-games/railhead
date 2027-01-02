//! The state of a session and how it passes from one tick to the next.

use std::collections::BTreeMap;

use glam::DVec2;

use crate::build::Works;
use crate::cargo::{Cargo, PerCargo, Wagon};
use crate::changeover::Move;
use crate::charter::{Charter, Delivery, Standing, Tally};
use crate::command::Order;
use crate::dispatch::{self, Answer, Foresight, Holders, Outlook, Seat};
use crate::hash::Hasher;
use crate::places::{Site, SiteKind, settle};
use crate::scenario::{FIRST_YEAR, Outcome, PATIENCE, Scenario};
use crate::survey::{Money, POUND, Refusal};
use crate::terrain::Terrain;
use crate::track::{Leg, Network, NodeId, SegmentId, StationId, TrainId};
use crate::traffic::{self, Month};
use crate::train::{
    Account, Doing, Engine, Hold, Load, Stop, TICKS_PER_SECOND, Train, Trip, length_of, price_of,
};

/// How far a station serves the land around it.
pub const REACH: f64 = 330.0;
/// The most of one cargo that waits at a station.
pub const ROOM: f64 = 240.0;
/// Ticks in a month on the calendar: a minute at normal speed.
pub const MONTH: u64 = 60 * TICKS_PER_SECOND as u64;
/// Units a train loads in a second.
const LOADING: u32 = 6;
/// The least time a train stands in a station, in seconds.
const DWELL: u64 = 8;
/// How long a train waits before the player is told, in seconds.
const PATIENT: u64 = 90;

/// Upkeep a month: for a metre of track, a station and the office.
const TRACK_UPKEEP: f64 = 0.22 * POUND as f64;
const STATION_UPKEEP: Money = 90 * POUND;
const OFFICE: Money = 250 * POUND;
/// Debt beyond which no bank waits.
const DEBT_LIMIT: Money = -60_000 * POUND;

/// A track of a station and the platform beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Platform {
    pub segment: SegmentId,
    /// Whether the platform lies on the left of the way the segment runs.
    pub left: bool,
}

#[derive(Clone, Debug)]
pub struct Station {
    pub name: String,
    /// Its tracks, at least one.
    pub platforms: Vec<Platform>,
    pub at: DVec2,
    /// The way its track runs.
    pub heading: DVec2,
    /// The sites it serves and what share of each.
    pub serves: Vec<(usize, f64)>,
    /// What waits here.
    pub waiting: PerCargo,
}

/// A year's money.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Year {
    pub earned: [Money; Cargo::ALL.len()],
    /// Steam and upkeep.
    pub steam: Money,
    pub upkeep: Money,
    /// Track, stations and trains bought, less what was sold.
    pub built: Money,
}

impl Year {
    #[must_use]
    pub fn income(&self) -> Money {
        self.earned.iter().sum()
    }

    /// What operating the railway made.
    #[must_use]
    pub fn profit(&self) -> Money {
        self.income() - self.steam - self.upkeep
    }
}

/// Something the player wants to hear about.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Paid {
        train: TrainId,
        load: Delivery,
        money: Money,
        /// Whether it counts for the company's charter.
        counts: bool,
    },
    Departed {
        train: TrainId,
        station: StationId,
    },
    /// The train has waited long for the line.
    Stuck {
        train: TrainId,
        hold: Hold,
    },
    /// These trains wait for each other and will not come loose by themselves.
    Locked {
        trains: Vec<TrainId>,
    },
    InDebt {
        months_left: u32,
    },
    /// A second track that waited for a train is laid, or cannot be laid any more.
    Laid {
        at: DVec2,
    },
    NotLaid {
        at: DVec2,
        why: Refusal,
    },
    /// A place sends a quarter more than when it last did so.
    Grown {
        site: usize,
    },
    /// Too little of what a place sends is fetched, and it begins to send less.
    Neglected {
        site: usize,
    },
    NewYear {
        year: u32,
        profit: Money,
    },
    Ended(Outcome),
}

/// A session.
#[derive(Clone, Debug)]
pub struct World {
    pub seed: u64,
    pub scenario: Scenario,
    pub tick: u64,
    pub land: Terrain,
    pub sites: Vec<Site>,
    pub network: Network,
    pub stations: BTreeMap<StationId, Station>,
    pub trains: BTreeMap<TrainId, Train>,
    pub cash: Money,
    /// Every year's money, the open one last.
    pub books: Vec<Year>,
    pub outcome: Outcome,
    /// What is done of the company's charter.
    pub tally: Tally,
    /// The traffic of this month, and of the ones before, the last one first.
    pub month: Month,
    pub months: Vec<Month>,
    /// The seconds trains have waited before each node, this month and the last.
    pub waits: [BTreeMap<NodeId, u32>; 2],
    /// Second tracks that wait for a train to make way.
    pub orders: Vec<Order>,
    /// The ticks up to which trains were let go by the rules of older versions, in a game that was begun
    /// then: with every train in mind, and with a look at whether each can go on once.
    pub(crate) older_until: u64,
    pub(crate) once_until: u64,
    /// What the dispatcher has worked out about the railway.
    outlook: Outlook,
    /// The places on which one more line draws than there is, which is only ever so on paper
    /// (`autoplay::manager::trial`).
    pub(crate) crowded: Vec<usize>,
    months_in_debt: u32,
    /// Steam not yet charged, a fraction of the smallest coin for each train.
    steam: BTreeMap<TrainId, f64>,
    next: u32,
    pub(crate) events: Vec<Event>,
}

/// How often it is looked whether trains have made way for what is ordered, in seconds.
const LOOKS: u64 = 2;

impl World {
    /// The map of `seed`, untouched.
    #[must_use]
    pub fn new(seed: u64, scenario: Scenario) -> Self {
        let land = Terrain::generate(seed);
        let sites = settle(seed, &land);
        Self::with(seed, scenario, land, sites)
    }

    /// A session on the given land, for tests and scenarios.
    #[must_use]
    pub fn with(seed: u64, scenario: Scenario, land: Terrain, sites: Vec<Site>) -> Self {
        Self {
            seed,
            scenario,
            tick: 0,
            land,
            sites,
            network: Network::default(),
            stations: BTreeMap::new(),
            trains: BTreeMap::new(),
            cash: scenario.cash,
            books: vec![Year::default()],
            outcome: Outcome::Open,
            tally: Tally::of(scenario.charter),
            month: Month::default(),
            months: Vec::new(),
            orders: Vec::new(),
            waits: Default::default(),
            older_until: 0,
            once_until: 0,
            outlook: Outlook::default(),
            crowded: Vec::new(),
            months_in_debt: 0,
            steam: BTreeMap::new(),
            next: 0,
            events: Vec::new(),
        }
    }

    /// The same railway, company and places without a train.
    pub(crate) fn without_trains(&self) -> Self {
        let mut world = self.clone();
        world.trains.clear();
        for track in world.network.segments.values_mut() {
            track.holder = None;
        }
        world.network.epoch += 1;
        world
    }

    pub(crate) fn foresight(&self) -> Foresight {
        if self.tick <= self.older_until {
            Foresight::All
        } else if self.tick <= self.once_until {
            Foresight::Circle
        } else {
            Foresight::Ever
        }
    }

    /// The year and the month, from 1, on the calendar.
    #[must_use]
    pub fn date(&self) -> (u32, u32) {
        let months = (self.tick / MONTH) as u32;
        (FIRST_YEAR + months / 12, months % 12 + 1)
    }

    /// The operating profit of all years.
    #[must_use]
    pub fn profit(&self) -> Money {
        self.books.iter().map(Year::profit).sum()
    }

    /// How far along the company is with its charter.
    #[must_use]
    pub fn standing(&self) -> Standing {
        self.tally.standing(self)
    }

    /// Founds the company under `charter`. Only before its first day, and before anything is built.
    pub fn take_charter(&mut self, charter: Charter) {
        assert!(self.tick == 0, "a company keeps its charter");
        self.scenario.charter = charter;
        self.tally = Tally::of(charter);
    }

    /// The months left to meet it.
    #[must_use]
    pub fn months_left(&self) -> u64 {
        (u64::from(self.scenario.years) * 12).saturating_sub(self.tick / MONTH)
    }

    /// What has happened since this was last asked.
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// What the station's surroundings make a month, and what they take.
    #[must_use]
    pub fn trade(&self, station: &Station) -> (PerCargo, Vec<Cargo>) {
        let mut makes = PerCargo::default();
        let mut takes = Vec::new();
        let fetched = self.fetched();
        for (index, share) in &station.serves {
            let site = &self.sites[*index];
            if let Some((cargo, amount)) = site.makes() {
                let part = self.part(&fetched, station, *index, cargo);
                makes[cargo.index()] += amount * share * part;
            }
            takes.extend(site.kind.takes());
        }
        takes.sort_unstable();
        takes.dedup();
        (makes, takes)
    }

    /// Whether the station takes `cargo` that came from `origin`: some place it serves takes it
    /// that the origin does not serve itself.
    fn takes(&self, station: &Station, cargo: Cargo, origin: Option<&Station>) -> bool {
        station.serves.iter().any(|(index, _)| {
            self.sites[*index].accepts(cargo)
                && origin.is_none_or(|origin| {
                    cargo != Cargo::Passengers
                        || origin.serves.iter().all(|(other, _)| other != index)
                })
        })
    }

    /// What the routes of the trains fetch from each station.
    fn fetched(&self) -> BTreeMap<StationId, Vec<Cargo>> {
        let mut fetched = BTreeMap::<StationId, Vec<Cargo>>::new();
        for train in self.trains.values() {
            for stop in &train.route {
                let station = self.stations.get(&stop.station);
                let list = fetched.entry(stop.station).or_default();
                for cargo in Cargo::ALL {
                    if !list.contains(&cargo)
                        && train.wagons.iter().any(|wagon| wagon.carries(cargo))
                        && self.wanted(train.route.iter(), stop.station, cargo, station)
                    {
                        list.push(cargo);
                    }
                }
            }
        }
        fetched
    }

    /// The part of a site's `cargo` that comes to `station`: the stations from which a train
    /// fetches it share it, and while there is none, all that serve the site.
    fn part(
        &self,
        fetched: &BTreeMap<StationId, Vec<Cargo>>,
        station: &Station,
        site: usize,
        cargo: Cargo,
    ) -> f64 {
        let fetches = |id: &StationId| fetched.get(id).is_some_and(|list| list.contains(&cargo));
        let (mut serving, mut fetching, mut here) = (0, 0, false);
        for (id, other) in &self.stations {
            if other.serves.iter().any(|(index, _)| *index == site) {
                serving += 1;
                if fetches(id) {
                    fetching += 1;
                    here |= other.at == station.at;
                }
            }
        }
        if fetching > 0 && self.crowded.contains(&site) {
            fetching += 1;
        }
        match (fetching, here) {
            (0, _) => 1.0 / f64::from(serving.max(1)),
            (_, true) => 1.0 / f64::from(fetching),
            (_, false) => 0.0,
        }
    }

    pub(crate) fn check_route(&self, train: &Train, stops: &[Stop]) -> Result<(), Refusal> {
        if stops.is_empty() {
            return Ok(());
        }
        let mut stations = Vec::new();
        for stop in stops {
            stations.push(
                self.stations
                    .get(&stop.station)
                    .ok_or(Refusal::UnknownStation)?,
            );
        }
        let next = stations.iter().cycle().skip(1);
        if stations.iter().zip(next).any(|(a, b)| a.at == b.at) {
            return Err(Refusal::ShortRoute);
        }
        // From any platform, to either side.
        let out = |station: &Station| -> Vec<Leg> {
            let sides = |platform: &Platform| {
                let segment = platform.segment;
                [true, false].map(|forward| Leg { segment, forward })
            };
            station.platforms.iter().flat_map(sides).collect()
        };
        let reaches = |from: &Station, to: &Station| {
            let to = self.network.segments[&to.platforms[0].segment].station;
            to.is_some_and(|to| dispatch::is_reachable(&self.network, &out(from), to))
        };
        let no_way = |from: &str, to: &str| Refusal::NoWay {
            from: from.into(),
            to: to.into(),
        };
        if let Some(at) = train.standing_at() {
            let here = &self.stations[&at];
            let known = stations.iter().any(|station| station.at == here.at);
            if !known && !reaches(here, stations[0]) {
                return Err(no_way(&here.name, &stations[0].name));
            }
        }
        for (from, to) in stations.iter().zip(stations.iter().cycle().skip(1)) {
            if !reaches(from, to) {
                return Err(no_way(&from.name, &to.name));
            }
        }
        Ok(())
    }

    fn fresh(&mut self) -> u32 {
        self.next += 1;
        self.next
    }

    /// A platform of the station that no train holds.
    #[must_use]
    pub fn free_platform(&self, station: &Station) -> Option<SegmentId> {
        let mut segments = station.platforms.iter().map(|platform| platform.segment);
        segments.find(|id| self.network.segments[id].holder.is_none())
    }

    /// Whether a new train at a station's `platform` would lock the trains there are, if it runs like
    /// one that calls there.
    pub(crate) fn is_closed_by(&self, at: StationId, platform: SegmentId, wagons: usize) -> bool {
        let mut running = self.trains.iter().filter(|(_, train)| train.running);
        let calls = |train: &Train| train.route.iter().any(|stop| stop.station == at);
        let Some((id, like)) = running.find(|(_, train)| calls(train)) else {
            return false;
        };
        if self.foresight() == Foresight::All {
            return false;
        }
        let new = Seat {
            train: TrainId(u32::MAX),
            at: Leg {
                segment: platform,
                forward: true,
            },
            length: length_of(wagons),
            refuge: None,
            ..self.seat(like, *id)
        };
        let seats = self.trains.iter().map(|(id, train)| self.seat(train, *id));
        let seats: Vec<Seat> = seats.chain([new]).collect();
        dispatch::closes(&self.network, &seats)
    }

    /// The station a train that stands on the line would go back to.
    pub(crate) fn way_back(&self, train: &Train) -> Result<StationId, Refusal> {
        if train.standing_at().is_some() || train.speed > 0.5 {
            return Err(Refusal::Moving);
        }
        let tail = train.trail.first().expect("a train stands on track");
        dispatch::next_station(&self.network, tail.reversed()).ok_or(Refusal::NoWayBack)
    }

    /// Makes what was worked out the railway.
    pub(crate) fn take_over(&mut self, works: Works) {
        for (cut, rest) in &works.cuts {
            for train in self.trains.values_mut() {
                train.follow_split(*cut, *rest);
            }
        }
        let before = std::mem::replace(&mut self.network, works.network);
        for gone in &works.moves {
            for leg in &self.trains[&gone.train].trail {
                if let Some(segment) = self.network.segments.get_mut(&leg.segment) {
                    segment.holder = None;
                }
            }
        }
        for Move {
            train: id,
            trail,
            front,
        } in works.moves
        {
            for leg in &trail {
                let segment = self.network.segments.get_mut(&leg.segment);
                segment.expect("known segment").holder = Some(id);
            }
            let train = self.trains.get_mut(&id).expect("known train");
            train.trail = trail;
            train.front = front;
            train.hold = None;
            train.asked = None;
        }
        let mut platform = |id: SegmentId, station: StationId| {
            let segment = self.network.segments.get_mut(&id);
            segment.expect("known segment").station = Some(station);
        };
        for (id, gained) in &works.platforms {
            platform(gained.segment, *id);
            let station = self.stations.get_mut(id).expect("known station");
            station.platforms.push(*gained);
        }
        for (segment, left) in works.turned {
            let all = self.stations.values_mut().flat_map(|s| &mut s.platforms);
            for platform in all.filter(|platform| platform.segment == segment) {
                platform.left = left;
            }
        }
        if !works.opened.is_empty() {
            self.open_station(works.opened);
        }
        for id in works.removed {
            if let Some(station) = before.segments.get(&id).and_then(|s| s.station) {
                self.close_platform(station, id);
            }
        }
        self.network.settle();
    }

    fn open_station(&mut self, platforms: Vec<Platform>) {
        let id = StationId(self.fresh());
        for platform in &platforms {
            let segment = self.network.segments.get_mut(&platform.segment);
            segment.expect("known segment").station = Some(id);
        }
        let track = &self.network.segments[&platforms[0].segment];
        let (at, heading) = track.path.at(track.length() / 2.0);
        let serves: Vec<(usize, f64)> = self
            .sites
            .iter()
            .enumerate()
            .map(|(index, site)| (index, site.share_within(at, REACH)))
            .filter(|(_, share)| *share > 0.0)
            .collect();
        let name = self.name_station(at, &serves);
        let station = Station {
            name,
            platforms,
            at,
            heading,
            serves,
            waiting: PerCargo::default(),
        };
        self.stations.insert(id, station);
    }

    fn name_station(&self, at: DVec2, serves: &[(usize, f64)]) -> String {
        let nearest = |a: &&Site, b: &&Site| a.at.distance(at).total_cmp(&b.at.distance(at));
        let served = serves
            .iter()
            .map(|(index, _)| &self.sites[*index])
            .min_by(nearest);
        let base = match (served, self.sites.iter().min_by(nearest)) {
            (Some(site), _) => {
                // An industry's station has the name of the place alone.
                let kind = format!(" {}", site.kind.name());
                site.name.strip_suffix(&kind).unwrap_or(&site.name).into()
            }
            (None, Some(site)) => format!("{} Road", site.name),
            (None, None) => "Halt".to_owned(),
        };
        let taken = |name: &str| self.stations.values().any(|station| station.name == name);
        [
            String::new(),
            " North".into(),
            " South".into(),
            " Junction".into(),
        ]
        .into_iter()
        .chain((2..).map(|i| format!(" No. {i}")))
        .map(|suffix| format!("{base}{suffix}"))
        .find(|name| !taken(name))
        .expect("numbers do not run out")
    }

    fn close_platform(&mut self, id: StationId, segment: SegmentId) {
        let station = self.stations.get_mut(&id).expect("known station");
        station
            .platforms
            .retain(|platform| platform.segment != segment);
        if !station.platforms.is_empty() {
            return;
        }
        let station = id;
        self.stations.remove(&station);
        for train in self.trains.values_mut() {
            if train.refuge == Some(station) {
                train.refuge = None;
            }
            if !train.route.iter().any(|stop| stop.station == station) {
                continue;
            }
            train.route.retain(|stop| stop.station != station);
            train.next = 0;
            train.asked = None;
            if train.route.len() < 2 {
                train.running = false;
            }
        }
    }

    pub(crate) fn add_train(&mut self, station: StationId, engine: Engine, wagons: &[Wagon]) {
        let id = TrainId(self.fresh());
        let segment = self.free_platform(&self.stations[&station]);
        let segment = segment.expect("a platform is free");
        let track = self
            .network
            .segments
            .get_mut(&segment)
            .expect("known segment");
        track.holder = Some(id);
        let length = track.length();
        self.network.epoch += 1;
        let mut train = Train {
            name: format!("No. {}", self.trains.len() + 1),
            engine,
            wagons: wagons.to_vec(),
            loads: vec![None; wagons.len()],
            route: Vec::new(),
            next: 0,
            running: false,
            doing: Doing::Standing {
                station,
                since: self.tick,
            },
            hold: None,
            held_since: self.tick,
            trail: vec![Leg {
                segment,
                forward: true,
            }],
            front: 0.0,
            speed: 0.0,
            year: Account::default(),
            total: Account::default(),
            ordered: None,
            trip: None,
            burnt: 0.0,
            refuge: None,
            locked: false,
            locking: 0,
            month: Month::default(),
            months: Vec::new(),
            asked: None,
        };
        train.front = (length + train.length()) / 2.0;
        let mut number = self.trains.len() + 1;
        while self
            .trains
            .values()
            .any(|other| other.name == format!("No. {number}"))
        {
            number += 1;
        }
        train.name = format!("No. {number}");
        self.trains.insert(id, train);
    }

    /// One step of [`TICKS_PER_SECOND`].
    pub fn tick(&mut self) {
        if !self.outcome.is_playing() {
            return;
        }
        self.tick += 1;
        if !self.orders.is_empty()
            && self
                .tick
                .is_multiple_of(LOOKS * u64::from(TICKS_PER_SECOND))
        {
            self.work_off();
        }
        let ids: Vec<TrainId> = self.trains.keys().copied().collect();
        for id in ids {
            self.step_train(id);
        }
        if self.tick.is_multiple_of(u64::from(TICKS_PER_SECOND)) {
            self.trade_second();
            let events = traffic::watch(self);
            self.events.extend(events);
        }
        if self.tick.is_multiple_of(MONTH) {
            self.close_month();
        }
    }

    fn step_train(&mut self, id: TrainId) {
        let mut train = self.trains.remove(&id).expect("known train");
        match train.doing {
            Doing::Standing { station, since } => {
                let waited = self.tick - since;
                if waited.is_multiple_of(u64::from(TICKS_PER_SECOND)) && train.route.len() > 1 {
                    let loaded = self.load(&mut train, station);
                    let ready = waited >= DWELL * u64::from(TICKS_PER_SECOND) && !loaded;
                    if train.running && ready && !self.should_fill(&train, station) {
                        self.go_on(&mut train, id);
                    }
                }
            }
            Doing::Travelling => self.travel(&mut train, id),
        }
        self.trains.insert(id, train);
    }

    /// The station the train goes to.
    fn target(train: &Train) -> Option<StationId> {
        let next = || train.route.get(train.next).map(|stop| stop.station);
        train.refuge.or_else(next)
    }

    /// Whether the furthest track the train holds is where it goes.
    fn is_bound_in(&self, train: &Train) -> bool {
        let last = train.trail.last().expect("a train stands on track").segment;
        let station = self.network.segments[&last].station;
        station.is_some() && station == Self::target(train)
    }

    fn travel(&mut self, train: &mut Train, id: TrainId) {
        let mut halt = train.halt(&self.network, Self::target(train));
        if !self.is_bound_in(train)
            && train.running
            && train.nears(halt)
            && self.tick.is_multiple_of(10)
        {
            self.go_on(train, id);
            halt = train.halt(&self.network, Self::target(train));
        }
        let steam = train.run(&mut self.network, id, halt);
        *self.steam.entry(id).or_default() += steam;
        train.burnt += steam;
        if self.is_bound_in(train) && train.speed < 0.5 && halt - train.front < 0.6 {
            self.arrive(train, id);
        }
    }

    /// Asks the dispatcher for the track ahead and takes it.
    fn go_on(&mut self, train: &mut Train, id: TrainId) {
        if let Doing::Standing { station, .. } = train.doing
            && train.route[train.next].station == station
        {
            train.next = (train.next + 1) % train.route.len();
        }
        if train.asked != Some(self.network.epoch) {
            train.asked = Some(self.network.epoch);
            let mut seats = Vec::with_capacity(self.trains.len() + 1);
            seats.push(self.seat(train, id));
            seats[0].settled = train.trail.len() == 1 && train.speed < 0.01;
            seats.extend(self.trains.iter().map(|(id, train)| self.seat(train, *id)));
            let mut holders = Holders::new();
            for (id, train) in self.trains.iter().chain([(&id, &*train)]) {
                holders.extend(train.trail.iter().map(|leg| (leg.segment, (*id, *leg))));
            }
            match self.ask(&seats, 0, &holders) {
                Answer::Go(legs) => {
                    if let Doing::Standing { station, .. } = train.doing {
                        train.doing = Doing::Travelling;
                        for load in train.loads.iter_mut().flatten() {
                            if load.origin == station {
                                load.since = self.tick;
                            }
                        }
                        self.events.push(Event::Departed { train: id, station });
                    }
                    train.extend(&mut self.network, id, &legs);
                    train.hold = None;
                    return;
                }
                Answer::Wait(hold) => {
                    if train.hold.is_none() {
                        train.held_since = self.tick;
                    }
                    train.hold = Some(hold);
                }
            }
        }
        let waited = self.tick - train.held_since;
        let second = u64::from(TICKS_PER_SECOND);
        if let Some(hold) = train.hold
            && waited >= PATIENT * second
            && waited % (PATIENT * 4 * second) / second == PATIENT
            && waited % second < 10
        {
            self.events.push(Event::Stuck { train: id, hold });
        }
    }

    /// What the dispatcher says to the train at `index` of `seats`.
    pub(crate) fn ask(&mut self, seats: &[Seat], index: usize, holders: &Holders) -> Answer {
        let foresight = self.foresight();
        if foresight != Foresight::Ever {
            return dispatch::ask(&self.network, seats, index, holders, foresight);
        }
        // In one order, whoever asks, so that what was worked out for one answers the next.
        let id = seats[index].train;
        let mut seats = seats.to_vec();
        seats.sort_by_key(|seat| seat.train);
        let index = seats.iter().position(|seat| seat.train == id);
        let index = index.expect("its seat is among them");
        self.outlook.ask(&self.network, &seats, index, holders)
    }

    /// The trains that cannot go on for ever, as far as it is known.
    pub(crate) fn lost(&self) -> Vec<TrainId> {
        let seats = self.trains.iter().map(|(id, train)| self.seat(train, *id));
        Outlook::default().lost(&self.network, &seats.collect::<Vec<_>>())
    }

    pub(crate) fn seat(&self, train: &Train, id: TrainId) -> Seat {
        Seat {
            train: id,
            at: *train.trail.last().expect("a train stands on track"),
            trail: train.trail.clone(),
            length: train.length(),
            stops: train.route.iter().map(|stop| stop.station).collect(),
            next: train.next,
            refuge: train.refuge,
            running: train.running,
            settled: true,
        }
    }

    fn arrive(&mut self, train: &mut Train, id: TrainId) {
        let station = match train.refuge.take() {
            Some(refuge) => refuge,
            None => {
                let next = train.next;
                train.next = (next + 1) % train.route.len();
                train.route[next].station
            }
        };
        train.speed = 0.0;
        train.doing = Doing::Standing {
            station,
            since: self.tick,
        };
        train.asked = None;
        train.hold = None;
        let here = &self.stations[&station];
        let mut paid = BTreeMap::<(Cargo, StationId), Trip>::new();
        for slot in &mut train.loads {
            let Some(load) = *slot else { continue };
            // A station that has been removed since still counts from where it is not: unpaid.
            let origin = self.stations.get(&load.origin);
            if load.origin != station && self.takes(here, load.cargo, origin) {
                let seconds = (self.tick - load.since) as f64 / f64::from(TICKS_PER_SECOND);
                let distance = origin.map_or(0.0, |origin| origin.at.distance(here.at));
                let trip = paid.entry((load.cargo, load.origin)).or_insert(Trip {
                    cargo: load.cargo,
                    units: 0,
                    paid: 0,
                    distance,
                    seconds,
                    steam: 0,
                });
                trip.units += load.units;
                trip.paid += load.cargo.payment(load.units, distance, seconds);
                *slot = None;
            } else if !self.wanted(train.route.iter(), station, load.cargo, origin) {
                *slot = None;
            }
        }
        train.take_order();
        let serves = here.serves.clone();
        if let Some(trip) = paid.values().max_by_key(|trip| trip.paid) {
            let steam = std::mem::take(&mut train.burnt) as Money;
            train.trip = Some(Trip { steam, ..*trip });
        }
        let mut tally = self.tally.clone();
        for ((cargo, from), trip) in paid {
            let (units, money) = (trip.units, trip.paid);
            if let Some((index, _)) = serves
                .iter()
                .find(|(index, _)| self.sites[*index].accepts(cargo))
            {
                self.sites[*index].take(cargo, f64::from(units));
            }
            self.cash += money;
            self.books.last_mut().expect("a year is open").earned[cargo.index()] += money;
            train.year.earned += money;
            train.total.earned += money;
            for month in [&mut train.month, &mut self.month] {
                month.carried += units;
                month.earned += money;
            }
            let load = Delivery {
                cargo,
                units,
                from,
                to: station,
                distance: trip.distance,
                seconds: trip.seconds,
            };
            let counts = tally.note(self, &load);
            self.events.push(Event::Paid {
                train: id,
                load,
                money,
                counts,
            });
        }
        self.tally = tally;
    }

    /// Whether another stop of the route than `here` takes `cargo` from `origin`.
    fn wanted<'a>(
        &self,
        mut route: impl Iterator<Item = &'a Stop>,
        here: StationId,
        cargo: Cargo,
        origin: Option<&Station>,
    ) -> bool {
        route.any(|stop| {
            stop.station != here && self.takes(&self.stations[&stop.station], cargo, origin)
        })
    }

    /// Loads what a second allows. Returns whether anything came aboard.
    fn load(&mut self, train: &mut Train, id: StationId) -> bool {
        let Some(station) = self.stations.get(&id) else {
            return false;
        };
        let mut room = LOADING;
        let before = station.waiting;
        let mut waiting = before;
        for cargo in Cargo::ALL {
            if waiting[cargo.index()] < 1.0
                || !self.wanted(train.route.iter(), id, cargo, Some(station))
            {
                continue;
            }
            for (wagon, slot) in train.wagons.iter().zip(&mut train.loads) {
                let units = match slot {
                    None if wagon.carries(cargo) => 0,
                    Some(load) if load.cargo == cargo && load.origin == id => load.units,
                    _ => continue,
                };
                let more = room
                    .min(Wagon::CAPACITY - units)
                    .min(waiting[cargo.index()] as u32);
                if more == 0 {
                    continue;
                }
                *slot = Some(Load {
                    cargo,
                    units: units + more,
                    origin: id,
                    since: self.tick,
                });
                waiting[cargo.index()] -= f64::from(more);
                room -= more;
            }
        }
        let station = self.stations.get_mut(&id).expect("known station");
        station.waiting = waiting;
        if room == LOADING {
            return false;
        }
        // The places the station serves have so much more fetched, each its part.
        for cargo in Cargo::ALL {
            let units = before[cargo.index()] - waiting[cargo.index()];
            let part = |(index, share): &(usize, f64)| match self.sites[*index].makes() {
                Some((made, amount)) if made == cargo => amount * share,
                _ => 0.0,
            };
            let parts: Vec<f64> = station.serves.iter().map(part).collect();
            let all: f64 = parts.iter().sum();
            for ((index, _), part) in station.serves.iter().zip(parts) {
                if units > 0.0 && part > 0.0 {
                    self.sites[*index].service.fetch(units * part / all);
                }
            }
        }
        true
    }

    /// Whether the train still waits here for a full load.
    fn should_fill(&self, train: &Train, station: StationId) -> bool {
        let Some(from) = self.stations.get(&station) else {
            return false;
        };
        let asked = train
            .route
            .iter()
            .any(|stop| stop.station == station && stop.full_load);
        asked
            && train.wagons.iter().zip(&train.loads).any(|(wagon, load)| {
                let full = load.is_some_and(|load| load.units >= Wagon::CAPACITY);
                let comes = |cargo: Cargo| {
                    wagon.carries(cargo)
                        && self.wanted(train.route.iter(), station, cargo, Some(from))
                        && from
                            .serves
                            .iter()
                            .any(|(index, _)| self.sites[*index].offers(cargo))
                };
                !full && Cargo::ALL.into_iter().any(comes)
            })
    }

    /// A second of production: what the sites make reaches the stations that serve them.
    fn trade_second(&mut self) {
        let seconds = MONTH as f64 / f64::from(TICKS_PER_SECOND);
        let fetched = self.fetched();
        let mut comes = Vec::with_capacity(self.stations.len());
        for station in self.stations.values() {
            let mut amounts = PerCargo::default();
            for (index, share) in &station.serves {
                let site = &self.sites[*index];
                if let Some((cargo, amount)) = site.makes() {
                    let part = self.part(&fetched, station, *index, cargo);
                    amounts[cargo.index()] += amount * share * part / seconds;
                }
            }
            comes.push(amounts);
        }
        // Goods made from deliveries leave the industry's store as fast as they are handled.
        let mut moves = Vec::new();
        for (id, station) in &self.stations {
            for (index, _) in &station.serves {
                let site = &self.sites[*index];
                let Some(recipe) = site.kind.recipe() else {
                    continue;
                };
                let cargo = recipe.makes;
                let ready = site.made[cargo.index()].min(f64::from(LOADING));
                let part = self.part(&fetched, station, *index, cargo);
                let room = (ROOM - station.waiting[cargo.index()]).max(0.0);
                moves.push((*id, *index, cargo, (ready * part).min(room)));
            }
        }
        for (id, index, cargo, units) in moves {
            self.sites[index].made[cargo.index()] -= units;
            let station = self.stations.get_mut(&id).expect("known station");
            station.waiting[cargo.index()] += units;
        }
        for (station, comes) in self.stations.values_mut().zip(comes) {
            for (cargo, comes) in Cargo::ALL.into_iter().zip(comes) {
                let amount = &mut station.waiting[cargo.index()];
                *amount = (*amount - *amount * cargo.spoils() / seconds + comes).min(ROOM);
            }
        }
    }

    fn close_month(&mut self) {
        for (id, train) in &mut self.trains {
            let steam = self.steam.get(id).copied().unwrap_or(0.0) as Money;
            let spent = steam + train.engine.upkeep();
            train.month.spent += spent;
            self.month.spent += spent;
        }
        traffic::close_month(self);
        for (index, site) in self.sites.iter_mut().enumerate() {
            let (before, custom) = (site.growth().sum(), site.service.custom);
            site.service.close_month();
            let growth = site.growth().sum();
            site.service.change(growth);
            let quarters = |custom: f64| (custom * 4.0 + 1e-9).floor();
            if quarters(site.service.custom) > quarters(custom) && custom >= 1.0 {
                self.events.push(Event::Grown { site: index });
            }
            if growth < 0.0 && before >= 0.0 {
                self.events.push(Event::Neglected { site: index });
            }
        }
        let year = self.books.last_mut().expect("a year is open");
        for (id, train) in &mut self.trains {
            let steam = self.steam.remove(id).unwrap_or(0.0) as Money;
            year.steam += steam;
            let upkeep = train.engine.upkeep();
            year.upkeep += upkeep;
            train.year.spent += steam + upkeep;
            train.total.spent += steam + upkeep;
            self.cash -= steam + upkeep;
        }
        // What a train sold this month burnt is written off.
        self.steam.clear();
        let track: f64 = self
            .network
            .segments
            .values()
            .map(|segment| segment.length())
            .sum();
        let upkeep = (track * TRACK_UPKEEP) as Money
            + STATION_UPKEEP * self.stations.len() as Money
            + OFFICE;
        year.upkeep += upkeep;
        self.cash -= upkeep;

        self.months_in_debt = if self.cash < 0 {
            self.months_in_debt + 1
        } else {
            0
        };
        let months = self.tick / MONTH;
        if self.months_in_debt > PATIENCE || self.cash < DEBT_LIMIT {
            self.end(Outcome::Bankrupt);
            return;
        }
        if self.months_in_debt > 0 {
            let months_left = PATIENCE + 1 - self.months_in_debt;
            self.events.push(Event::InDebt { months_left });
        }
        let mut tally = self.tally.clone();
        tally.close_month(self);
        self.tally = tally;
        if self.outcome == Outcome::Open {
            // Who is in debt has not met it, whatever was carried.
            if self.standing().is_met() && self.cash >= 0 {
                self.end(Outcome::Won);
            } else if months >= u64::from(self.scenario.years) * 12 {
                self.end(Outcome::TooLate);
                return;
            }
        }
        if months.is_multiple_of(12) {
            let profit = self.books.last().map_or(0, Year::profit);
            self.events.push(Event::NewYear {
                year: self.date().0,
                profit,
            });
            self.books.push(Year::default());
            for train in self.trains.values_mut() {
                train.year = Account::default();
            }
        }
    }

    fn end(&mut self, outcome: Outcome) {
        self.outcome = outcome;
        self.events.push(Event::Ended(outcome));
    }

    /// What the company would fetch: money, and trains and track at what they cost.
    #[must_use]
    pub fn worth(&self) -> Money {
        let trains: Money = self
            .trains
            .values()
            .map(|train| price_of(train.make().0, train.make().1))
            .sum();
        let track: Money = self
            .network
            .segments
            .values()
            .map(|segment| segment.price)
            .sum();
        // Signals are small change.
        self.cash + trains + track
    }

    /// The state in 64 bits: equal for equal sessions, on every platform.
    #[must_use]
    pub fn hash(&self) -> u64 {
        let mut hasher = Hasher::default();
        hasher.word(self.seed);
        hasher.word(self.tick);
        hasher.word(self.cash as u64);
        hasher.word(self.profit() as u64);
        hasher.word(self.outcome as u64);
        self.tally.digest(&mut hasher);
        hasher.word(self.orders.len() as u64);
        hasher.real(self.land.water_level());
        self.network.digest(&mut hasher);
        for site in &self.sites {
            hasher.real(site.at.x);
            hasher.real(site.at.y);
            let kept = site.made.iter().chain(&site.stock);
            kept.for_each(|amount| hasher.real(*amount));
            site.service.digest(&mut hasher);
        }
        for (id, station) in &self.stations {
            hasher.word(u64::from(id.0));
            station
                .waiting
                .iter()
                .for_each(|amount| hasher.real(*amount));
        }
        for (id, train) in &self.trains {
            hasher.word(u64::from(id.0));
            hasher.real(self.steam.get(id).copied().unwrap_or(0.0));
            train.digest(&mut hasher);
        }
        hasher.finish()
    }

    /// The index of the first site of `kind`.
    #[must_use]
    pub fn find(&self, kind: SiteKind) -> Option<usize> {
        self.sites.iter().position(|site| site.kind == kind)
    }
}

impl Train {
    /// The station it stands in, if it does.
    #[must_use]
    pub fn standing_at(&self) -> Option<StationId> {
        match self.doing {
            Doing::Standing { station, .. } => Some(station),
            Doing::Travelling => None,
        }
    }
}
