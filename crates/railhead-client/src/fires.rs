//! Where smoke rises, and how much of it: engines by how hard they work, works by how busy they
//! are, houses by their fires.
use std::collections::BTreeMap;

use glam::{DVec2, Mat4, Vec3};
use railhead_sim::places::{Site, SiteKind};
use railhead_sim::track::TrainId;
use railhead_sim::world::World;

use crate::ground::scatter;
use crate::smoke::{Breath, Kind};

/// Metres between two beats of the exhaust: four to a turn of the driving wheels.
const BEAT: f64 = 2.6;
/// The most beats one sees apart in a second.
const BEATS: f64 = 9.0;
/// Where the kit's engine has its cylinders and its safety valve.
const CYLINDER: Vec3 = Vec3::new(3.4, 0.9, 1.7);
const VALVE: Vec3 = Vec3::new(-1.6, 4.4, 0.0);
/// Nobody sees the smoke of a hearth from farther away.
const HOMELY: f32 = 1_300.0;

/// Chimneys of the kit's works, where their smoke leaves them.
fn stacks(kind: SiteKind) -> &'static [(Kind, [f32; 3])] {
    match kind {
        SiteKind::Town => &[],
        SiteKind::Forest => &[(Kind::Hearth, [-15.5, 8.2, -11.0])],
        SiteKind::Sawmill => &[(Kind::Stack, [-12.0, 19.6, 9.8])],
        SiteKind::Mine => &[(Kind::Stack, [-19.0, 17.8, -11.0])],
        SiteKind::Works => &[
            (Kind::Stack, [-16.5, 27.2, 3.2]),
            (Kind::Stack, [-11.0, 23.2, 3.2]),
            (Kind::Blaze, [6.0, 17.2, 9.0]),
            (Kind::Blaze, [17.0, 17.2, 9.0]),
        ],
        SiteKind::Colliery => &[(Kind::Stack, [21.5, 23.6, -15.0])],
    }
}

/// The chimney of each of [`crate::kit::HOUSES`].
const HEARTHS: [Vec3; 6] = [
    Vec3::new(-4.2, 9.0, 0.0),
    Vec3::new(-4.2, 11.6, 0.0),
    Vec3::new(5.2, 9.2, 0.0),
    Vec3::new(0.0, 10.0, 0.0),
    Vec3::new(3.6, 12.6, -1.2),
    Vec3::new(-2.6, 12.0, -1.2),
];

/// How busy a place is, from nothing to one: what digs and fells is never quite still, what needs
/// deliveries is until they come.
#[must_use]
pub fn bustle(site: &Site) -> f32 {
    let share = match (site.makes(), site.kind.recipe()) {
        (Some((_, makes)), _) => 0.35 + 0.65 * site.service.fetched() / (0.6 * makes.max(1.0)),
        (None, Some(recipe)) => site.service.brought(recipe.from) / 45.0,
        (None, None) => 0.0,
    };
    share.min(1.0) as f32
}

/// An engine as it is drawn now.
pub struct Run {
    /// How far it has gone, in metres.
    pub travel: f64,
    pub pose: Mat4,
    /// Where its smoke comes out if it is in a tunnel.
    pub outlet: Option<Vec3>,
}

/// The fire of an engine.
struct Engine {
    /// How far it had gone at its last beat.
    beat: f64,
    /// Its chimney then.
    at: Vec3,
    /// How hard it works, from nothing to one.
    effort: f32,
    speed: f64,
    tick: u64,
    /// Seconds until it breathes where it stands.
    wait: f32,
    beats: u32,
}

struct Chimney {
    kind: Kind,
    at: Vec3,
    site: usize,
    wait: f32,
}

pub struct Fires {
    /// Where the smoke of the kit's engine leaves it.
    chimney: Vec3,
    engines: BTreeMap<TrainId, Engine>,
    chimneys: Vec<Chimney>,
    breaths: Vec<Breath>,
}

impl Fires {
    #[must_use]
    pub fn new(chimney: Vec3) -> Self {
        Self {
            chimney,
            engines: BTreeMap::new(),
            chimneys: Vec::new(),
            breaths: Vec::new(),
        }
    }

    /// Adds the chimneys of the works `site`, which stands at `place`.
    pub fn build(&mut self, site: usize, kind: SiteKind, place: Mat4) {
        for (kind, at) in stacks(kind) {
            self.light(*kind, place.transform_point3(Vec3::from(*at)), site);
        }
    }

    /// Adds the chimney of a house at `place`, the kit's `house`-th, in the town `site`.
    pub fn settle(&mut self, site: usize, house: usize, place: Mat4) {
        self.light(Kind::Hearth, place.transform_point3(HEARTHS[house]), site);
    }

    fn light(&mut self, kind: Kind, at: Vec3, site: usize) {
        let wait = 3.0 * scatter(DVec2::new(at.x.into(), at.z.into()));
        self.chimneys.push(Chimney {
            kind,
            at,
            site,
            wait,
        });
    }

    /// The smoke of the engine of the train `id` as it runs, for `seconds`.
    pub fn stoke(&mut self, sim: &World, id: TrainId, run: &Run, seconds: f32) {
        let train = &sim.trains[&id];
        let Run {
            travel,
            pose,
            outlet,
        } = *run;
        let top = pose.transform_point3(self.chimney);
        let engine = self.engines.entry(id).or_insert(Engine {
            beat: travel,
            at: top,
            effort: 0.3,
            speed: train.speed,
            tick: sim.tick,
            wait: 0.0,
            beats: 0,
        });
        if seconds <= 0.0 {
            return;
        }
        let speeds_up = train.speed > engine.speed + 1e-4;
        if sim.tick != engine.tick {
            let (leg, along) = train.locate(&sim.network, train.front);
            let climb = sim.network.segments[&leg.segment].profile.gradient(along);
            let climb = if leg.forward { climb } else { -climb };
            let wanted = if speeds_up {
                1.0
            } else if train.speed < engine.speed - 1e-4 {
                0.0
            } else {
                2.0 * train.engine.strain(train.mass(), climb).clamp(0.0, 0.5) as f32
            };
            engine.effort += (wanted - engine.effort) * (1.0 - (-1.6 * seconds).exp());
            (engine.speed, engine.tick) = (train.speed, sim.tick);
        }
        let from = std::mem::replace(&mut engine.at, top);
        engine.wait -= seconds;
        if let Some(at) = outlet {
            // Some of it finds its way.
            engine.beat = travel;
            if engine.wait <= 0.0 {
                engine.wait = 0.45;
                self.breaths.push(Breath::up(Kind::Smoke, at));
            }
            return;
        }
        if train.speed < 0.2 {
            engine.beat = travel;
            if engine.wait <= 0.0 {
                let valve = scatter(DVec2::new(sim.tick as f64, f64::from(id.0))) > 0.7;
                let at = if valve {
                    pose.transform_point3(VALVE)
                } else {
                    top
                };
                engine.wait = if valve { 1.3 } else { 0.7 };
                self.breaths.push(Breath::up(Kind::Wisp, at));
            }
            return;
        }
        let far = travel - engine.beat;
        // It was set over to another track, or the game ran on unseen.
        if far.abs() > 40.0 {
            engine.beat = travel;
            return;
        }
        let apart = BEAT.max(train.speed / BEATS);
        let count = (far.abs() / apart) as usize;
        for index in 0..count {
            engine.beats += 1;
            let share = 1.0 - (far.abs() - apart * (index + 1) as f64) / far.abs();
            let at = from.lerp(top, share as f32);
            let kind = if engine.effort > 0.5 && !engine.beats.is_multiple_of(3) {
                Kind::Smoke
            } else if engine.effort > 0.12 {
                Kind::Steam
            } else if engine.beats.is_multiple_of(3) {
                Kind::Wisp
            } else {
                continue;
            };
            self.breaths.push(Breath::up(kind, at));
            if speeds_up && train.speed < 4.5 {
                for side in [-1.0, 1.0] {
                    let way = Vec3::new(0.35, -0.12, side);
                    self.breaths.push(Breath {
                        kind: Kind::Jet,
                        at: pose.transform_point3(CYLINDER * Vec3::new(1.0, 1.0, side)),
                        way: pose.transform_vector3(way).normalize(),
                    });
                }
            }
        }
        engine.beat += apart * count as f64 * far.signum();
    }

    /// Goes on for `seconds` with every chimney, as one sees it from `eye`; what is due is added.
    pub fn burn(&mut self, sim: &World, eye: Vec3, seconds: f32) {
        self.engines.retain(|id, _| sim.trains.contains_key(id));
        for chimney in &mut self.chimneys {
            chimney.wait -= seconds;
            if chimney.wait > 0.0 {
                continue;
            }
            let homely = chimney.kind == Kind::Hearth;
            let busy = match sim.sites[chimney.site].kind {
                SiteKind::Town => 1.0,
                _ => bustle(&sim.sites[chimney.site]),
            };
            let apart = match chimney.kind {
                Kind::Hearth => 1.7,
                Kind::Blaze => 0.22,
                _ => 0.34,
            };
            chimney.wait = apart / busy.max(0.25);
            if busy > 0.02 && (!homely || chimney.at.distance(eye) < HOMELY) {
                self.breaths.push(Breath::up(chimney.kind, chimney.at));
            }
        }
    }

    /// What was let out since the last time.
    pub fn take(&mut self) -> impl Iterator<Item = Breath> {
        std::mem::take(&mut self.breaths).into_iter()
    }
}
