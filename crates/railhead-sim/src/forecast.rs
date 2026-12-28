//! What a train would do on a line, reckoned without running it: how long it takes, what steam it
//! burns and what it would be paid. The player compares engines by it, and so does the script.

use serde::{Deserialize, Serialize};

use crate::cargo::{Cargo, Wagon};
use crate::dispatch;
use crate::survey::Money;
use crate::track::{Leg, Network, StationId};
use crate::train::{
    BRAKING, CREEP, Engine, MAX_WAGONS, SURE, curve_speed, length_of, mass_of, resistance,
};
use crate::world::World;

/// How far apart a line is looked at, in metres.
pub const PACED: f64 = 10.0;

/// The rails of a line at every [`PACED`] metres: how high, and how curved.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Course {
    pub heights: Vec<f64>,
    pub curvatures: Vec<f64>,
}

/// One way over a line.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Run {
    pub seconds: f64,
    pub steam: Money,
    /// The slowest it goes away from its ends, in metres a second.
    pub slowest: f64,
}

/// A journey there with a full load and back again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Journey {
    pub there: Run,
    pub back: Run,
    /// What the full loads are paid, both ways if there is something to carry both ways.
    pub paid: Money,
}

impl Course {
    /// About how long it is, in metres.
    #[must_use]
    pub fn length(&self) -> f64 {
        self.heights.len() as f64 * PACED
    }

    /// What a train climbs on it one way, in metres.
    #[must_use]
    pub fn climb(&self) -> f64 {
        let steps = self.heights.windows(2);
        steps.map(|step| (step[1] - step[0]).max(0.0)).sum()
    }

    /// The steepest climb a train of `length` ever has under it, as the slope between its ends.
    #[must_use]
    pub fn steepest(&self, length: f64) -> f64 {
        let behind = ((length / PACED) as usize).max(1);
        let far = behind as f64 * PACED;
        let pairs = self.heights.iter().zip(self.heights.iter().skip(behind));
        pairs
            .map(|(tail, front)| (front - tail) / far)
            .fold(0.0, f64::max)
    }

    /// Whether a train of `mass` gets going again wherever a signal may stop it.
    #[must_use]
    pub fn is_climbed(&self, engine: Engine, mass: f64, length: f64) -> bool {
        engine.strain(mass, self.steepest(length)) < SURE
    }

    /// The most wagons full of the heaviest cargo that `engine` surely gets along it.
    #[must_use]
    pub fn hauls(&self, engine: Engine) -> usize {
        let heaviest = Cargo::ALL
            .into_iter()
            .max_by(|a, b| a.mass().total_cmp(&b.mass()));
        let gets_up = |count: &usize| {
            let wagons = vec![Wagon::Hopper; *count];
            let mass = mass_of(engine, &wagons, heaviest);
            self.is_climbed(engine, mass, length_of(*count))
        };
        (1..=MAX_WAGONS).rev().find(gets_up).unwrap_or(0)
    }

    #[must_use]
    pub fn reversed(&self) -> Self {
        let back = |list: &[f64]| list.iter().rev().copied().collect();
        Self {
            heights: back(&self.heights),
            curvatures: back(&self.curvatures),
        }
    }

    /// Runs a train of `mass` and `length` from a stand to a stand.
    #[must_use]
    pub fn run(&self, engine: Engine, mass: f64, length: f64) -> Run {
        let count = self.heights.len();
        if count < 2 {
            return Run::default();
        }
        // The train feels the slope under all of it, and keeps to the curve until its tail is out.
        let behind = (length / PACED) as usize;
        let mut allowed: Vec<f64> = (0..count)
            .map(|index| {
                let under = &self.curvatures[index.saturating_sub(behind)..=index];
                let curve = under.iter().copied().fold(0.0, f64::max);
                curve_speed(curve).min(engine.top_speed())
            })
            .collect();
        allowed[count - 1] = 0.0;
        for index in (0..count - 1).rev() {
            let next = allowed[index + 1];
            allowed[index] = allowed[index].min((next * next + 2.0 * BRAKING * PACED).sqrt());
        }
        let mut run = Run {
            slowest: f64::INFINITY,
            ..Run::default()
        };
        let (mut speed, mut steam) = (0.0f64, 0.0);
        for index in 1..count {
            let tail = index.saturating_sub(behind.max(1));
            let slope =
                (self.heights[index] - self.heights[tail]) / ((index - tail) as f64 * PACED);
            let against = resistance(mass, slope, speed);
            let free = speed * speed + 2.0 * (engine.pull(speed) - against) / mass * PACED;
            // One that is too heavy creeps.
            let next = free.max(CREEP * CREEP).sqrt().min(allowed[index].max(0.4));
            let gained = (next * next - speed * speed) / 2.0 * mass;
            let force = (gained / PACED + against).clamp(0.0, engine.pull(speed));
            steam += engine.steam_price(force, PACED);
            run.seconds += PACED / ((speed + next) / 2.0).max(0.4);
            speed = next;
            if (20..count - 20).contains(&index) {
                run.slowest = run.slowest.min(speed);
            }
        }
        run.steam = steam as Money;
        run
    }

    /// The journey of a train of `engine` and `wagons` full of `cargo` between places `distance`
    /// metres apart.
    #[must_use]
    pub fn journey(
        &self,
        engine: Engine,
        wagons: &[Wagon],
        cargo: Cargo,
        distance: f64,
    ) -> Journey {
        let full = mass_of(engine, wagons, Some(cargo));
        let both = cargo == Cargo::Passengers;
        let empty = mass_of(engine, wagons, both.then_some(cargo));
        let length = length_of(wagons.len());
        let there = self.run(engine, full, length);
        let back = self.reversed().run(engine, empty, length);
        let units = Wagon::CAPACITY * wagons.len() as u32;
        let mut paid = cargo.payment(units, distance, there.seconds);
        if both {
            paid += cargo.payment(units, distance, back.seconds);
        }
        Journey { there, back, paid }
    }
}

impl World {
    /// The line from one station to another as a train would take it now, if track leads there.
    #[must_use]
    pub fn course(&self, from: StationId, to: StationId) -> Option<Course> {
        self.course_on(&self.network, from, to)
    }

    /// The same on a railway as it would be.
    pub(crate) fn course_on(
        &self,
        network: &Network,
        from: StationId,
        to: StationId,
    ) -> Option<Course> {
        let mut course = Course::default();
        for leg in self.legs_on(network, from, to)? {
            let segment = &network.segments[&leg.segment];
            let count = (segment.length() / PACED).round().max(1.0) as usize;
            for index in 0..count {
                let along = segment.length() * (index as f64 + 0.5) / count as f64;
                let along = if leg.forward {
                    along
                } else {
                    segment.length() - along
                };
                course.heights.push(segment.profile.height(along));
                course.curvatures.push(segment.path.curvature(along).abs());
            }
        }
        Some(course)
    }

    /// The track a train takes from one station to another, if some leads there.
    pub(crate) fn legs(&self, from: StationId, to: StationId) -> Option<Vec<Leg>> {
        self.legs_on(&self.network, from, to)
    }

    pub(crate) fn legs_on(
        &self,
        network: &Network,
        from: StationId,
        to: StationId,
    ) -> Option<Vec<Leg>> {
        let platforms = &self.stations.get(&from)?.platforms;
        let starts: Vec<Leg> = platforms
            .iter()
            .map(|platform| platform.segment)
            .filter(|segment| network.segments.contains_key(segment))
            .flat_map(|segment| [true, false].map(|forward| Leg { segment, forward }))
            .collect();
        dispatch::route(network, &starts, to)
    }
}
