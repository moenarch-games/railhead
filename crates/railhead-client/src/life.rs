//! Life on the map, by the game's own numbers: as many people on a platform as wait there, who board and leave with the
//! trains; the staff of the stations; who works at the pits, the works and in the woods, more where more is done; people on
//! the lanes of the towns; carts; and the animals of the pastures, which look up when a train goes by.
use std::collections::{BTreeMap, HashMap};

use glam::{DVec2, DVec3, Mat4, Quat, Vec3};
use railhead_sim::cargo::{Cargo, Wagon};
use railhead_sim::geometry::perp;
use railhead_sim::places::{Site, SiteKind};
use railhead_sim::track::{Network, StationId, TrainId};
use railhead_sim::train::{Doing, ENGINE_LENGTH, Train, WAGON_LENGTH};
use railhead_sim::world::World;
use render_engine::world::World as Drawn;

use crate::farmland::{Crop, Farmland, Lane};
use crate::fires::bustle;
use crate::folk::{Actor, Folk, LARGE, Poses, Prop, upright};
use crate::ground::scatter;
use crate::quay::{EDGE, Quay};

/// The most people a station shows waiting.
const CROWD: usize = 150;
/// Metres a second: at leisure, and when a train stands there.
const STROLL: f64 = 1.45;
const HURRY: f64 = 3.6;
/// How far a train is heard by the animals beside the line.
const HEARD: f64 = 110.0;

const TRAVELLERS: [&str; 11] = [
    "gentleman",
    "clerk",
    "elder",
    "farmer",
    "labourer",
    "lady",
    "matron",
    "maid",
    "countrywoman",
    "boy",
    "girl",
];
/// What people do who wait.
const WAITING: [&str; 7] = ["stand", "shift", "wait", "hips", "arms", "talk", "look"];

/// Numbers that look like chance, one after the other.
struct Luck(u32);

impl Luck {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(1);
        scatter(DVec2::new(f64::from(self.0), 77.0))
    }

    fn of<'a>(&mut self, names: &[&'a str]) -> &'a str {
        let index = (self.next() * names.len() as f32) as usize;
        names[index.min(names.len() - 1)]
    }
}

/// What somebody on a platform is about.
enum Errand {
    /// On the way to their place.
    Coming,
    Waiting,
    /// At the door of a coach, or on the way there.
    Queuing(DVec3),
    /// Into the coach.
    Boarding(DVec3),
    /// Out of a coach once their turn has come, to the way out.
    Leaving(f32),
}

struct Traveller {
    actor: Actor,
    errand: Errand,
    /// Their place: which of the platform's spots.
    spot: usize,
    /// Seconds until they do something else.
    bored: f32,
    has_luggage: bool,
    luggage: Prop,
}

/// Somebody who takes something along a line, there and back.
struct Carter {
    actor: Actor,
    /// How they go with it, and what the kit calls it.
    motion: &'static str,
    thing: &'static str,
    ends: [DVec3; 2],
    goes_to: usize,
    rest: f32,
    load: Prop,
}

impl Carter {
    fn new(folk: &Folk, who: &str, thing: &'static str, ends: [DVec3; 2], luck: f32) -> Self {
        let motion = if thing == "trunk" { "carry" } else { "barrow" };
        let way = (ends[1] - ends[0]).normalize_or(DVec3::X);
        let at = ends[0].lerp(ends[1], f64::from(luck));
        Self {
            actor: Actor::new(folk, who, at, DVec2::new(way.x, way.z), luck),
            motion,
            thing,
            ends,
            goes_to: 1,
            rest: 0.0,
            load: Prop::default(),
        }
    }

    fn live(&mut self, stage: &mut Stage, is_free: bool) {
        self.rest -= stage.seconds;
        if self.rest > 0.0 || !is_free {
            self.actor.play("stand", 0.0);
        } else {
            self.actor.play(self.motion, 1.35);
            let metres = 1.35 * f64::from(stage.seconds);
            if self
                .actor
                .go(self.ends[self.goes_to], metres, stage.seconds)
            {
                self.goes_to = 1 - self.goes_to;
                self.rest = 4.0 + 6.0 * stage.luck.next();
            }
        }
        self.actor
            .show(stage.world, stage.poses, stage.eye, stage.seconds);
        let place = upright(self.actor.at, self.actor.heading, self.actor.size);
        let load = stage.folk.thing(self.thing, place);
        // Nobody holds a trunk while they rest.
        let is_held = self.motion == "barrow" || self.actor.is_at(self.motion);
        self.load
            .show(stage.world, is_held.then_some(load), stage.eye);
    }

    fn remove(&mut self, world: &mut Drawn) {
        self.actor.hide(world);
        self.load.show(world, None, Vec3::ZERO);
    }
}

/// A platform with its people.
struct Platform {
    quay: Quay,
    spots: Vec<(f64, f64)>,
    travellers: Vec<Traveller>,
    porter: Carter,
}

/// A station with its people.
struct Station {
    /// What it looked like when they came.
    shape: Vec<(railhead_sim::track::SegmentId, bool, i64)>,
    platforms: Vec<Platform>,
    guard: Actor,
    cart: Option<Cart>,
}

/// A horse and cart on the way between two places, or waiting at one.
struct Cart {
    /// The way: from the station on.
    way: Vec<DVec3>,
    /// How far along it, and which way.
    along: f64,
    outward: bool,
    rest: f32,
    rolled: f64,
    heading: DVec2,
    horse: Actor,
    carter: Actor,
    parts: [Prop; 3],
}

/// Somebody at work at an industry.
enum Worker {
    /// At one place, with one movement.
    Busy(Actor, &'static str),
    Carting(Carter),
}

/// Somebody on the lanes of a town.
struct Walker {
    actor: Actor,
    gait: &'static str,
    way: Vec<DVec3>,
    next: usize,
    rest: f32,
}

struct Animal {
    actor: Actor,
    /// The field it is on.
    field: usize,
    goes: Option<DVec3>,
    bored: f32,
    /// Seconds it goes on looking after a train.
    startled: f32,
    in_way: bool,
}

/// What a step needs, and what everybody is shown with.
struct Stage<'a> {
    world: &'a mut Drawn,
    folk: &'a Folk,
    sim: &'a World,
    poses: &'a mut Poses,
    luck: &'a mut Luck,
    eye: Vec3,
    seconds: f32,
}

/// All of them.
pub struct Life {
    folk: Folk,
    poses: Poses,
    luck: Luck,
    stations: BTreeMap<StationId, Station>,
    works: Vec<(usize, Vec<Worker>)>,
    walkers: Vec<Walker>,
    herds: Vec<Animal>,
    /// How many passengers each train had when it was seen last.
    aboard: HashMap<TrainId, u32>,
}

/// On the ground at `at`.
fn on_ground(sim: &World, at: DVec2) -> DVec3 {
    DVec3::new(at.x, sim.land.height(at), at.y)
}

fn flat(at: DVec3) -> DVec2 {
    DVec2::new(at.x, at.z)
}

impl Life {
    #[must_use]
    pub fn new(folk: Folk) -> Self {
        Self {
            folk,
            poses: Poses::default(),
            luck: Luck(0),
            stations: BTreeMap::new(),
            works: Vec::new(),
            walkers: Vec::new(),
            herds: Vec::new(),
            aboard: HashMap::new(),
        }
    }

    /// Takes everybody off the map.
    pub fn clear(&mut self, world: &mut Drawn) {
        for (_, mut station) in std::mem::take(&mut self.stations) {
            station.remove(world);
        }
        for worker in self.works.drain(..).flat_map(|(_, workers)| workers) {
            worker.remove(world);
        }
        for mut walker in self.walkers.drain(..) {
            walker.actor.hide(world);
        }
        for mut animal in self.herds.drain(..) {
            animal.actor.hide(world);
        }
        self.aboard.clear();
    }

    /// Peoples the map of `sim`, all but its stations.
    pub fn settle(&mut self, sim: &World, farmland: &Farmland) {
        self.luck = Luck(sim.sites.len() as u32);
        for (index, site) in sim.sites.iter().enumerate() {
            if site.kind == SiteKind::Town {
                self.walkers
                    .extend(townsfolk(&self.folk, &mut self.luck, sim, site, farmland));
            } else {
                self.works.push((index, Vec::new()));
            }
        }
        self.herds = herds(&self.folk, &mut self.luck, sim, farmland);
    }

    /// Fits the stations and the pastures to the railway as it is now.
    pub fn lay(&mut self, world: &mut Drawn, sim: &World, lanes: &[Lane], farmland: &Farmland) {
        let shape = |station: &railhead_sim::world::Station| {
            let platforms = station.platforms.iter().map(|platform| {
                let length = sim.network.segments[&platform.segment].length();
                (platform.segment, platform.left, (length * 8.0) as i64)
            });
            platforms.collect::<Vec<_>>()
        };
        let known = std::mem::take(&mut self.stations);
        for (id, mut station) in known {
            if sim
                .stations
                .get(&id)
                .is_some_and(|now| shape(now) == station.shape)
            {
                self.stations.insert(id, station);
            } else {
                station.remove(world);
            }
        }
        for (id, station) in &sim.stations {
            if self.stations.contains_key(id) || station.platforms.is_empty() {
                continue;
            }
            let made = Station::new(
                &self.folk,
                &mut self.luck,
                sim,
                station,
                shape(station),
                lanes,
                farmland,
            );
            self.stations.insert(*id, made);
        }
        let mut tracks: Vec<DVec2> = Vec::new();
        for segment in sim.network.segments.values() {
            let count = (segment.length() / 12.0).ceil() as usize;
            let places = (0..=count).map(|i| segment.length() * i as f64 / count as f64);
            tracks.extend(
                places
                    .filter(|s| !segment.is_tunnel(*s))
                    .map(|s| segment.path.at(s).0),
            );
        }
        for animal in &mut self.herds {
            let at = flat(animal.actor.at);
            animal.in_way = tracks.iter().any(|track| track.distance(at) < 13.0);
        }
    }

    /// Lets everybody live for `seconds`, and shows them as they are seen from `eye`.
    pub fn live(
        &mut self,
        world: &mut Drawn,
        sim: &World,
        farmland: &Farmland,
        eye: Vec3,
        seconds: f32,
    ) {
        let mut stage = Stage {
            world,
            folk: &self.folk,
            sim,
            poses: &mut self.poses,
            luck: &mut self.luck,
            eye,
            seconds,
        };
        for (id, station) in &mut self.stations {
            station.live(&mut stage, *id, &self.aboard);
        }
        self.aboard = sim
            .trains
            .iter()
            .map(|(id, train)| (*id, passengers(train)))
            .collect();
        for (site, workers) in &mut self.works {
            work(&mut stage, &sim.sites[*site], workers);
        }
        for walker in &mut self.walkers {
            walker.live(&mut stage);
        }
        let trains: Vec<DVec2> = sim
            .trains
            .values()
            .filter(|train| train.speed > 2.0)
            .flat_map(|train| {
                [0.0, train.length() / 2.0].map(|behind| {
                    let (leg, along) = train.locate(&sim.network, (train.front - behind).max(0.0));
                    sim.network.segments[&leg.segment].path.at(along).0
                })
            })
            .collect();
        for animal in &mut self.herds {
            animal.live(&mut stage, farmland, &trains);
        }
    }

    /// Where animals are.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn herds(&self) -> impl Iterator<Item = DVec2> {
        self.herds.iter().map(|animal| flat(animal.actor.at))
    }

    /// How many people wait on the platforms of a station as they are drawn.
    #[cfg(test)]
    fn waiting(&self, station: StationId) -> usize {
        let platforms = &self.stations[&station].platforms;
        let travellers = platforms.iter().flat_map(|platform| &platform.travellers);
        travellers
            .filter(|t| !matches!(t.errand, Errand::Boarding(_) | Errand::Leaving(_)))
            .count()
    }
}

fn passengers(train: &Train) -> u32 {
    let loads = train.loads.iter().flatten();
    loads
        .filter(|load| load.cargo == Cargo::Passengers)
        .map(|load| load.units)
        .sum()
}

/// The middles of the coaches of `train`, from its front.
fn coaches<'a>(network: &'a Network, train: &'a Train) -> impl Iterator<Item = DVec2> + 'a {
    let wagons = train.wagons.iter().enumerate();
    wagons
        .filter(|(_, wagon)| **wagon == Wagon::Coach)
        .map(|(index, _)| {
            let behind = ENGINE_LENGTH + WAGON_LENGTH * (index as f64 + 0.5);
            let (leg, along) = train.locate(network, (train.front - behind).max(0.0));
            network.segments[&leg.segment].path.at(along).0
        })
}

impl Station {
    fn new(
        folk: &Folk,
        luck: &mut Luck,
        sim: &World,
        station: &railhead_sim::world::Station,
        shape: Vec<(railhead_sim::track::SegmentId, bool, i64)>,
        lanes: &[Lane],
        farmland: &Farmland,
    ) -> Self {
        let platforms: Vec<Platform> = station
            .platforms
            .iter()
            .enumerate()
            .map(|(index, platform)| {
                let segment = &sim.network.segments[&platform.segment];
                let quay = Quay::new(segment, platform.left, index == 0);
                let salt = luck.next();
                let spots = quay.spots(|spot| {
                    f64::from(scatter(DVec2::new(spot as f64, f64::from(salt) * 9_000.0)))
                });
                let reach = ((quay.to - quay.from) / 2.0 - 4.0).min(34.0);
                let ends = [-reach, reach].map(|off| {
                    let along = (quay.house + off).clamp(quay.from + 2.0, quay.to - 2.0);
                    quay.floor(along, 1.95)
                });
                let porter = Carter::new(folk, "porter", "barrow", ends, luck.next());
                Platform {
                    quay,
                    spots,
                    travellers: Vec::new(),
                    porter,
                }
            })
            .collect();
        let quay = &platforms[0].quay;
        let along = quay.house + 3.6;
        let guard = Actor::new(
            folk,
            "guard",
            quay.floor(along, 1.2),
            quay.ahead(along),
            luck.next(),
        );
        let cart = Cart::new(folk, luck, sim, quay, lanes, farmland);
        Self {
            shape,
            platforms,
            guard,
            cart,
        }
    }

    fn remove(&mut self, world: &mut Drawn) {
        for platform in &mut self.platforms {
            platform.porter.remove(world);
            for mut traveller in platform.travellers.drain(..) {
                traveller.remove(world);
            }
        }
        self.guard.hide(world);
        if let Some(cart) = &mut self.cart {
            cart.remove(world);
        }
    }

    fn live(&mut self, stage: &mut Stage, id: StationId, aboard: &HashMap<TrainId, u32>) {
        let sim = stage.sim;
        let station = &sim.stations[&id];
        let mut leaves = false;
        // Who stands here, on which platform.
        let mut standing: Vec<Option<(TrainId, &Train)>> = vec![None; self.platforms.len()];
        for (train_id, train) in &sim.trains {
            let is_here = matches!(train.doing, Doing::Standing { station, .. } if station == id);
            let has_left = train.speed > 0.0 && train.speed < 6.0;
            if !is_here && !has_left {
                continue;
            }
            let (leg, _) = train.locate(&sim.network, train.front);
            let on = station
                .platforms
                .iter()
                .position(|p| p.segment == leg.segment);
            if let Some(on) = on.filter(|_| is_here) {
                standing[on] = Some((*train_id, train));
            }
            leaves |= on.is_some() && has_left;
        }
        let wanted = (station.waiting[Cargo::Passengers.index()] as usize).min(CROWD);
        let count = self.platforms.len();
        let is_empty = self
            .platforms
            .iter()
            .all(|platform| platform.travellers.is_empty());
        for (index, platform) in self.platforms.iter_mut().enumerate() {
            let share = (wanted + count - 1 - index) / count;
            platform.live(stage, share, standing[index], aboard, is_empty);
        }
        if leaves {
            self.guard.play("wave", 0.0);
        } else if standing.iter().any(Option::is_some) {
            self.guard.play("look", 0.0);
        } else {
            self.guard.play("arms", 0.0);
        }
        self.guard
            .show(stage.world, stage.poses, stage.eye, stage.seconds);
        if let Some(cart) = &mut self.cart {
            cart.live(stage);
        }
    }
}

impl Platform {
    /// Has `wanted` people wait here, now that `train` stands beside it or none does.
    fn live(
        &mut self,
        stage: &mut Stage,
        wanted: usize,
        train: Option<(TrainId, &Train)>,
        aboard: &HashMap<TrainId, u32>,
        is_new: bool,
    ) {
        let quay = &self.quay;
        let network = &stage.sim.network;
        // The coaches' doors along the platform.
        let mut doors: Vec<DVec3> = Vec::new();
        if let Some((id, train)) = train {
            for middle in coaches(network, train) {
                let (along, _) = quay.find(middle);
                let own = [-4.2, 0.0, 4.2].map(|off| along + off);
                let own = own
                    .into_iter()
                    .filter(|along| (quay.from..quay.to).contains(along));
                doors.extend(own.map(|along| quay.floor(along, EDGE)));
            }
            // Who came with it gets out.
            let came = aboard
                .get(&id)
                .copied()
                .unwrap_or(0)
                .saturating_sub(passengers(train));
            for index in 0..(came as usize).min(CROWD) {
                let Some(door) = doors.get(index * 7 % doors.len().max(1)) else {
                    break;
                };
                let who = stage.luck.of(&TRAVELLERS);
                let away = -quay.ahead(quay.house);
                self.travellers.push(Traveller {
                    actor: Actor::new(stage.folk, who, *door, away, stage.luck.next()),
                    errand: Errand::Leaving(index as f32 * 0.16),
                    spot: usize::MAX,
                    bored: 0.0,
                    has_luggage: false,
                    luggage: Prop::default(),
                });
            }
        }
        let is_waiting = |traveller: &Traveller| {
            matches!(
                traveller.errand,
                Errand::Coming | Errand::Waiting | Errand::Queuing(_)
            )
        };
        let now = self.travellers.iter().filter(|t| is_waiting(t)).count();
        let nearest = |at: DVec3| {
            let far = |door: &&DVec3| door.distance_squared(at);
            doors
                .iter()
                .min_by(|a, b| far(a).total_cmp(&far(b)))
                .copied()
        };
        // Some have boarded, or given up.
        for _ in wanted..now {
            let far = |traveller: &Traveller| match (&traveller.errand, nearest(traveller.actor.at))
            {
                (_, Some(door)) => door.distance(traveller.actor.at),
                (Errand::Coming, None) => 0.0,
                (_, None) => traveller.actor.at.distance(quay.door()),
            };
            let waiting = self.travellers.iter_mut().filter(|t| is_waiting(t));
            let Some(next) = waiting.min_by(|a, b| far(a).total_cmp(&far(b))) else {
                break;
            };
            next.errand = match nearest(next.actor.at) {
                Some(door) => Errand::Boarding(door + dvec(quay.ahead(quay.house)) * 1.3),
                None => Errand::Leaving(0.0),
            };
            next.has_luggage = false;
        }
        // More have come. They walk from the door, unless nobody saw them come.
        for index in now..wanted {
            let taken = |spot: usize| self.travellers.iter().any(|t| t.spot == spot);
            let Some(spot) = (0..self.spots.len()).find(|spot| !taken(*spot)) else {
                break;
            };
            let (along, near) = self.spots[spot];
            let at = quay.floor(along, near);
            let who = stage.luck.of(&TRAVELLERS);
            let is_there = is_new || index >= now + 6;
            let from = if is_there { at } else { quay.door() };
            let turn = f64::from(stage.luck.next() - 0.5) * 1.9;
            let ahead = DVec2::from_angle(turn).rotate(quay.ahead(along));
            let is_child = matches!(who, "boy" | "girl");
            self.travellers.push(Traveller {
                actor: Actor::new(stage.folk, who, from, ahead, stage.luck.next()),
                errand: if is_there {
                    Errand::Waiting
                } else {
                    Errand::Coming
                },
                spot,
                bored: 8.0 * stage.luck.next(),
                has_luggage: !is_child && stage.luck.next() < 0.3,
                luggage: Prop::default(),
            });
        }
        // Who will find a seat goes to a door.
        if let Some((_, train)) = train.filter(|_| !doors.is_empty()) {
            let seats: u32 = train
                .wagons
                .iter()
                .zip(&train.loads)
                .filter(|(wagon, _)| **wagon == Wagon::Coach)
                .map(|(_, load)| Wagon::CAPACITY - load.map_or(0, |load| load.units))
                .sum();
            let queuing = |t: &&mut Traveller| matches!(t.errand, Errand::Queuing(_));
            let queue = self.travellers.iter_mut().filter(queuing).count();
            let free = (seats as usize).saturating_sub(queue);
            let idle = |t: &&mut Traveller| matches!(t.errand, Errand::Waiting | Errand::Coming);
            for (index, traveller) in self
                .travellers
                .iter_mut()
                .filter(idle)
                .take(free)
                .enumerate()
            {
                let door = nearest(traveller.actor.at).expect("there are doors");
                let ahead = dvec(quay.ahead(quay.house));
                let along = DVec3::new(-ahead.z, 0.0, ahead.x);
                // Beside the door and behind each other.
                let place = (index % 3) as f64 - 1.0;
                let back = 0.5 + 0.55 * (index / 3 % 4) as f64;
                traveller.errand = Errand::Queuing(door - ahead * back + along * place * 0.62);
                traveller.has_luggage = false;
            }
        }
        let is_taken = train.is_some();
        for traveller in &mut self.travellers {
            traveller.live(stage, quay, &self.spots, is_taken);
        }
        self.travellers.retain_mut(|traveller| {
            let is_gone = traveller.actor.at.y == f64::NEG_INFINITY;
            if is_gone {
                traveller.remove(stage.world);
            }
            !is_gone
        });
        self.porter.live(stage, !is_taken);
    }
}

fn dvec(way: DVec2) -> DVec3 {
    DVec3::new(way.x, 0.0, way.y)
}

impl Traveller {
    fn remove(&mut self, world: &mut Drawn) {
        self.actor.hide(world);
        self.luggage.show(world, None, Vec3::ZERO);
    }

    /// One who is through a door is marked by being nowhere.
    fn live(&mut self, stage: &mut Stage, quay: &Quay, spots: &[(f64, f64)], is_taken: bool) {
        let seconds = stage.seconds;
        let gone = |actor: &mut Actor| actor.at.y = f64::NEG_INFINITY;
        let step = |actor: &mut Actor, to: DVec3, speed: f64| {
            let gait = if speed > 2.6 {
                "jog"
            } else if speed > 1.9 {
                "brisk"
            } else {
                "walk"
            };
            let there = actor.go(to, speed * f64::from(seconds), seconds);
            if !there {
                actor.play(gait, speed as f32);
            }
            there
        };
        self.bored -= seconds;
        match &mut self.errand {
            Errand::Coming => {
                let (along, near) = spots[self.spot];
                if step(&mut self.actor, quay.floor(along, near), STROLL) {
                    self.errand = Errand::Waiting;
                    self.bored = 0.0;
                }
            }
            Errand::Waiting => {
                let (along, _) = spots[self.spot];
                if self.bored <= 0.0 {
                    self.bored = 5.0 + 14.0 * stage.luck.next();
                    let motion = stage.luck.of(&WAITING);
                    self.actor.play(motion, 0.0);
                    let turn = f64::from(stage.luck.next() - 0.5) * 1.9;
                    self.actor.heading = DVec2::from_angle(turn).rotate(quay.ahead(along));
                }
                if is_taken {
                    self.actor.turn(quay.ahead(along), seconds);
                }
            }
            Errand::Queuing(place) => {
                let place = *place;
                if step(&mut self.actor, place, 2.1) {
                    self.actor.play("shift", 0.0);
                    self.actor.turn(quay.ahead(quay.house), seconds);
                }
            }
            Errand::Boarding(place) => {
                let place = *place;
                if step(&mut self.actor, place, HURRY) {
                    gone(&mut self.actor);
                    return;
                }
            }
            Errand::Leaving(wait) => {
                *wait -= seconds;
                if *wait > 0.0 {
                    return;
                }
                if step(&mut self.actor, quay.door(), 1.7) {
                    gone(&mut self.actor);
                    return;
                }
            }
        }
        self.actor
            .show(stage.world, stage.poses, stage.eye, seconds);
        let is_down = self.has_luggage && matches!(self.errand, Errand::Waiting);
        let luggage = is_down.then(|| {
            let (along, near) = spots[self.spot];
            let at = quay.floor(along + 0.75, near - 0.1);
            let place = upright(at, quay.ahead(along), LARGE * 0.92);
            stage.folk.thing("luggage", place)
        });
        self.luggage.show(stage.world, luggage, stage.eye);
    }
}

/// The way from where `lane` begins to the middle of its town, lane by lane.
fn homeward(farmland: &Farmland, lane: usize) -> Vec<DVec2> {
    let lanes = &farmland.lanes;
    let mut way = vec![lanes[lane].to, lanes[lane].from];
    let mut at = lane;
    // A lane begins on one that was there before it.
    while let Some(next) = lanes[..at].iter().rposition(|other| {
        other.distance(lanes[at].from) < 0.05 && other.from.distance(lanes[at].from) > 0.05
    }) {
        way.push(lanes[next].from);
        at = next;
    }
    way
}

/// Who is about in a town: more in a large one.
fn townsfolk(
    folk: &Folk,
    luck: &mut Luck,
    sim: &World,
    town: &Site,
    farmland: &Farmland,
) -> Vec<Walker> {
    let own: Vec<usize> = (0..farmland.lanes.len())
        .filter(|index| {
            let door = farmland.lanes[*index].to;
            town.houses
                .iter()
                .any(|house| house.at.distance(door) < 8.0)
        })
        .collect();
    if own.is_empty() {
        return Vec::new();
    }
    let count = (town.population() / 110.0).clamp(4.0, 26.0) as usize;
    (0..count)
        .map(|_| {
            let mut door = || own[(luck.next() * 0.999 * own.len() as f32) as usize];
            let (a, b) = (door(), door());
            let mut way = homeward(farmland, a);
            way.extend(homeward(farmland, b).into_iter().rev());
            let way: Vec<DVec3> = way.into_iter().map(|at| on_ground(sim, at)).collect();
            let who = luck.of(&TRAVELLERS);
            let gait = match who {
                "boy" | "girl" => "skip",
                "elder" | "lady" | "matron" => "stroll",
                _ => "walk",
            };
            let begin = (luck.next() * 0.999 * (way.len() - 1) as f32) as usize;
            let at = way[begin].lerp(way[begin + 1], luck.next().into());
            Walker {
                actor: Actor::new(folk, who, at, DVec2::X, luck.next()),
                gait,
                way,
                next: begin + 1,
                rest: 0.0,
            }
        })
        .collect()
}

impl Walker {
    fn live(&mut self, stage: &mut Stage) {
        self.rest -= stage.seconds;
        if self.rest > 0.0 {
            self.actor.play("talk", 0.0);
        } else {
            let pace = match self.gait {
                "skip" => 1.5,
                "stroll" => 1.0,
                _ => 1.45,
            };
            self.actor.play(self.gait, pace);
            let to = self.way[self.next];
            if self
                .actor
                .go(to, f64::from(pace * stage.seconds), stage.seconds)
            {
                self.next += 1;
                if self.next == self.way.len() {
                    self.way.reverse();
                    self.next = 1;
                    self.rest = 6.0 + 20.0 * stage.luck.next();
                }
            }
            // The land is not as straight as the way.
            self.actor.at.y = stage.sim.land.height(flat(self.actor.at));
        }
        self.actor
            .show(stage.world, stage.poses, stage.eye, stage.seconds);
    }
}

impl Cart {
    fn new(
        folk: &Folk,
        luck: &mut Luck,
        sim: &World,
        quay: &Quay,
        lanes: &[Lane],
        farmland: &Farmland,
    ) -> Option<Self> {
        let yard = flat(quay.beside(quay.house, 19.0));
        let lane = lanes.iter().find(|lane| lane.from.distance(yard) < 3.0)?;
        let mut way = vec![lane.from, lane.to];
        // On into the town, as its people go.
        let on = farmland
            .lanes
            .iter()
            .position(|other| other.distance(lane.to) < 0.05);
        if let Some(on) = on {
            way.extend(homeward(farmland, on).into_iter().skip(1));
        }
        let crosses = way.windows(2).any(|pair| {
            let count = (pair[0].distance(pair[1]) / 3.0).ceil() as usize;
            (0..=count).any(|i| {
                let at = pair[0].lerp(pair[1], i as f64 / count.max(1) as f64);
                let segments = sim.network.segments.values();
                at.distance(lane.from) > 6.0
                    && segments.into_iter().any(|s| s.path.nearest(at).1 < 6.0)
            })
        });
        if crosses {
            way.truncate(1);
            way.push(way[0] + quay.heading(quay.house) * 0.5);
        }
        let heading = (way[1] - way[0]).normalize_or(DVec2::X);
        let way: Vec<DVec3> = way.into_iter().map(|at| on_ground(sim, at)).collect();
        Some(Self {
            along: 0.0,
            outward: true,
            rest: 10.0 * luck.next(),
            rolled: 0.0,
            heading,
            horse: Actor::new(folk, "horse", way[0], heading, luck.next()),
            carter: Actor::new(folk, "farmer", way[0], heading, luck.next()),
            way,
            parts: Default::default(),
        })
    }

    fn remove(&mut self, world: &mut Drawn) {
        self.horse.hide(world);
        self.carter.hide(world);
        for part in &mut self.parts {
            part.show(world, None, Vec3::ZERO);
        }
    }

    fn live(&mut self, stage: &mut Stage) {
        const PACE: f64 = 1.55;
        let sim = stage.sim;
        let length: f64 = self.way.windows(2).map(|p| p[0].distance(p[1])).sum();
        self.rest -= stage.seconds;
        let is_going = self.rest <= 0.0 && length > 3.0;
        if is_going {
            let step = PACE * f64::from(stage.seconds);
            self.along += if self.outward { step } else { -step };
            self.rolled += step;
            if !(0.0..=length).contains(&self.along) {
                self.along = self.along.clamp(0.0, length);
                self.outward = !self.outward;
                self.rest = 16.0 + 14.0 * stage.luck.next();
            }
        }
        // Its place, and the way it looks: where it will be soon.
        let place = |along: f64| {
            let mut left = along.clamp(0.0, length);
            for pair in self.way.windows(2) {
                let long = pair[0].distance(pair[1]);
                if left <= long && long > 0.0 {
                    return flat(pair[0].lerp(pair[1], left / long));
                }
                left -= long;
            }
            flat(*self.way.last().expect("a way has two ends"))
        };
        let at = place(self.along);
        if is_going {
            let ahead = place(self.along + if self.outward { 4.0 } else { -4.0 }) - at;
            if ahead.length() > 0.5 {
                let angle = self.heading.angle_to(ahead);
                let most = f64::from(stage.seconds) * 1.1;
                self.heading = DVec2::from_angle(angle.clamp(-most, most)).rotate(self.heading);
            }
        }
        let size = f64::from(LARGE);
        let front = at + self.heading * 2.55 * size;
        let [low, high] = [at, front].map(|at| on_ground(sim, at));
        let tilt = (high - low).normalize_or(DVec3::X).y.asin() as f32;
        let turn = Quat::from_rotation_y(self.heading.x.atan2(self.heading.y) as f32)
            * Quat::from_rotation_x(-tilt);
        let body = Mat4::from_scale_rotation_translation(Vec3::splat(LARGE), turn, low.as_vec3());
        let spin =
            Quat::from_rotation_x((self.rolled / (0.7 * size) % std::f64::consts::TAU) as f32);
        let wheel =
            |x: f32| body * Mat4::from_rotation_translation(spin, Vec3::new(x, 0.70, -0.05));
        let things = [
            ("cart", body),
            ("wheel", wheel(-0.86)),
            ("wheel", wheel(0.86)),
        ];
        for (part, (name, place)) in self.parts.iter_mut().zip(things) {
            part.show(stage.world, Some(stage.folk.thing(name, place)), stage.eye);
        }
        (self.horse.at, self.horse.heading) = (high, self.heading);
        let beside = at + self.heading * 3.0 * size + perp(self.heading) * 1.25;
        (self.carter.at, self.carter.heading) = (on_ground(sim, beside), self.heading);
        if is_going {
            self.horse.play("Walk", PACE as f32);
            self.carter.play("walk", PACE as f32);
        } else {
            self.horse.play("Idle", 0.0);
            self.carter.play("arms", 0.0);
        }
        self.horse
            .show(stage.world, stage.poses, stage.eye, stage.seconds);
        self.carter
            .show(stage.world, stage.poses, stage.eye, stage.seconds);
    }
}

/// A place to work: who, with what movement, where in the works' own frame and which way they look; a second place makes
/// it a way with a barrow.
struct Post(&'static str, &'static str, [f64; 2], [f64; 2]);

/// The places to work at the kit's works, the ones first taken first. The second pair is the way they look, or the other
/// end of a barrow's way.
fn posts(kind: SiteKind) -> &'static [Post] {
    match kind {
        SiteKind::Town => &[],
        SiteKind::Forest => &[
            Post("woodman", "chop", [-22.0, 2.0], [-1.0, 0.3]),
            Post("woodman", "chop", [-3.5, -20.0], [0.2, -1.0]),
            Post("labourer", "barrow", [-2.0, 7.5], [-6.0, -4.0]),
            Post("woodman", "saw", [0.4, -7.0], [1.0, 0.0]),
            Post("woodman", "chop", [-9.0, 21.0], [-0.4, 1.0]),
            Post("labourer", "carry", [1.0, 20.0], [15.0, 17.5]),
            Post("woodman", "saw", [2.2, 5.6], [1.0, -0.4]),
            Post("woodman", "chop", [20.0, -21.0], [0.7, -0.7]),
        ],
        SiteKind::Sawmill => &[
            Post("labourer", "carry", [9.0, -1.2], [9.0, 9.0]),
            Post("smith", "dig", [-1.5, 15.2], [0.0, -1.0]),
            Post("labourer", "saw", [6.0, -5.6], [0.0, -1.0]),
            Post("labourer", "barrow", [-1.0, 7.0], [19.0, 9.5]),
            Post("woodman", "chop", [-6.0, -17.6], [0.0, -1.0]),
            Post("labourer", "carry", [18.0, -2.0], [18.0, 7.5]),
        ],
        SiteKind::Mine => &[
            Post("miner", "pick", [4.6, -7.5], [1.0, -0.1]),
            Post("miner", "barrow", [-2.0, 11.0], [10.5, 5.5]),
            Post("miner", "dig", [-9.0, 10.8], [0.0, 1.0]),
            Post("miner", "pick", [7.0, 1.6], [0.8, -0.6]),
            Post("miner", "barrow", [-9.5, 6.5], [-1.5, 22.0]),
            Post("smith", "dig", [16.0, 17.0], [-0.4, 1.0]),
            Post("miner", "pick", [6.5, -19.0], [1.0, -0.2]),
        ],
        SiteKind::Works => &[
            Post("smith", "dig", [3.9, 17.6], [1.0, 0.0]),
            Post("smith", "dig", [14.8, 18.0], [1.0, 0.0]),
            Post("smith", "barrow", [3.0, 23.0], [21.5, 23.0]),
            Post("smith", "dig", [8.2, 19.2], [-1.0, 0.0]),
            Post("smith", "dig", [-10.5, 18.8], [1.0, 0.2]),
            Post("labourer", "carry", [24.5, -6.5], [22.8, 6.0]),
            Post("smith", "dig", [19.3, 17.4], [-1.0, 0.0]),
        ],
        SiteKind::Colliery => &[
            Post("miner", "dig", [-14.0, 19.0], [-1.0, 0.3]),
            Post("miner", "barrow", [-11.0, 2.5], [5.5, 3.0]),
            Post("miner", "pick", [-3.2, -13.2], [0.2, -1.0]),
            Post("miner", "barrow", [3.0, 17.5], [-9.0, 15.5]),
            Post("miner", "dig", [-20.0, 14.8], [0.0, 1.0]),
            Post("smith", "dig", [-8.0, 20.4], [0.0, 1.0]),
            Post("miner", "pick", [2.5, -16.0], [-0.3, -1.0]),
        ],
    }
}

impl Worker {
    fn remove(self, world: &mut Drawn) {
        match self {
            Self::Busy(mut actor, _) => actor.hide(world),
            Self::Carting(mut carter) => carter.remove(world),
        }
    }
}

/// Lets as many work at `site` as there is work for.
fn work(stage: &mut Stage, site: &Site, workers: &mut Vec<Worker>) {
    let sim = stage.sim;
    let posts = posts(site.kind);
    let grown = (site.service.custom / 2.0).clamp(0.6, 1.2) as f32;
    // Two keep the place while nothing is fetched or brought.
    let busy = 0.35 + 0.65 * bustle(site);
    let wanted = (posts.len() as f32 * busy * grown).round().max(2.0) as usize;
    let wanted = wanted.min(posts.len());
    // The kit's front is its x.
    let place =
        |[x, z]: [f64; 2]| on_ground(sim, site.at + site.facing * x + perp(site.facing) * z);
    while workers.len() > wanted {
        workers.pop().expect("there are more").remove(stage.world);
    }
    while workers.len() < wanted {
        let Post(who, motion, at, other) = &posts[workers.len()];
        let luck = stage.luck.next();
        workers.push(match *motion {
            "barrow" | "carry" => {
                let ends = [place(*at), place(*other)];
                let thing = match (*motion, site.kind) {
                    ("carry", _) => "trunk",
                    (_, SiteKind::Mine) => "barrow-ore",
                    (_, SiteKind::Colliery | SiteKind::Works) => "barrow-coal",
                    _ => "barrow-dust",
                };
                Worker::Carting(Carter::new(stage.folk, who, thing, ends, luck))
            }
            _ => {
                let way = site.facing * other[0] + perp(site.facing) * other[1];
                let actor = Actor::new(stage.folk, who, place(*at), way.normalize(), luck);
                Worker::Busy(actor, motion)
            }
        });
    }
    let is_busy = bustle(site) > 0.05;
    for worker in workers {
        match worker {
            Worker::Busy(actor, motion) => {
                actor.play(if is_busy { motion } else { "arms" }, 0.0);
                actor.show(stage.world, stage.poses, stage.eye, stage.seconds);
            }
            Worker::Carting(carter) => {
                carter.live(stage, is_busy);
                carter.actor.at.y = sim.land.height(flat(carter.actor.at));
            }
        }
    }
}

/// The animals of the pastures: cows, sheep or horses, each field its own.
fn herds(folk: &Folk, luck: &mut Luck, sim: &World, farmland: &Farmland) -> Vec<Animal> {
    let mut herds = Vec::new();
    for (index, field) in farmland.fields.iter().enumerate() {
        if field.crop != Crop::Pasture || luck.next() > 0.62 {
            continue;
        }
        let (names, count): (&[&str], f32) = match luck.next() {
            share if share < 0.48 => (&["cow", "cow", "cow-brown"], 4.0 + 6.0 * luck.next()),
            share if share < 0.84 => (&["sheep"], 8.0 + 9.0 * luck.next()),
            _ => (&["horse"], 2.0 + 2.0 * luck.next()),
        };
        // They keep together.
        let mut place = |reach: f64| {
            let off = DVec2::new(luck.next().into(), luck.next().into()) * 2.0 - 1.0;
            off * (field.half - 8.0).max(DVec2::ZERO) * reach
        };
        let middle = place(0.6);
        let places: Vec<DVec2> = (0..count as usize).map(|_| middle + place(0.5)).collect();
        for local in places {
            let most = field.half - 7.0;
            let at = field.place(local.clamp(-most, most));
            let who = luck.of(names);
            let heading = DVec2::from_angle(f64::from(luck.next()) * 6.3);
            let actor = Actor::new(folk, who, on_ground(sim, at), heading, luck.next());
            herds.push(Animal {
                actor,
                field: index,
                goes: None,
                bored: 12.0 * luck.next(),
                startled: 0.0,
                in_way: false,
            });
        }
    }
    herds
}

impl Animal {
    fn live(&mut self, stage: &mut Stage, farmland: &Farmland, trains: &[DVec2]) {
        if self.in_way {
            self.actor.hide(stage.world);
            return;
        }
        let seconds = stage.seconds;
        let at = flat(self.actor.at);
        let is_seen = self.actor.at.as_vec3().distance(stage.eye) < 300.0;
        self.bored -= seconds;
        self.startled -= seconds;
        if is_seen {
            let near = trains.iter().find(|train| train.distance(at) < HEARD);
            // One lifts its head sooner than another, and lying down it stays there.
            let is_minded = !self.actor.is_at("Rest") && self.goes.is_none();
            if near.is_some()
                && is_minded
                && self.startled < -20.0
                && stage.luck.next() < 2.0 * seconds
            {
                self.startled = 5.0 + 5.0 * stage.luck.next();
                self.actor.play("Idle", 0.0);
            }
            if let (true, Some(train)) = (self.startled > 0.0, near) {
                // It looks after the train, turning a little.
                let way = (*train - at).normalize_or(DVec2::X);
                if self.actor.heading.dot(way) < 0.5 {
                    self.actor.turn(way, seconds * 0.12);
                }
                self.actor
                    .show(stage.world, stage.poses, stage.eye, seconds);
                return;
            }
        }
        if let Some(to) = self.goes {
            let speed = if self.actor.size > 1.0 && self.actor.at.y.is_finite() {
                1.25
            } else {
                1.0
            };
            self.actor.play("Walk", speed as f32);
            // An animal turns in a curve.
            let way = (flat(to) - at).normalize_or(DVec2::X);
            self.actor.turn(way, seconds * 0.22);
            let step = self.actor.heading * speed * f64::from(seconds);
            self.actor.at = on_ground(stage.sim, at + step);
            if flat(to).distance(at) < 1.5 || self.bored < -25.0 {
                self.goes = None;
                self.bored = 0.0;
            }
        } else if self.bored <= 0.0 {
            self.bored = 9.0 + 22.0 * stage.luck.next();
            let motion = match stage.luck.next() {
                luck if luck < 0.62 => "Eat",
                luck if luck < 0.74 => "Idle",
                luck if luck < 0.84 => "LookAround",
                _ => "Walk",
            };
            if motion == "Walk" {
                let field = &farmland.fields[self.field];
                let off = DVec2::from_angle(f64::from(stage.luck.next()) * 6.3) * 9.0;
                let most = field.half - 7.0;
                let to = field.place((field.local(at) + off).clamp(-most, most));
                self.goes = Some(on_ground(stage.sim, to));
                self.bored = 0.0;
            } else {
                self.actor.play(motion, 0.0);
            }
        }
        self.actor
            .show(stage.world, stage.poses, stage.eye, seconds);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit;
    use railhead_sim::autoplay::Manager;
    use railhead_sim::replay::Session;
    use railhead_sim::scenario::Scenario;

    /// A game some months on, with everybody on its map.
    fn peopled(world: &mut Drawn) -> (Session, Farmland, Life) {
        let mut session = Session::new(10, Scenario::FIRST_PAYING_LINE);
        let mut manager = Manager::default();
        for tick in 0..6 * railhead_sim::world::MONTH {
            if tick % 200 == 0 {
                manager.manage(&mut session);
            }
            session.world.tick();
        }
        let sim = &session.world;
        let farmland = Farmland::new(&sim.land, &sim.sites);
        let folk = Folk::new(world, &kit::read(kit::PEOPLE).unwrap()).unwrap();
        let mut life = Life::new(folk);
        life.settle(sim, &farmland);
        life.lay(world, sim, &[], &farmland);
        (session, farmland, life)
    }

    #[test]
    fn as_many_wait_on_the_platforms_as_the_station_says() {
        let mut world = Drawn::mirrored();
        let (mut session, farmland, mut life) = peopled(&mut world);
        let mut most = 0;
        for _ in 0..1_200 {
            session.world.tick();
            let sim = &session.world;
            life.live(&mut world, sim, &farmland, Vec3::Y * 200.0, 1.0 / 30.0);
            for (id, station) in &sim.stations {
                let waiting = station.waiting[Cargo::Passengers.index()] as usize;
                assert_eq!(life.waiting(*id), waiting.min(CROWD));
                most = most.max(waiting);
            }
        }
        assert!(most > 5, "nobody waits anywhere");
        life.clear(&mut world);
        assert!(life.stations.is_empty() && life.herds.is_empty());
    }

    #[test]
    fn everybody_the_game_names_is_in_the_kit() {
        let mut world = Drawn::mirrored();
        let folk = Folk::new(&mut world, &kit::read(kit::PEOPLE).unwrap()).unwrap();
        let mut poses = Poses::default();
        let posts = SiteKind::ALL.into_iter().flat_map(posts);
        let works = posts.map(|Post(who, motion, ..)| (*who, *motion));
        let travellers = TRAVELLERS
            .into_iter()
            .flat_map(|who| WAITING.map(|motion| (who, motion)));
        let gaits = ["walk", "stroll", "skip", "brisk", "jog", "barrow", "wave"];
        let others = gaits.map(|gait| ("porter", gait));
        let herd = ["cow", "cow-brown", "sheep", "horse"].into_iter();
        let herd =
            herd.flat_map(|who| ["Idle", "Eat", "LookAround", "Walk"].map(|motion| (who, motion)));
        for (who, motion) in works.chain(travellers).chain(others).chain(herd) {
            let mut actor = Actor::new(&folk, who, DVec3::ZERO, DVec2::X, 0.4);
            actor.play(motion, 1.0);
            actor.show(&mut world, &mut poses, Vec3::Y * 90.0, 0.1);
            assert!(actor.is_at(motion));
        }
        let loads = ["barrow", "barrow-ore", "barrow-coal", "barrow-dust"];
        for thing in ["cart", "wheel", "trunk", "luggage"]
            .into_iter()
            .chain(loads)
        {
            let _ = folk.thing(thing, Mat4::IDENTITY);
        }
    }
}
