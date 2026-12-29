//! The farmland round the towns: fields between hedges and what grows on them, and the             .map(|lane| lane.nearest(door))s from
//! door to door. For looks alone; track goes through it as it likes.
use glam::DVec2;
use railhead_sim::geometry::perp;
use railhead_sim::places::{Site, SiteKind, YARD};
use railhead_sim::terrain::Terrain;

use crate::ground::scatter;

/// What grows on a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Crop {
    /// Grass, for the animals.
    Pasture,
    Ripe,
    Green,
    Stubble,
    Plough,
    Roots,
}

impl Crop {
    pub const SOWN: [Self; 5] = [
        Self::Ripe,
        Self::Green,
        Self::Stubble,
        Self::Plough,
        Self::Roots,
    ];

    /// What the kit calls it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Pasture => "pasture",
            Self::Ripe => "ripe",
            Self::Green => "green",
            Self::Stubble => "stubble",
            Self::Plough => "plough",
            Self::Roots => "roots",
        }
    }

    fn drawn(luck: f32) -> Self {
        let shares = [
            (0.36, Self::Pasture),
            (0.53, Self::Ripe),
            (0.70, Self::Green),
            (0.79, Self::Stubble),
            (0.90, Self::Plough),
        ];
        let found = shares.iter().find(|(share, _)| luck < *share);
        found.map_or(Self::Roots, |(_, crop)| *crop)
    }
}

/// A field, its sides on its hedges.
#[derive(Clone, Debug)]
pub struct Field {
    pub middle: DVec2,
    /// The way its longer sides run.
    pub along: DVec2,
    /// From the middle to its sides, along and across.
    pub half: DVec2,
    pub crop: Crop,
}

/// How far a crop keeps from the hedge.
pub const HEADLAND: f64 = 3.2;

impl Field {
    /// `at` from its middle, along and across.
    #[must_use]
    pub fn local(&self, at: DVec2) -> DVec2 {
        let from = at - self.middle;
        DVec2::new(from.dot(self.along), from.dot(perp(self.along)))
    }

    /// The place `local` from its middle.
    #[must_use]
    pub fn place(&self, local: DVec2) -> DVec2 {
        self.middle + self.along * local.x + perp(self.along) * local.y
    }

    /// Whether `at` lies on it, `margin` metres from its sides.
    #[must_use]
    pub fn holds(&self, at: DVec2, margin: f64) -> bool {
        self.local(at).abs().cmple(self.half - margin).all()
    }

    fn corners(&self) -> [DVec2; 4] {
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|(x, y)| self.place(self.half * DVec2::new(x, y)))
    }
}

/// A way people and carts take: straight pieces.
#[derive(Clone, Debug, PartialEq)]
pub struct Lane {
    pub from: DVec2,
    pub to: DVec2,
    /// Half its width.
    pub half: f64,
}

impl Lane {
    /// Its place nearest to `at`.
    #[must_use]
    pub fn nearest(&self, at: DVec2) -> DVec2 {
        let way = self.to - self.from;
        let share = (at - self.from).dot(way) / way.length_squared().max(1e-9);
        self.from + way * share.clamp(0.0, 1.0)
    }

    #[must_use]
    pub fn distance(&self, at: DVec2) -> f64 {
        at.distance(self.nearest(at))
    }
}

/// The fields and the lanes of a map.
#[derive(Clone, Debug, Default)]
pub struct Farmland {
    pub fields: Vec<Field>,
    pub lanes: Vec<Lane>,
}

/// A field's length and width, more or less.
const SIZE: DVec2 = DVec2::new(118.0, 76.0);
/// How far from a town its fields begin and end.
const REACH: (f64, f64) = (70.0, 760.0);
/// How far from its middle a house has its front door.
const DOOR: f64 = 6.5;

impl Farmland {
    #[must_use]
    pub fn new(land: &Terrain, sites: &[Site]) -> Self {
        let towns = || sites.iter().filter(|site| site.kind == SiteKind::Town);
        let mut fields: Vec<Field> = Vec::new();
        for town in towns() {
            for field in around(town) {
                let clear = fields.iter().all(|other| {
                    let reach = other.half.length() + field.half.length();
                    other.middle.distance(field.middle) > reach || !overlap(other, &field)
                });
                if clear && is_farmed(land, sites, &field) {
                    fields.push(field);
                }
            }
        }
        Self {
            fields,
            lanes: towns().flat_map(lanes_of).collect(),
        }
    }
}

/// The fields a town would have on level ground, in rows as wide as they happen to be.
fn around(town: &Site) -> impl Iterator<Item = Field> + '_ {
    let salt = town.at.round();
    let luck = move |x: i64, y: i64, more: f64| {
        scatter(DVec2::new(x as f64, y as f64) * 3.7 + salt + more)
    };
    let row = move |y: i64| (y as f64 + 0.36 * f64::from(luck(0, y, 11.0)) - 0.18) * SIZE.y;
    let rows = (REACH.1 / SIZE.y) as i64 + 1;
    let columns = (REACH.1 / SIZE.x) as i64 + 1;
    (-rows..rows).flat_map(move |y| {
        let shift = f64::from(luck(0, y, 23.0)) * SIZE.x;
        let side =
            move |x: i64| (x as f64 + 0.3 * f64::from(luck(x, y, 31.0)) - 0.15) * SIZE.x + shift;
        (-columns - 1..columns).filter_map(move |x| {
            let (low, high) = (
                DVec2::new(side(x), row(y)),
                DVec2::new(side(x + 1), row(y + 1)),
            );
            let middle = low.midpoint(high);
            let far = middle.length();
            // Fewer the farther from the town.
            let kept = 1.0 - 0.45 * ((far - 200.0) / (REACH.1 - 200.0)).clamp(0.0, 1.0);
            let wanted = (REACH.0..REACH.1).contains(&far) && f64::from(luck(x, y, 41.0)) < kept;
            wanted.then(|| Field {
                middle: town.at + town.facing * middle.x + perp(town.facing) * middle.y,
                along: town.facing,
                half: (high - low) / 2.0,
                crop: Crop::drawn(luck(x, y, 53.0)),
            })
        })
    })
}

/// Whether two fields lie on each other, by more than their hedges.
fn overlap(a: &Field, b: &Field) -> bool {
    let apart = |one: &Field, other: &Field| {
        [one.along, perp(one.along)].into_iter().any(|axis| {
            let span = |field: &Field| {
                let corners = field.corners().map(|corner| corner.dot(axis));
                corners
                    .into_iter()
                    .fold((f64::MAX, f64::MIN), |(low, high), v| {
                        (low.min(v), high.max(v))
                    })
            };
            let ((a, b), (c, d)) = (span(one), span(other));
            b < c + 0.5 || d < a + 0.5
        })
    };
    !apart(a, b) && !apart(b, a)
}

/// Whether the land lets one plough there: dry, not steep, not in a wood and nobody's garden.
fn is_farmed(land: &Terrain, sites: &[Site], field: &Field) -> bool {
    let dry = |at: &DVec2| land.height(*at) > land.water_level() + 1.6;
    let corners = field.corners();
    let gentle = land.slope(field.middle, 24.0) < 0.17;
    let open = corners.iter().chain([&field.middle]);
    let woods = open.map(|at| land.woods(*at)).sum::<f64>() / 5.0;
    gentle
        && woods < 0.5
        && corners.iter().all(|at| Terrain::contains(*at, 24.0))
        && corners.iter().chain([&field.middle]).all(dry)
        && sites.iter().all(|site| {
            let near = field.local(site.at).abs() - field.half;
            let yard = !site.houses.is_empty() || near.max(DVec2::ZERO).length() > YARD + 14.0;
            yard && site
                .houses
                .iter()
                .all(|house| !field.holds(house.at, -13.0))
        })
}

/// The lanes of a town: from its middle to every door, each joining the ways there are by then.
fn lanes_of(town: &Site) -> Vec<Lane> {
    let mut doors: Vec<DVec2> = town
        .houses
        .iter()
        .map(|house| house.at + house.facing * DOOR)
        .collect();
    let far = |at: &DVec2| at.distance_squared(town.at);
    doors.sort_by(|a, b| far(a).total_cmp(&far(b)));
    let mut lanes: Vec<Lane> = Vec::new();
    for door in doors {
        let on = lanes
            .iter()
            .map(|lane| {
                let way = lane.to - lane.from;
                let share = (door - lane.from).dot(way) / way.length_squared().max(1e-9);
                lane.from + way * share.clamp(0.0, 1.0)
            })
            .chain([town.at])
            .min_by(|a, b| a.distance(door).total_cmp(&b.distance(door)))
            .expect("there is the town's middle");
        // The first ways are the ones everybody uses.
        let half = if lanes.len() < 6 { 2.2 } else { 1.5 };
        lanes.push(Lane {
            from: on,
            to: door,
            half,
        });
    }
    lanes
}

#[cfg(test)]
mod tests {
    use super::*;
    use railhead_sim::scenario::Scenario;
    use railhead_sim::world::World;

    #[test]
    fn fields_lie_beside_each_other_on_dry_land_clear_of_the_houses() {
        let sim = World::new(10, Scenario::FIRST_PAYING_LINE);
        let farmland = Farmland::new(&sim.land, &sim.sites);
        assert!(farmland.fields.len() > 40, "{}", farmland.fields.len());
        for (index, field) in farmland.fields.iter().enumerate() {
            assert!(!sim.land.is_water(field.middle));
            let others = &farmland.fields[index + 1..];
            assert!(others.iter().all(|other| !overlap(field, other)));
            let houses = sim.sites.iter().flat_map(|site| &site.houses);
            assert!(houses.clone().all(|house| !field.holds(house.at, 0.0)));
        }
        let doors: usize = sim.sites.iter().map(|site| site.houses.len()).sum();
        assert_eq!(farmland.lanes.len(), doors);
    }
}
