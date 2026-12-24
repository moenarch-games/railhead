//! The towns and industries of a map: where they stand, what they make and what they take.

use glam::DVec2;

use crate::bridge::DEEP;
use crate::cargo::{Cargo, PerCargo};
use crate::geometry::{perp, turned};
use crate::hash::Scatter;
use crate::terrain::{MAP_SIZE, Terrain};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SiteKind {
    Town,
    Forest,
    Sawmill,
    Mine,
    Works,
}

impl SiteKind {
    pub const ALL: [Self; 5] = [
        Self::Town,
        Self::Forest,
        Self::Sawmill,
        Self::Mine,
        Self::Works,
    ];

    /// What it takes, and what it makes of a unit of it, if anything.
    #[must_use]
    pub fn accepts(self) -> &'static [(Cargo, Option<(Cargo, f64)>)] {
        match self {
            Self::Town => &[
                (Cargo::Passengers, None),
                (Cargo::Lumber, None),
                (Cargo::Iron, None),
            ],
            Self::Sawmill => &[(Cargo::Logs, Some((Cargo::Lumber, 0.8)))],
            Self::Works => &[(Cargo::Ore, Some((Cargo::Iron, 0.6)))],
            Self::Forest | Self::Mine => &[],
        }
    }

    /// What it makes from nothing in a month.
    fn makes(self, people: u32) -> Option<(Cargo, f64)> {
        match self {
            Self::Town => Some((Cargo::Passengers, f64::from(people) / 14.0)),
            Self::Forest => Some((Cargo::Logs, 85.0)),
            Self::Mine => Some((Cargo::Ore, 95.0)),
            Self::Sawmill | Self::Works => None,
        }
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Town => "Town",
            Self::Forest => "Forest",
            Self::Sawmill => "Sawmill",
            Self::Mine => "Iron mine",
            Self::Works => "Ironworks",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Building {
    pub at: DVec2,
    /// The way its front faces.
    pub facing: DVec2,
}

/// How far from its middle an industry's ground reaches.
pub const YARD: f64 = 36.0;
/// How far around a house track keeps clear.
const GARDEN: f64 = 11.0;
/// The most goods an industry keeps when no train fetches them.
const STORE: f64 = 300.0;

/// A town or an industry.
#[derive(Clone, Debug)]
pub struct Site {
    pub kind: SiteKind,
    pub name: String,
    pub at: DVec2,
    pub facing: DVec2,
    pub people: u32,
    /// A town's houses; empty for an industry.
    pub houses: Vec<Building>,
    /// Goods made from deliveries that no station has taken over yet.
    pub made: PerCargo,
}

impl Site {
    #[must_use]
    pub fn accepts(&self, cargo: Cargo) -> bool {
        self.kind.accepts().iter().any(|(taken, _)| *taken == cargo)
    }

    /// What it makes a month without deliveries.
    #[must_use]
    pub fn makes(&self) -> Option<(Cargo, f64)> {
        self.kind.makes(self.people)
    }

    /// Takes a delivery and makes something of it.
    pub(crate) fn take(&mut self, cargo: Cargo, units: f64) {
        for (taken, product) in self.kind.accepts() {
            if let (true, Some((made, share))) = (*taken == cargo, product) {
                let store = &mut self.made[made.index()];
                *store = (*store + units * share).min(STORE);
            }
        }
    }

    /// The share of the site within `reach` metres of `at`.
    #[must_use]
    pub fn share_within(&self, at: DVec2, reach: f64) -> f64 {
        if self.houses.is_empty() {
            return if self.at.distance(at) <= reach {
                1.0
            } else {
                0.0
            };
        }
        let near = self
            .houses
            .iter()
            .filter(|house| house.at.distance(at) <= reach)
            .count();
        near as f64 / self.houses.len() as f64
    }

    /// Whether track through `at` would hit one of its buildings.
    #[must_use]
    pub fn blocks(&self, at: DVec2) -> bool {
        if self.houses.is_empty() {
            return self.at.distance(at) < YARD;
        }
        self.houses
            .iter()
            .any(|house| house.at.distance(at) < GARDEN)
    }
}

const NAMES: [&str; 24] = [
    "Ashcombe",
    "Brindle",
    "Calverton",
    "Dunmoor",
    "Elmstead",
    "Farrow",
    "Greystoke",
    "Halden",
    "Inglewood",
    "Kestrel Hill",
    "Larkfield",
    "Marlow Bridge",
    "Netherby",
    "Oakhanger",
    "Penrose",
    "Quarndon",
    "Ravensworth",
    "Saltby",
    "Thornley",
    "Upwell",
    "Wexcombe",
    "Yarrow",
    "Millbrook",
    "Stanmere",
];

const TOWNS: usize = 4;
/// The least distance between two places.
const APART: f64 = 620.0;

/// Coarse cells for finding out what land hangs together.
const COARSE: f64 = 64.0;
const COARSE_SIDE: usize = (MAP_SIZE / COARSE) as usize;

fn coarse_middle(cell: usize) -> DVec2 {
    let (column, row) = (cell % COARSE_SIDE, cell / COARSE_SIDE);
    DVec2::new(column as f64 + 0.5, row as f64 + 0.5) * COARSE - DVec2::splat(MAP_SIZE / 2.0)
}

fn coarse_cell(at: DVec2) -> usize {
    let cell = ((at + DVec2::splat(MAP_SIZE / 2.0)) / COARSE)
        .clamp(DVec2::ZERO, DVec2::splat((COARSE_SIDE - 1) as f64));
    cell.y as usize * COARSE_SIDE + cell.x as usize
}

/// How many coarse cells of water or steep ground a bridge may lead over.
const BRIDGED: usize = 4;

/// The largest part of the map a railway can reach: dry, and nowhere so steep that no line could
/// be cut into it, or beyond something narrow and shallow enough for a bridge.
fn mainland(land: &Terrain) -> Vec<bool> {
    let cells = COARSE_SIDE * COARSE_SIDE;
    let open: Vec<bool> = (0..cells)
        .map(|cell| {
            let middle = coarse_middle(cell);
            [DVec2::ZERO, DVec2::X, DVec2::Y, -DVec2::X, -DVec2::Y]
                .iter()
                .all(|side| !land.is_water(middle + *side * 24.0))
                && land.slope(middle, 48.0) < 0.16
        })
        .collect();
    let mut seen = vec![false; cells];
    let mut best = vec![false; cells];
    let mut size = 0;
    for first in 0..cells {
        if !open[first] || seen[first] {
            continue;
        }
        let mut part = vec![false; cells];
        let mut queue = vec![first];
        let mut count = 0;
        seen[first] = true;
        while let Some(cell) = queue.pop() {
            part[cell] = true;
            count += 1;
            let (column, row) = (cell % COARSE_SIDE, cell / COARSE_SIDE);
            let around = [
                (column, -1),
                (COARSE_SIDE - 1 - column, 1),
                (row, -(COARSE_SIDE as i64)),
                (COARSE_SIDE - 1 - row, COARSE_SIDE as i64),
            ];
            for (room, stride) in around {
                for step in 1..=room.min(BRIDGED + 1) {
                    let next = (cell as i64 + stride * step as i64) as usize;
                    if open[next] {
                        if !seen[next] {
                            seen[next] = true;
                            queue.push(next);
                        }
                        break;
                    }
                    if land.water_level() - land.height(coarse_middle(next)) > DEEP {
                        break;
                    }
                }
            }
        }
        if count > size {
            (best, size) = (part, count);
        }
    }
    best
}

/// The towns and industries of `seed` on `land`. All stand on land that hangs together, and each
/// industry's customer is a kilometre or two away.
#[must_use]
pub fn settle(seed: u64, land: &Terrain) -> Vec<Site> {
    let mut scatter = Scatter::new(seed, 0x5173);
    let mainland = mainland(land);
    let mut names = NAMES.to_vec();
    let mut sites: Vec<Site> = Vec::new();
    let plan = [
        (SiteKind::Mine, None),
        (SiteKind::Works, Some(0)),
        (SiteKind::Town, Some(1)),
        (SiteKind::Forest, None),
        (SiteKind::Sawmill, Some(3)),
        (SiteKind::Town, Some(4)),
    ]
    .into_iter()
    .chain((2..TOWNS).map(|_| (SiteKind::Town, None)));
    for (kind, partner) in plan {
        let partner = partner.map(|index: usize| sites[index].at);
        let at = place(&mut scatter, land, &mainland, &sites, kind, partner);
        let facing = turned(DVec2::X, scatter.between(0.0, std::f64::consts::TAU));
        let name = names.swap_remove(scatter.below(names.len()));
        let mut site = Site {
            kind,
            name: match kind {
                SiteKind::Town => name.to_owned(),
                _ => format!("{name} {}", kind.name()),
            },
            at,
            facing,
            people: 0,
            houses: Vec::new(),
            made: PerCargo::default(),
        };
        if kind == SiteKind::Town {
            site.people = scatter.between(700.0, 1900.0) as u32 / 10 * 10;
            site.houses = houses(&mut scatter, land, &site);
        }
        sites.push(site);
    }
    sites
}

/// The best of many tried places: apart from the others, level, dry and near its partner.
fn place(
    scatter: &mut Scatter,
    land: &Terrain,
    mainland: &[bool],
    sites: &[Site],
    kind: SiteKind,
    partner: Option<DVec2>,
) -> DVec2 {
    let half = MAP_SIZE / 2.0 - 380.0;
    let mut best = (f64::MIN, DVec2::ZERO);
    for _ in 0..600 {
        let at = DVec2::new(scatter.between(-half, half), scatter.between(-half, half));
        if !mainland[coarse_cell(at)] {
            continue;
        }
        let ring = (0..8).map(|i| at + turned(DVec2::X, f64::from(i) * 0.785) * 130.0);
        let wet = ring.filter(|spot| land.is_water(*spot)).count();
        let nearest = sites
            .iter()
            .map(|site| site.at.distance(at))
            .fold(f64::MAX, f64::min);
        let mut worth = -14.0 * land.slope(at, 60.0) - 14.0 * land.slope(at, 130.0);
        worth -= wet as f64;
        worth -= 8.0 * ((APART - nearest) / APART).max(0.0);
        if let Some(partner) = partner {
            worth -= (partner.distance(at) - 1500.0).abs() / 400.0;
        }
        if kind == SiteKind::Forest {
            worth += 1.5 * land.woods(at);
        }
        if worth > best.0 {
            best = (worth, at);
        }
    }
    best.1
}

/// Houses along a few streets through the town's middle.
fn houses(scatter: &mut Scatter, land: &Terrain, town: &Site) -> Vec<Building> {
    let count = (town.people / 34) as usize;
    let mut houses: Vec<Building> = Vec::new();
    let streets: Vec<DVec2> = (0..5)
        .map(|i| {
            turned(
                town.facing,
                f64::from(i) * 1.2566 + scatter.between(-0.2, 0.2),
            )
        })
        .collect();
    let mut away = 26.0;
    while houses.len() < count && away < 300.0 {
        for street in &streets {
            for side in [-1.0, 1.0] {
                if houses.len() == count || scatter.unit() < 0.12 {
                    continue;
                }
                let along = away + scatter.between(-3.0, 3.0);
                let aside = side * scatter.between(14.0, 17.0);
                let at = town.at + *street * along + perp(*street) * aside;
                let free = houses.iter().all(|house| house.at.distance(at) > 17.0);
                if free && !land.is_water(at) && land.slope(at, 10.0) < 0.25 {
                    houses.push(Building {
                        at,
                        facing: -perp(*street) * side,
                    });
                }
            }
        }
        away += 19.0;
    }
    houses
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_map_has_towns_and_two_chains_apart_on_dry_land() {
        for seed in 1..=24 {
            let land = Terrain::generate(seed);
            let sites = settle(seed, &land);
            let count = |kind| sites.iter().filter(|site| site.kind == kind).count();
            assert_eq!(count(SiteKind::Town), TOWNS);
            for (i, site) in sites.iter().enumerate() {
                assert!(!land.is_water(site.at), "seed {seed}: {}", site.name);
                for other in &sites[i + 1..] {
                    let apart = site.at.distance(other.at);
                    assert!(apart > 450.0, "seed {seed}: {apart:.0} m apart");
                }
                assert_eq!(site.houses.is_empty(), site.kind != SiteKind::Town);
            }
            for (from, to) in [(0, 1), (3, 4)] {
                let apart = sites[from].at.distance(sites[to].at);
                assert!(
                    (600.0..2900.0).contains(&apart),
                    "seed {seed}: {apart:.0} m"
                );
            }
        }
    }
}
