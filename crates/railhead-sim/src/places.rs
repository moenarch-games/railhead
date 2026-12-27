//! The towns and industries of a map: where they stand, what they make and what they take.

use glam::DVec2;

use crate::bridge::{DEEP, MAX_SPAN};
use crate::cargo::{Cargo, PerCargo};
use crate::geometry::{Path, perp, turned};
use crate::hash::Scatter;
use crate::service::{Growth, Service};
use crate::survey::{Ends, Money, POUND, survey};
use crate::terrain::{MAP_SIZE, Terrain};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SiteKind {
    Town,
    Forest,
    Sawmill,
    Mine,
    Works,
    Colliery,
}

/// What an industry makes of a delivery.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recipe {
    pub from: Cargo,
    pub makes: Cargo,
    /// Units made of a unit.
    pub share: f64,
    pub with: Option<Helper>,
}

/// A second delivery that raises what a [`Recipe`] gives. The industry keeps it until it is used.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Helper {
    pub cargo: Cargo,
    /// Units used up for a unit of the first delivery.
    pub each: f64,
    /// Units made of a unit with it.
    pub share: f64,
}

/// What there is to know about a kind of place.
struct Trade {
    name: &'static str,
    takes: &'static [Cargo],
    recipe: Option<Recipe>,
}

impl SiteKind {
    pub const ALL: [Self; 6] = [
        Self::Town,
        Self::Forest,
        Self::Sawmill,
        Self::Mine,
        Self::Works,
        Self::Colliery,
    ];

    fn trade(self) -> Trade {
        let trade = |name, takes, recipe| Trade {
            name,
            takes,
            recipe,
        };
        match self {
            Self::Town => {
                let takes = &[Cargo::Passengers, Cargo::Lumber, Cargo::Iron, Cargo::Coal];
                trade("Town", takes, None)
            }
            Self::Forest => trade("Forest", &[], None),
            Self::Mine => trade("Iron mine", &[], None),
            Self::Colliery => trade("Colliery", &[], None),
            Self::Sawmill => {
                let recipe = Recipe {
                    from: Cargo::Logs,
                    makes: Cargo::Lumber,
                    share: 0.8,
                    with: None,
                };
                trade("Sawmill", &[Cargo::Logs], Some(recipe))
            }
            Self::Works => {
                let coal = Helper {
                    cargo: Cargo::Coal,
                    each: 0.5,
                    share: 1.1,
                };
                let recipe = Recipe {
                    from: Cargo::Ore,
                    makes: Cargo::Iron,
                    share: 0.6,
                    with: Some(coal),
                };
                trade("Ironworks", &[Cargo::Ore, Cargo::Coal], Some(recipe))
            }
        }
    }

    /// What it makes from nothing in a month.
    fn makes(self, people: f64) -> Option<(Cargo, f64)> {
        match self {
            Self::Town => Some((Cargo::Passengers, people / 22.0)),
            Self::Forest => Some((Cargo::Logs, 85.0)),
            Self::Mine => Some((Cargo::Ore, 95.0)),
            Self::Colliery => Some((Cargo::Coal, 100.0)),
            Self::Sawmill | Self::Works => None,
        }
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        self.trade().name
    }

    /// What it takes.
    #[must_use]
    pub fn takes(self) -> &'static [Cargo] {
        self.trade().takes
    }

    /// What it makes of what it takes, if anything.
    #[must_use]
    pub fn recipe(self) -> Option<Recipe> {
        self.trade().recipe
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
    /// The people of a town when the railway came.
    pub people: u32,
    /// How much more of what comes from the ground an industry sends than others of its kind.
    pub rich: f64,
    /// How trains serve it, and what it made of that.
    pub service: Service,
    /// A town's houses; empty for an industry.
    pub houses: Vec<Building>,
    /// Goods made from deliveries that no station has taken over yet.
    pub made: PerCargo,
    /// Deliveries kept for a [`Helper`]'s use.
    pub stock: PerCargo,
}

impl Site {
    #[must_use]
    pub fn accepts(&self, cargo: Cargo) -> bool {
        self.kind.takes().contains(&cargo)
    }

    /// What it makes a month without deliveries.
    #[must_use]
    pub fn makes(&self) -> Option<(Cargo, f64)> {
        let custom = self.service.custom;
        let (cargo, amount) = self.kind.makes(f64::from(self.people))?;
        Some((cargo, amount * self.rich * custom))
    }

    /// The people of a town now.
    #[must_use]
    pub fn population(&self) -> f64 {
        f64::from(self.people) * self.service.custom
    }

    /// The goods a town grows with.
    #[must_use]
    pub fn wants(&self) -> &'static [Cargo] {
        match self.kind {
            SiteKind::Town => &[Cargo::Lumber, Cargo::Iron, Cargo::Coal],
            _ => &[],
        }
    }

    /// How it changes month by month as it is served now.
    #[must_use]
    pub fn growth(&self) -> Growth {
        let makes = self.makes().map_or(0.0, |(_, amount)| amount);
        let mut growth = self.service.growth(makes, self.population(), self.wants());
        if self.makes().is_none() {
            growth.fetched = 0.0;
        }
        growth
    }

    /// Whether `cargo` can be fetched here, now or after deliveries.
    #[must_use]
    pub fn offers(&self, cargo: Cargo) -> bool {
        self.makes().is_some_and(|(made, _)| made == cargo)
            || self
                .kind
                .recipe()
                .is_some_and(|recipe| recipe.makes == cargo)
    }

    /// Takes a delivery and makes something of it.
    pub(crate) fn take(&mut self, cargo: Cargo, units: f64) {
        self.service.bring(cargo, units);
        let Some(recipe) = self.kind.recipe() else {
            return;
        };
        if recipe.with.is_some_and(|helper| helper.cargo == cargo) {
            let stock = &mut self.stock[cargo.index()];
            *stock = (*stock + units).min(STORE);
        }
        if recipe.from != cargo {
            return;
        }
        let mut made = units * recipe.share;
        if let Some(helper) = recipe.with {
            let stock = &mut self.stock[helper.cargo.index()];
            let helped = units.min(*stock / helper.each);
            *stock = (*stock - helped * helper.each).max(0.0);
            made += helped * (helper.share - recipe.share);
        }
        let store = &mut self.made[recipe.makes.index()];
        *store = (*store + made).min(STORE);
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

    /// The corners of a box that holds every place it [`blocks`](Self::blocks).
    #[must_use]
    pub fn bounds(&self) -> (DVec2, DVec2) {
        if self.houses.is_empty() {
            return (self.at - YARD, self.at + YARD);
        }
        let places = || self.houses.iter().map(|house| house.at);
        let low = places().fold(DVec2::INFINITY, DVec2::min);
        let high = places().fold(DVec2::NEG_INFINITY, DVec2::max);
        (low - GARDEN, high + GARDEN)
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

/// How far apart two places are that a line pays between, how long a piece of the line is that is
/// surveyed to find out its price, and what a company can spend on its first one.
const LINE: std::ops::Range<f64> = 700.0..2_600.0;
const PIECE: f64 = 450.0;
/// The gradient such a line should do with.
const GENTLE: f64 = 0.03;
const AFFORDABLE: Money = 110_000 * POUND;
/// What the lines a company can begin with should bring in a month between them, and how often
/// the places are set down anew to find that. On a map with less the company never earns the
/// price of its second line.
const OPENINGS: Money = 10_000 * POUND;
const TRIES: u64 = 6;

/// How much more a pit beyond the range sends, and how many people live in the town there.
const RICH: std::ops::Range<f64> = 1.8..2.4;
const CROWDED: std::ops::Range<f64> = 2_600.0..3_800.0;
/// How far from the foot of the range places stand.
const OFF_RANGE: f64 = 90.0;
/// How far from it the places are that lines cross it from and to.
const NEAR_RANGE: f64 = 260.0;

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

/// The towns and industries of `seed` on `land`. All stand on land that hangs together, each
/// industry's customer is a kilometre or two away, and there is something to begin with: the first
/// of a few ways to set them down that has [`OPENINGS`], or the one with most.
#[must_use]
pub fn settle(seed: u64, land: &Terrain) -> Vec<Site> {
    let mainland = mainland(land);
    let mut best = (Money::MIN, Vec::new());
    for attempt in 0..TRIES {
        let sites = set_down(seed, attempt, land, &mainland);
        let worth = openings(land, &sites);
        if worth > best.0 {
            best = (worth, sites);
        }
        if worth >= OPENINGS {
            break;
        }
    }
    best.1
}

/// One way to set the places down; each `attempt` gives another.
fn set_down(seed: u64, attempt: u64, land: &Terrain, mainland: &[bool]) -> Vec<Site> {
    let mut scatter = Scatter::new(seed, 0x5173 + attempt);
    let mut names = NAMES.to_vec();
    let mut sites: Vec<Site> = Vec::new();
    // What is settled near what, and what beyond the range.
    let plan = [
        (SiteKind::Mine, None, false),
        (SiteKind::Works, Some(0), false),
        (SiteKind::Town, Some(1), false),
        (SiteKind::Forest, None, false),
        (SiteKind::Sawmill, Some(3), false),
        (SiteKind::Town, Some(4), false),
        (SiteKind::Colliery, Some(1), true),
        (SiteKind::Town, Some(2), true),
        (SiteKind::Town, None, false),
    ];
    for (kind, partner, beyond) in plan {
        let partner = partner.map(|index: usize| sites[index].at);
        let at = place(
            &mut scatter,
            land,
            mainland,
            &sites,
            (kind, beyond),
            partner,
        );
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
            rich: 1.0,
            service: Service::default(),
            houses: Vec::new(),
            made: PerCargo::default(),
            stock: PerCargo::default(),
        };
        if kind == SiteKind::Town {
            let people = if beyond { CROWDED } else { 700.0..1_900.0 };
            site.people = scatter.between(people.start, people.end) as u32 / 10 * 10;
            site.houses = houses(&mut scatter, land, &site);
        } else if beyond {
            site.rich = scatter.between(RICH.start, RICH.end);
        }
        sites.push(site);
    }
    sites
}

/// The towns two of which a line could join, and the industries with something to carry off and
/// the places that take it, a line's length apart.
fn pairs(sites: &[Site]) -> impl Iterator<Item = (&Site, &Site)> {
    let all = sites.iter().enumerate();
    all.flat_map(move |(index, from)| {
        sites.iter().enumerate().filter_map(move |(other, to)| {
            let is_open = match from.kind {
                SiteKind::Town => to.kind == SiteKind::Town && index < other,
                _ => from.makes().is_some_and(|(cargo, _)| to.accepts(cargo)),
            };
            let far = LINE.contains(&from.at.distance(to.at));
            (is_open && far).then_some((from, to))
        })
    })
}

/// About what a line between two places costs: the cheapest of a few that bow to a side.
fn line_price(land: &Terrain, sites: &[Site], from: DVec2, to: DVec2) -> Option<Money> {
    let across = perp(to - from);
    let count = (from.distance(to) / PIECE).ceil() as usize;
    let price = |bow: f64| {
        let place = |index: usize| {
            let share = index as f64 / count as f64;
            from.lerp(to, share) + across * bow * 4.0 * share * (1.0 - share)
        };
        let (mut direction, mut height) = (None, None);
        let mut sum = 0;
        for index in 0..count {
            let path = Path::between(place(index), direction, place(index + 1), None)?;
            let ends = Ends {
                start: height,
                end: None,
            };
            let survey = survey(land, path, GENTLE, ends).ok()?;
            let length = survey.path.length();
            // Another place in the way; the line begins and ends beside its own.
            let is_blocked = |along: f64| {
                let at = survey.path.at(along).0;
                let others = sites.iter().filter(|site| site.at != from && site.at != to);
                others.into_iter().any(|site| site.blocks(at))
            };
            if (0..=(length / 20.0) as usize).any(|step| is_blocked(step as f64 * 20.0)) {
                return None;
            }
            direction = Some(survey.path.at(length).1);
            height = Some(survey.profile.height(length));
            sum += survey.price;
        }
        Some(sum)
    };
    let bows = [0.0, 0.1, -0.1, 0.2, -0.2, 0.35, -0.35];
    bows.into_iter().filter_map(price).min()
}

/// What the lines the company could begin with would bring in a month, all together, in money.
#[must_use]
pub fn openings(land: &Terrain, sites: &[Site]) -> Money {
    let income = |(from, to): (&Site, &Site)| {
        let price = line_price(land, sites, from.at, to.at)?;
        let makes = [from, to].into_iter().filter_map(Site::makes);
        let (cargo, _) = from.makes()?;
        let units: f64 = makes
            .filter(|made| made.0 == cargo)
            .map(|made| made.1)
            .sum();
        let paid = cargo.payment(100, from.at.distance(to.at), 0.0) as f64 / 100.0;
        (price <= AFFORDABLE).then_some((paid * units) as Money)
    };
    pairs(sites).filter_map(income).sum()
}

/// How much of the way between two places a railway would have to go round: hills and valleys far
/// off the straight climb, and water too wide for a bridge. Of a place `beyond` the range only water
/// counts: the hill is what makes it one.
fn trouble(land: &Terrain, from: DVec2, to: DVec2, beyond: bool) -> f64 {
    const STEPS: usize = 32;
    let (low, high) = (land.height(from), land.height(to));
    let (mut hard, mut wet) = (0, 0.0);
    for step in 1..STEPS {
        let share = step as f64 / STEPS as f64;
        let at = from.lerp(to, share);
        let off = land.height(at) - (low + (high - low) * share);
        wet = if land.is_water(at) {
            wet + from.distance(to) / STEPS as f64
        } else {
            0.0
        };
        let is_hard = if beyond {
            wet > 0.0
        } else {
            off.abs() > 22.0 || wet > 1.5 * MAX_SPAN
        };
        hard += usize::from(is_hard);
    }
    hard as f64 / STEPS as f64
}

/// How little a place at `at` suits: it should be level, dry and apart from the others.
fn unfit(land: &Terrain, sites: &[Site], at: DVec2) -> f64 {
    let ring = (0..8).map(|i| at + turned(DVec2::X, f64::from(i) * 0.785) * 130.0);
    let wet = ring.filter(|spot| land.is_water(*spot)).count();
    let nearest = sites
        .iter()
        .map(|site| site.at.distance(at))
        .fold(f64::MAX, f64::min);
    14.0 * land.slope(at, 60.0)
        + 14.0 * land.slope(at, 130.0)
        + wet as f64
        + 8.0 * ((APART - nearest) / APART).max(0.0)
}

/// The best of many tried places: apart from the others, level, dry and near its partner.
fn place(
    scatter: &mut Scatter,
    land: &Terrain,
    mainland: &[bool],
    sites: &[Site],
    (kind, beyond): (SiteKind, bool),
    partner: Option<DVec2>,
) -> DVec2 {
    let half = MAP_SIZE / 2.0 - 380.0;
    let mut best = (f64::MIN, DVec2::ZERO);
    for _ in 0..600 {
        let at = DVec2::new(scatter.between(-half, half), scatter.between(-half, half));
        if !mainland[coarse_cell(at)] {
            continue;
        }
        let mut worth = -unfit(land, sites, at);
        if let Some(range) = land.range() {
            let past = range.place(at).1 * if beyond { 1.0 } else { -1.0 };
            let off = past - range.half_width() - OFF_RANGE;
            worth -= (-off / 60.0).clamp(0.0, 12.0);
            // What a line crosses the range from or to is not far from it.
            if beyond || matches!(kind, SiteKind::Works | SiteKind::Town) {
                worth -= (off - NEAR_RANGE).max(0.0) / if beyond { 150.0 } else { 400.0 };
            }
        }
        if let Some(partner) = partner {
            worth -= (partner.distance(at) - 1500.0).abs() / 400.0;
            worth -= 5.0 * trouble(land, partner, at, beyond);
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
    fn coal_raises_what_the_ironworks_make_of_ore_while_it_lasts() {
        let mut works = Site {
            kind: SiteKind::Works,
            name: String::new(),
            at: DVec2::ZERO,
            facing: DVec2::X,
            people: 0,
            rich: 1.0,
            service: Service::default(),
            houses: Vec::new(),
            made: PerCargo::default(),
            stock: PerCargo::default(),
        };
        works.take(Cargo::Ore, 10.0);
        assert!((works.made[Cargo::Iron.index()] - 6.0).abs() < 1e-9);
        // Coal alone makes nothing.
        works.take(Cargo::Coal, 10.0);
        assert!((works.made[Cargo::Iron.index()] - 6.0).abs() < 1e-9);
        works.take(Cargo::Ore, 30.0);
        let made = 6.0 + 20.0 * 1.1 + 10.0 * 0.6;
        assert!((works.made[Cargo::Iron.index()] - made).abs() < 1e-9);
        assert!(works.stock[Cargo::Coal.index()].abs() < 1e-9);
    }

    #[test]
    fn every_map_has_towns_and_three_chains_apart_on_dry_land() {
        for seed in 1..=40 {
            let land = Terrain::generate(seed);
            let sites = settle(seed, &land);
            let count = |kind| sites.iter().filter(|site| site.kind == kind).count();
            assert_eq!(count(SiteKind::Town), 4);
            for (i, site) in sites.iter().enumerate() {
                assert!(!land.is_water(site.at), "seed {seed}: {}", site.name);
                for other in &sites[i + 1..] {
                    let apart = site.at.distance(other.at);
                    assert!(apart > 400.0, "seed {seed}: {apart:.0} m apart");
                }
                assert_eq!(site.houses.is_empty(), site.kind != SiteKind::Town);
            }
            assert!(openings(&land, &sites) >= OPENINGS, "seed {seed}");
            for (from, to) in [(0, 1), (3, 4), (6, 1)] {
                let apart = sites[from].at.distance(sites[to].at);
                assert!(
                    (600.0..2900.0).contains(&apart),
                    "seed {seed}: {apart:.0} m"
                );
            }
        }
    }
}
