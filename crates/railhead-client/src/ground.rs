//! The ground's meshes: the land in square chunks, reshaped along the railway's earthworks, with what lies on it
//! painted into its corners, and the crops cut out of it.
use glam::{DVec2, Vec3, Vec4};
use railhead_sim::geometry::perp;
use railhead_sim::places::{Site, SiteKind};
use railhead_sim::survey::{BANK, HALF_FORMATION};
use railhead_sim::terrain::{CELL, MAP_SIZE, SIDE, Terrain};
use railhead_sim::track::Segment;
use render_engine::mesh::MeshData;

use crate::farmland::{Crop, Farmland, Field, HEADLAND, Lane};
use crate::tunnels::{self, Mouth};
use crate::ui::rgb;

/// How far beyond its track's formation a station's ground is level.
const STATION_YARD: f64 = 15.0;
/// Cells along a chunk's side.
const CELLS: usize = 64;
/// Chunks along the map's side.
pub const CHUNKS: usize = (SIDE - 1) / CELLS;
/// Steps a cell is divided into where earth is moved.
const FINE: usize = 4;
const STEP: f64 = CELL / FINE as f64;
/// Fine samples along a chunk's side, with one more all round for the normals.
const WIDE: usize = CELLS * FINE + 3;
/// Steps a cell is divided into where a portal and its walls stand, for there the ground must stay
/// behind them.
const FINER: usize = 16;
const FINER_STEP: f64 = CELL / FINER as f64;
/// How near to the walls of a portal a cell's middle lies to be divided so.
const NEAR: f64 = 15.0;
/// How far from a portal it tells the ground before it from the ground behind it.
const FACED: f64 = 45.0;
/// How far earthworks can reach from the track.
pub const WORKS: f64 = HALF_FORMATION + 12.0 * BANK + 2.0 * STEP;
/// How far beyond its formation a track keeps the ground to itself: enough that no scrap of a field is
/// left between two tracks. And so far away nothing is built.
const VERGE: f64 = 3.2;
const OPEN: f64 = 6.0;
/// Metres a crop's picture covers.
const SOWN: f32 = 10.0;
/// How deep the map's cut edge shows.
const EDGE: f32 = 70.0;

/// A segment, and on which side a platform stands beside it: true for the left of the way it runs.
pub type Bed<'a> = (&'a Segment, Option<bool>);

/// What the ground of a map is painted by.
#[derive(Clone, Copy)]
pub struct Scenery<'a> {
    pub land: &'a Terrain,
    pub sites: &'a [Site],
    pub farmland: &'a Farmland,
    /// The ways to the stations.
    pub lanes: &'a [Lane],
    /// How bright the kit's pictures are, which are painted over.
    pub shades: &'a Shades,
}

/// The mean colours of the pictures of the ground, in the order of [`LAYERS`].
pub type Shades = [Vec3; LAYERS.len()];

/// What the ground is made of, by the kit's names: grass, and what lies over it as the corners say, each over the ones
/// before it. Shores, lanes and banks are all of the second, in colours of their own.
pub const LAYERS: [&str; 5] = ["grass", "forest", "sand", "gravel", "rock"];

/// How much of each layer but the grass lies at a place.
type Cover = [f32; LAYERS.len() - 1];

/// The chunks within `reach` of the segment's bounding box.
pub fn touched(segment: &Segment) -> Vec<(usize, usize)> {
    let length = segment.length();
    let mut low = DVec2::INFINITY;
    let mut high = DVec2::NEG_INFINITY;
    let count = (length / 20.0).ceil() as usize;
    for index in 0..=count {
        let at = segment.path.at(length * index as f64 / count as f64).0;
        low = low.min(at);
        high = high.max(at);
    }
    let chunk = |at: DVec2| {
        ((at + MAP_SIZE / 2.0) / (CELL * CELLS as f64))
            .clamp(DVec2::ZERO, DVec2::splat(CHUNKS as f64 - 1.0))
            .as_uvec2()
    };
    // As far as the cells round a portal reach, so that both sides of a chunk's edge know of it.
    let (low, high) = (chunk(low - WORKS - CELL), chunk(high + WORKS + CELL));
    (low.y..=high.y)
        .flat_map(|row| (low.x..=high.x).map(move |column| (column as usize, row as usize)))
        .collect()
}

/// The chunks a lane may show in.
pub fn crossed(lane: &Lane) -> Vec<(usize, usize)> {
    let chunk = |at: DVec2| {
        ((at + MAP_SIZE / 2.0) / (CELL * CELLS as f64))
            .clamp(DVec2::ZERO, DVec2::splat(CHUNKS as f64 - 1.0))
            .as_uvec2()
    };
    let (low, high) = (lane.from.min(lane.to), lane.from.max(lane.to));
    let (low, high) = (chunk(low - 2.0 * CELL), chunk(high + 2.0 * CELL));
    (low.y..=high.y)
        .flat_map(|row| (low.x..=high.x).map(move |column| (column as usize, row as usize)))
        .collect()
}

/// The ground at a sample.
#[derive(Clone, Copy)]
struct Sample {
    height: f32,
    /// How much of it is bare earth.
    bare: f32,
    /// How near it lies to a track or a platform: one on the formation, nothing a few metres off.
    near: f32,
    /// How many metres it is to what is built, a track's verge or its earthworks: nothing or less on it.
    room: f32,
}

/// What the nearest track makes of the ground at a sample.
#[derive(Clone, Copy)]
struct Nearest {
    /// How far away the track is, and the height of its bed there.
    distance: f64,
    bed: f64,
    /// How high the wall beside it is.
    wall: f64,
}

/// The heights of a square of `side` by `side` samples `step` apart, the first at `corner`,
/// reshaped by the earthworks of `segments` with their `mouths`.
fn relief(
    land: &Terrain,
    segments: &[Bed],
    mouths: &[Mouth],
    corner: DVec2,
    side: usize,
    step: f64,
) -> Vec<Sample> {
    const FAR: Nearest = Nearest {
        distance: f64::INFINITY,
        bed: 0.0,
        wall: 0.0,
    };
    let mut nearest = vec![FAR; side * side];
    let size = side as f64 * step;
    let reach = (WORKS / step).ceil() as i64;
    for (segment, platform) in segments {
        let own = tunnels::mouths_of(segment);
        let length = segment.length();
        let count = (length / step).ceil() as usize;
        for index in 0..=count {
            let along = length * index as f64 / count as f64;
            let (at, direction) = segment.path.at(along);
            let from = at - corner;
            let is_near = |v: f64| (-WORKS..size + WORKS).contains(&v);
            if !is_near(from.x) || !is_near(from.y) {
                continue;
            }
            if segment.is_bridge(along) || segment.is_tunnel(along) {
                continue;
            }
            let wall = own.iter().map(|mouth| {
                let before = (mouth.along - along) * if mouth.is_first { 1.0 } else { -1.0 };
                if (0.0..mouth.walled).contains(&before) {
                    mouth.wall(before)
                } else {
                    0.0
                }
            });
            let wall = wall.fold(0.0, f64::max);
            // The portals this place lies before: it is not cut through to behind them.
            let faced: Vec<&Mouth> = mouths
                .iter()
                .filter(|mouth| {
                    let (before, aside) = mouth.local(at);
                    (-0.1..FACED).contains(&before) && aside.abs() < FACED
                })
                .collect();
            let bed = segment.profile.height(along);
            let gradient = segment.profile.gradient(along);
            let middle = (from / step).round().as_i64vec2();
            let last = side as i64 - 1;
            for row in (middle.y - reach).max(0)..=(middle.y + reach).min(last) {
                for column in (middle.x - reach).max(0)..=(middle.x + reach).min(last) {
                    let sample = corner + DVec2::new(column as f64, row as f64) * step;
                    let distance = sample.distance(at);
                    // A station stands beside its track, on the level of the bed.
                    let is_left = (at - sample).dot(perp(direction)) > 0.0;
                    let distance = if *platform == Some(is_left) {
                        (distance - STATION_YARD).max(0.0)
                    } else {
                        distance
                    };
                    let near = &mut nearest[row as usize * side + column as usize];
                    let is_behind = |mouth: &&Mouth| {
                        let (before, aside) = mouth.local(sample);
                        before < -tunnels::RISE && before > -FACED && aside.abs() < FACED
                    };
                    if distance < near.distance && !faced.iter().any(is_behind) {
                        *near = Nearest {
                            distance,
                            bed: bed + gradient * (sample - at).dot(direction),
                            wall,
                        };
                    }
                }
            }
        }
    }
    nearest
        .into_iter()
        .enumerate()
        .map(|(index, near)| {
            let at = corner + DVec2::new((index % side) as f64, (index / side) as f64) * step;
            let ground = land.height(at);
            let Nearest {
                distance,
                bed,
                wall,
            } = near;
            let mut height = ground;
            let mut room = OPEN;
            if distance <= WORKS {
                let bank = (distance - HALF_FORMATION).max(0.0) / BANK;
                // Behind a wall the ground begins at its top; where the wall runs out, at its foot.
                let share = wall.min(1.0);
                let begins = HALF_FORMATION + (tunnels::BEHIND - HALF_FORMATION) * share;
                let cut = if distance < begins {
                    0.0
                } else {
                    wall + (distance - begins) / BANK
                };
                height = ground.clamp(bed - bank, bed + cut);
                // By how much the ground lies clear of being banked up or dug away, as metres to the side.
                let clear = (bed + cut - ground).min(ground - bed + bank) * BANK;
                room = clear
                    .min(distance - HALF_FORMATION - VERGE)
                    .clamp(-OPEN, OPEN);
            }
            for mouth in mouths {
                let own = behind(mouth, at, height);
                if (own - height).abs() > 0.1 {
                    room = -OPEN;
                }
                height = own;
            }
            Sample {
                height: height as f32,
                bare: ((height - ground).abs() / 1.2).min(1.0) as f32,
                near: 1.0
                    - smooth(
                        HALF_FORMATION as f32,
                        HALF_FORMATION as f32 + 3.0,
                        distance.min(1e6) as f32,
                    ),
                room: room as f32,
            }
        })
        .collect()
}

/// The ground at `at` as the portal `mouth` leaves it: level with the top of its wall right behind
/// it, and from there up or down to the land.
fn behind(mouth: &Mouth, at: DVec2, height: f64) -> f64 {
    let (before, aside) = mouth.local(at);
    if !(-FACED..-tunnels::RISE).contains(&before) || aside.abs() > FACED {
        return height;
    }
    let back = -before - tunnels::RISE;
    let beside = (aside.abs() - tunnels::HALF).max(0.0);
    let top = mouth.at.y + tunnels::TOP + 0.1;
    let most = top + (back + (aside.abs() - tunnels::BEHIND).max(0.0)) / BANK;
    let least = top - (beside + (back - 5.0).max(0.0)) / BANK;
    height.min(most).max(least)
}

/// A chunk's fine heights and which of its cells the earthworks reshape.
struct Works {
    corner: DVec2,
    samples: Vec<Sample>,
    cells: Vec<bool>,
}

impl Works {
    fn at(&self, column: usize, row: usize) -> DVec2 {
        self.corner + DVec2::new(column as f64 - 1.0, row as f64 - 1.0) * STEP
    }

    /// The earthworks of `segments` in the chunk with the given corner, if any reach it.
    fn new(land: &Terrain, segments: &[Bed], mouths: &[Mouth], corner: DVec2) -> Option<Self> {
        if segments.is_empty() {
            return None;
        }
        let mut works = Self {
            corner,
            samples: relief(land, segments, mouths, corner - STEP, WIDE, STEP),
            cells: vec![false; CELLS * CELLS],
        };
        for row in 0..WIDE {
            for column in 0..WIDE {
                let sample = works.samples[row * WIDE + column];
                if sample.bare <= 1e-3 && sample.near <= 1e-3 {
                    continue;
                }
                // Every cell the sample is a corner of.
                for (down, right) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                    let cell = |sample: usize, back: usize| {
                        (sample as i64 - 1 - back as i64).div_euclid(FINE as i64)
                    };
                    let (x, y) = (cell(column, right), cell(row, down));
                    let inside = 0..CELLS as i64;
                    if inside.contains(&x) && inside.contains(&y) {
                        works.cells[y as usize * CELLS + x as usize] = true;
                    }
                }
            }
        }
        Some(works)
    }

    /// The height at `at` as the fine cells show it on their edges.
    fn on_edge(&self, at: DVec2) -> f32 {
        let place = ((at - self.corner) / STEP + 1.0).max(DVec2::ZERO);
        let first = (place + 1e-6).floor().min(DVec2::splat(WIDE as f64 - 1.0));
        let part = (place - first).max(DVec2::ZERO);
        let height = |right: f64, down: f64| {
            let last = WIDE as f64 - 1.0;
            let column = (first.x + right).min(last) as usize;
            self.samples[(first.y + down).min(last) as usize * WIDE + column].height
        };
        if part.x > 1e-3 {
            height(0.0, 0.0) * (1.0 - part.x as f32) + height(1.0, 0.0) * part.x as f32
        } else {
            height(0.0, 0.0) * (1.0 - part.y as f32) + height(0.0, 1.0) * part.y as f32
        }
    }

    fn normal(&self, column: usize, row: usize) -> Vec3 {
        let height = |column: usize, row: usize| self.samples[row * WIDE + column].height;
        Vec3::new(
            height(column - 1, row) - height(column + 1, row),
            2.0 * STEP as f32,
            height(column, row - 1) - height(column, row + 1),
        )
        .normalize()
    }
}

/// Whether a bit of ground at `at`, whose lowest corner is at `low`, stands in the opening of a
/// portal, where it gives way to the bore. What lies on top of the portal stays.
fn is_in_bore(mouth: &Mouth, at: DVec2, low: f32) -> bool {
    let (before, aside) = mouth.local(at);
    (-tunnels::DEPTH..-tunnels::RISE + 1.0).contains(&before)
        && aside.abs() < tunnels::CLEAR
        && f64::from(low) < mouth.at.y + tunnels::TOP - 1.0
}

/// A corner of the ground.
#[derive(Clone, Copy)]
struct Corner {
    at: Vec3,
    normal: Vec3,
    color: Vec4,
    cover: Cover,
    /// How many metres it is to what is built, where nothing grows (`Sample::room`).
    room: f32,
}

impl Corner {
    fn flat(&self) -> DVec2 {
        DVec2::new(self.at.x.into(), self.at.z.into())
    }

    /// The corner `share` of the way to `other`.
    fn towards(&self, other: &Self, share: f32) -> Self {
        Self {
            at: self.at.lerp(other.at, share),
            normal: self.normal.lerp(other.normal, share).normalize_or(Vec3::Y),
            color: self.color.lerp(other.color, share),
            cover: std::array::from_fn(|index| {
                self.cover[index] + (other.cover[index] - self.cover[index]) * share
            }),
            room: self.room + (other.room - self.room) * share,
        }
    }
}

/// A chunk of the ground: the open land, and the fields on it by what grows there.
#[derive(Default)]
pub struct Chunk {
    pub ground: MeshData,
    pub crops: Vec<(Crop, MeshData)>,
}

/// How a cell of the land nothing is built on is drawn.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Grain {
    Plain,
    /// In small steps, for what is painted there.
    Small,
    /// In small steps along a curve through the land's samples: a shore.
    Curved,
}

/// The land's height at `at` on a curve through its samples, not on the triangles between them.
fn curved(land: &Terrain, at: DVec2) -> f64 {
    let grid = (at + MAP_SIZE / 2.0) / CELL;
    let cell = grid.floor();
    let part = grid - cell;
    let sample = |column: i64, row: i64| {
        let last = SIDE as i64 - 1;
        land.sample(
            (cell.x as i64 + column).clamp(0, last) as usize,
            (cell.y as i64 + row).clamp(0, last) as usize,
        )
    };
    let through = |[a, b, c, d]: [f64; 4], t: f64| {
        let bend = 2.0 * a - 5.0 * b + 4.0 * c - d + (3.0 * (b - c) + d - a) * t;
        b + 0.5 * t * (c - a + t * bend)
    };
    let rows =
        [-1, 0, 1, 2].map(|row| through([-1, 0, 1, 2].map(|column| sample(column, row)), part.x));
    through(rows, part.y)
}

/// Chunk (`column`, `row`) in world space, reshaped by the `segments` near it.
#[must_use]
pub fn chunk(scenery: &Scenery, segments: &[Bed], (column, row): (usize, usize)) -> Chunk {
    let land = scenery.land;
    let (first_column, first_row) = (column * CELLS, row * CELLS);
    let mouths: Vec<Mouth> = segments
        .iter()
        .flat_map(|(segment, _)| tunnels::mouths_of(segment))
        .collect();
    let corner = Terrain::sample_position(first_column, first_row);
    let works = Works::new(land, segments, &mouths, corner);
    // Whether a cell, counted from this chunk's corner, lies at a portal.
    let is_at_mouth = |x: i64, y: i64| {
        let middle = corner + DVec2::new(x as f64 + 0.5, y as f64 + 0.5) * CELL;
        mouths.iter().any(|mouth| {
            let (before, aside) = mouth.local(middle);
            let along = before.clamp(-tunnels::DEPTH, mouth.walled);
            (before - along).hypot(aside) < NEAR
        })
    };
    let paint = Paint::new(scenery, corner);
    let mut corners: Vec<Corner> = Vec::new();
    let mut push = |at: DVec2, normal: Vec3, sample: Sample| {
        let (color, cover) = paint.at(at, normal, sample);
        corners.push(Corner {
            at: Vec3::new(at.x as f32, sample.height, at.y as f32),
            normal,
            color,
            cover,
            room: sample.room,
        });
        corners.len() as u32 - 1
    };
    let open = |height: f32| Sample {
        height,
        bare: 0.0,
        near: 0.0,
        room: OPEN as f32,
    };
    let mut indices = Vec::new();
    let mut quad = |a: u32, b: u32, c: u32, d: u32| {
        // a b over c d, split as the simulation's surface is.
        indices.extend([a, c, b, b, c, d]);
    };
    let sample =
        |column: usize, row: usize| land.sample(column.min(SIDE - 1), row.min(SIDE - 1)) as f32;
    // The way the ground faces at one of the land's samples.
    let facing = |column: usize, row: usize| {
        Vec3::new(
            sample(column.saturating_sub(1), row) - sample(column + 1, row),
            2.0 * CELL as f32,
            sample(column, row.saturating_sub(1)) - sample(column, row + 1),
        )
        .normalize()
    };
    // The land's own samples, shared by the cells nothing reshapes.
    for y in 0..=CELLS {
        for x in 0..=CELLS {
            let (column, row) = (first_column + x, first_row + y);
            push(
                Terrain::sample_position(column, row),
                facing(column, row),
                open(sample(column, row)),
            );
        }
    }
    let is_worked = |x: usize, y: usize| {
        let worked = |works: &Works| works.cells[y * CELLS + x];
        works.as_ref().is_some_and(worked) || is_at_mouth(x as i64, y as i64)
    };
    // Cells of other chunks as this one would draw them, so that both sides of an edge agree.
    let grain = |x: i64, y: i64| {
        let (column, row) = (first_column as i64 + x, first_row as i64 + y);
        let inside = 0..SIDE as i64 - 1;
        if !inside.contains(&column) || !inside.contains(&row) {
            return Grain::Plain;
        }
        let around = (-1..=2).flat_map(|down| (-1..=2).map(move |right| (right, down)));
        let (low, high) = around.fold((f32::MAX, f32::MIN), |(low, high), (right, down)| {
            let height = sample(
                (column + right).max(0) as usize,
                (row + down).max(0) as usize,
            );
            (low.min(height), high.max(height))
        });
        let level = land.water_level() as f32;
        if low < level + 0.1 && high > level - 0.1 {
            return Grain::Curved;
        }
        let middle = corner + DVec2::new(x as f64 + 0.5, y as f64 + 0.5) * CELL;
        if paint.is_trodden(middle) {
            Grain::Small
        } else {
            Grain::Plain
        }
    };
    for y in 0..CELLS {
        for x in 0..CELLS {
            match &works {
                Some(works) if is_at_mouth(x as i64, y as i64) => {
                    let first = corner + DVec2::new(x as f64, y as f64) * CELL;
                    let side = FINER + 3;
                    let start = first - FINER_STEP;
                    let samples = relief(land, segments, &mouths, start, side, FINER_STEP);
                    let height = |column: usize, row: usize| samples[row * side + column].height;
                    let around = [(-1, 0), (1, 0), (0, -1), (0, 1)]
                        .map(|(right, down)| is_at_mouth(x as i64 + right, y as i64 + down));
                    let mut first_corner = u32::MAX;
                    for down in 0..=FINER {
                        for right in 0..=FINER {
                            let (column, row) = (right + 1, down + 1);
                            let at = first + DVec2::new(right as f64, down as f64) * FINER_STEP;
                            let mut own = samples[row * side + column];
                            // Where a cell with fewer samples begins, it meets that.
                            let meets = (right == 0 && !around[0])
                                || (right == FINER && !around[1])
                                || (down == 0 && !around[2])
                                || (down == FINER && !around[3]);
                            if meets {
                                own.height = works.on_edge(at);
                            }
                            let normal = Vec3::new(
                                height(column - 1, row) - height(column + 1, row),
                                2.0 * FINER_STEP as f32,
                                height(column, row - 1) - height(column, row + 1),
                            );
                            let corner = push(at, normal.normalize(), own);
                            first_corner = first_corner.min(corner);
                        }
                    }
                    for down in 0..FINER {
                        for right in 0..FINER {
                            let middle = DVec2::new(right as f64 + 0.5, down as f64 + 0.5);
                            // The ground goes up inside the portal, but not in its bore.
                            let middle = first + middle * FINER_STEP;
                            let low = [(1, 1), (2, 1), (1, 2), (2, 2)]
                                .map(|(x, y)| height(right + x, down + y))
                                .into_iter()
                                .fold(f32::MAX, f32::min);
                            if mouths.iter().any(|mouth| is_in_bore(mouth, middle, low)) {
                                continue;
                            }
                            let a = first_corner + (down * (FINER + 1) + right) as u32;
                            let c = a + FINER as u32 + 1;
                            quad(a, a + 1, c, c + 1);
                        }
                    }
                }
                Some(works) if works.cells[y * CELLS + x] => {
                    let first = (0..=FINE)
                        .flat_map(|down| (0..=FINE).map(move |right| (right, down)))
                        .map(|(right, down)| {
                            let (column, row) = (x * FINE + right + 1, y * FINE + down + 1);
                            push(
                                works.at(column, row),
                                works.normal(column, row),
                                works.samples[row * WIDE + column],
                            )
                        })
                        .min()
                        .expect("a cell has corners");
                    for down in 0..FINE as u32 {
                        for right in 0..FINE as u32 {
                            let a = first + down * (FINE as u32 + 1) + right;
                            let c = a + FINE as u32 + 1;
                            quad(a, a + 1, c, c + 1);
                        }
                    }
                }
                _ => {
                    let own = grain(x as i64, y as i64);
                    let a = (y * (CELLS + 1) + x) as u32;
                    let c = a + CELLS as u32 + 1;
                    if own == Grain::Plain {
                        quad(a, a + 1, c, c + 1);
                        continue;
                    }
                    // A curved cell meets the straight edge of one that is not.
                    let bends = |right: i64, down: i64| {
                        let (x, y) = (x as i64 + right, y as i64 + down);
                        let inside = 0..CELLS as i64;
                        let is_ours = inside.contains(&x) && inside.contains(&y);
                        let worked = is_ours && is_worked(x as usize, y as usize);
                        // What is built in the next chunk is not known here.
                        own == Grain::Curved && is_ours && !worked && grain(x, y) == own
                    };
                    let around = [(-1, 0), (1, 0), (0, -1), (0, 1)].map(|(x, y)| bends(x, y));
                    let first = corner + DVec2::new(x as f64, y as f64) * CELL;
                    let normals = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(right, down)| {
                        facing(first_column + x + right, first_row + y + down)
                    });
                    let mut first_corner = u32::MAX;
                    for down in 0..=FINE {
                        for right in 0..=FINE {
                            let at = first + DVec2::new(right as f64, down as f64) * STEP;
                            let straight = (right == 0 && !around[0])
                                || (right == FINE && !around[1])
                                || (down == 0 && !around[2])
                                || (down == FINE && !around[3]);
                            let height = if own == Grain::Curved && !straight {
                                curved(land, at)
                            } else {
                                land.height(at)
                            };
                            let (u, v) = (right as f32 / FINE as f32, down as f32 / FINE as f32);
                            let normal = normals[0]
                                .lerp(normals[1], u)
                                .lerp(normals[2].lerp(normals[3], u), v);
                            let corner = push(at, normal.normalize(), open(height as f32));
                            first_corner = first_corner.min(corner);
                        }
                    }
                    for down in 0..FINE as u32 {
                        for right in 0..FINE as u32 {
                            let a = first_corner + down * (FINE as u32 + 1) + right;
                            let c = a + FINE as u32 + 1;
                            quad(a, a + 1, c, c + 1);
                        }
                    }
                }
            }
        }
    }
    carve(&corners, &indices, &paint.fields)
}

/// A mesh of the ground under construction; its corners are the ones of a list, or new.
#[derive(Default)]
struct Patch {
    mesh: MeshData,
    /// Where the corners of the list are in it.
    known: std::collections::HashMap<u32, u32>,
}

impl Patch {
    fn push(&mut self, corner: &Corner, field: Option<&Field>) -> u32 {
        let mesh = &mut self.mesh;
        mesh.positions.push(corner.at);
        mesh.normals.push(corner.normal);
        match field {
            Some(field) => {
                let local = field.local(corner.flat()).as_vec2() / SOWN;
                mesh.uvs.push(local);
                // What a field bears is as bright as the light and the season make it.
                let shine = 0.86 + 0.28 * scatter(field.middle.round() + 3.0);
                mesh.colors.push(Vec3::splat(shine).extend(1.0));
            }
            None => {
                let bytes = corner
                    .cover
                    .map(|share| (share.clamp(0.0, 1.0) * 255.0) as u8);
                mesh.colors.push(corner.color);
                mesh.surface_mask.push(bytes);
            }
        }
        mesh.positions.len() as u32 - 1
    }

    fn corner(&mut self, corners: &[Corner], index: u32, field: Option<&Field>) {
        let place = match self.known.get(&index) {
            Some(place) => *place,
            None => {
                let place = self.push(&corners[index as usize], field);
                self.known.insert(index, place);
                place
            }
        };
        self.mesh.indices.push(place);
    }

    fn polygon(&mut self, polygon: &[Corner], field: Option<&Field>) {
        let places: Vec<u32> = polygon.iter().map(|c| self.push(c, field)).collect();
        for pair in places[1..].windows(2) {
            self.mesh.indices.extend([places[0], pair[0], pair[1]]);
        }
    }
}

/// The parts of `polygon` where `side` is positive and where it is not.
fn cut(polygon: &[Corner], side: impl Fn(&Corner) -> f64) -> [Vec<Corner>; 2] {
    let mut parts = [Vec::new(), Vec::new()];
    for (index, here) in polygon.iter().enumerate() {
        let next = &polygon[(index + 1) % polygon.len()];
        let (a, b) = (side(here), side(next));
        parts[usize::from(a <= 0.0)].push(*here);
        if (a > 0.0) != (b > 0.0) {
            let between = here.towards(next, (a / (a - b)) as f32);
            parts[0].push(between);
            parts[1].push(between);
        }
    }
    parts.map(|part| if part.len() < 3 { Vec::new() } else { part })
}

/// Cuts the crops of `fields` out of the ground's triangles.
fn carve(corners: &[Corner], indices: &[u32], fields: &[&Field]) -> Chunk {
    let mut ground = Patch::default();
    let mut crops: Vec<(&Field, Patch)> = Vec::new();
    let sown: Vec<&Field> = fields
        .iter()
        .filter(|field| field.crop != Crop::Pasture)
        .copied()
        .collect();
    'triangles: for triangle in indices.as_chunks::<3>().0 {
        let ends = triangle.map(|index| corners[index as usize]);
        let middle = ends.iter().map(Corner::flat).sum::<DVec2>() / 3.0;
        // What of the triangle no field has yet.
        let mut left: Vec<Vec<Corner>> = Vec::new();
        let mut is_cut = false;
        for field in sown
            .iter()
            .filter(|field| field.holds(middle, HEADLAND - CELL))
        {
            if ends.iter().all(|end| end.room <= 0.0) {
                break;
            }
            let place = crops
                .iter()
                .position(|(other, _)| std::ptr::eq(*other, *field));
            let place = place.unwrap_or_else(|| {
                crops.push((field, Patch::default()));
                crops.len() - 1
            });
            let crop = &mut crops[place].1;
            let grows = |end: &Corner| end.room > 0.0 && field.holds(end.flat(), HEADLAND);
            if ends.iter().all(grows) {
                for index in triangle {
                    crop.corner(corners, *index, Some(field));
                }
                continue 'triangles;
            }
            let half = field.half - HEADLAND;
            let whole = if is_cut {
                std::mem::take(&mut left)
            } else {
                vec![ends.to_vec()]
            };
            let mut rest = Vec::new();
            let mut is_met = false;
            for mut inside in whole {
                let [free, built] = cut(&inside, |corner| corner.room.into());
                if !built.is_empty() {
                    rest.push(built);
                }
                inside = free;
                for (axis, sign) in [(0, 1.0), (0, -1.0), (1, 1.0), (1, -1.0)] {
                    if inside.is_empty() {
                        break;
                    }
                    let [within, beyond] = cut(&inside, |corner| {
                        half[axis] - sign * field.local(corner.flat())[axis]
                    });
                    if !beyond.is_empty() {
                        rest.push(beyond);
                    }
                    inside = within;
                }
                if !inside.is_empty() {
                    crop.polygon(&inside, Some(field));
                    is_met = true;
                }
            }
            // A field that is only near leaves what it found.
            if is_met || is_cut {
                (left, is_cut) = (rest, true);
            }
        }
        // A triangle nothing was cut from keeps the corners it shares with others.
        if is_cut {
            for polygon in &left {
                ground.polygon(polygon, None);
            }
        } else {
            for index in triangle {
                ground.corner(corners, *index, None);
            }
        }
    }
    let mut merged: Vec<(Crop, MeshData)> = Vec::new();
    for (field, patch) in crops {
        let mesh = match merged.iter_mut().find(|(crop, _)| *crop == field.crop) {
            Some((_, mesh)) => mesh,
            None => {
                merged.push((field.crop, MeshData::default()));
                &mut merged.last_mut().expect("it was just added").1
            }
        };
        let first = mesh.positions.len() as u32;
        mesh.positions.extend(patch.mesh.positions);
        mesh.normals.extend(patch.mesh.normals);
        mesh.uvs.extend(patch.mesh.uvs);
        mesh.colors.extend(patch.mesh.colors);
        let indices = patch.mesh.indices.into_iter();
        mesh.indices.extend(indices.map(|index| first + index));
    }
    merged.retain(|(_, mesh)| !mesh.indices.is_empty());
    Chunk {
        ground: ground.mesh,
        crops: merged,
    }
}

/// The cut edge of the map all round, down to below the lakes.
#[must_use]
pub fn edge(land: &Terrain) -> MeshData {
    let mut mesh = MeshData::default();
    let last = SIDE - 1;
    let floor = land.water_level() as f32 - EDGE;
    type Along = fn(usize, usize) -> (usize, usize);
    let sides: [(Along, Vec3); 4] = [
        (|i, last| (last - i, 0), Vec3::NEG_Z),
        (|i, last| (i, last), Vec3::Z),
        (|i, _| (0, i), Vec3::NEG_X),
        (|i, last| (last, last - i), Vec3::X),
    ];
    for (place, normal) in sides {
        for index in 0..=last {
            let (column, row) = place(index, last);
            let at = Terrain::sample_position(column, row).as_vec2();
            let height = land.sample(column, row) as f32;
            for (y, color) in [(height, 0x6f5a3e), (floor, 0x3b3026)] {
                mesh.positions.push(Vec3::new(at.x, y, at.y));
                mesh.normals.push(normal);
                mesh.colors.push(rgb(color).extend(1.0));
            }
            if index > 0 {
                let top = mesh.positions.len() as u32 - 4;
                mesh.indices
                    .extend([top, top + 1, top + 2, top + 2, top + 1, top + 3]);
            }
        }
    }
    mesh
}

/// What the ground looks like: its colour, and what lies on it.
struct Paint<'a> {
    scenery: Scenery<'a>,
    /// Those a chunk can show.
    fields: Vec<&'a Field>,
    lanes: Vec<&'a Lane>,
}

/// The colours the ground has from afar, in the order of [`LAYERS`]; what lies on it is painted with them whatever the
/// brightness of its picture.
const COLORS: [u32; LAYERS.len()] = [0x7f9447, 0x54613a, 0x937f59, 0x8d8779, 0x8b8171];
const SHORE: u32 = 0xa99b72;

impl<'a> Paint<'a> {
    /// For the chunk with its corner there.
    fn new(scenery: &Scenery<'a>, corner: DVec2) -> Self {
        let middle = corner + CELL * CELLS as f64 / 2.0;
        let reach = CELL * CELLS as f64 * 0.75;
        let fields = scenery.farmland.fields.iter();
        let lanes = scenery.farmland.lanes.iter().chain(scenery.lanes);
        Self {
            scenery: *scenery,
            fields: fields
                .filter(|field| field.middle.distance(middle) < reach + field.half.length())
                .collect(),
            lanes: lanes.filter(|lane| lane.distance(middle) < reach).collect(),
        }
    }

    /// Whether a lane crosses the cell round `middle`.
    fn is_trodden(&self, middle: DVec2) -> bool {
        let reach = CELL * 0.75;
        self.lanes
            .iter()
            .any(|lane| lane.distance(middle) < reach + lane.half)
    }

    fn at(&self, at: DVec2, normal: Vec3, sample: Sample) -> (Vec4, Cover) {
        let Scenery {
            land,
            sites,
            shades,
            ..
        } = self.scenery;
        let broad = noise(at / 640.0 + 17.0);
        let patch = noise(at / 190.0) * 0.6 + noise(at / 47.0) * 0.4;
        let small = noise(at / 13.0 + 5.0);
        let woods = land.woods(at) as f32;
        let shore = sample.height - land.water_level() as f32;

        // Grass: lush in the hollows and by the water, dry on the heights.
        let blotch = noise(at / 88.0 + 71.0);
        let dry = 0.40 * broad + 0.34 * patch + 0.26 * blotch + smooth(18.0, 70.0, shore) * 0.25;
        // The means of many noises lie close together.
        let dry = (dry - 0.5) * 2.1 + 0.5;
        let mut grass = rgb(0x567233)
            .lerp(rgb(0x748a45), smooth(0.10, 0.50, dry))
            .lerp(rgb(0x99975a), smooth(0.48, 1.05, dry));
        grass = grass.lerp(rgb(0x5d8038), 0.7 * (1.0 - smooth(1.0, 7.0, shore)));
        // Tussocks, and what cattle and frost have left.
        grass *= 0.42 + 0.60 * small + 0.56 * noise(at / 27.0 + 9.0);
        if let Some(field) = self.fields.iter().find(|field| field.holds(at, 0.0)) {
            // Pasture is one green from hedge to hedge.
            let tone = scatter(field.middle.round());
            let kept = rgb(0x5a7a35).lerp(rgb(0x82964c), tone);
            grass = grass.lerp(kept * (0.92 + 0.16 * small), 0.75);
        }

        let mut cover = [0.0; LAYERS.len() - 1];
        let [forest, path, gravel, rock] = &mut cover;
        *forest = smooth(0.42, 0.66, woods + 0.22 * (small - 0.5));
        // Rough grass in the open, too.
        *forest = forest.max(0.75 * smooth(0.50, 0.72, blotch) * smooth(0.40, 0.62, small));
        let sand = 1.0 - smooth(0.12, 0.75, shore + 0.9 * (small - 0.5));
        let steep = 1.0 - smooth(0.80, 0.91, normal.y + 0.08 * (small - 0.5));
        *rock = steep * (1.0 - sample.near);
        for site in sites.iter().filter(|site| site.kind != SiteKind::Town) {
            let far = site.at.distance(at) as f32 + patch * 14.0 + small * 6.0;
            let yard = 1.0 - smooth(32.0, 52.0, far);
            match site.kind {
                SiteKind::Colliery => {
                    *gravel = gravel.max(yard);
                    *path = path.max(yard);
                }
                _ => *path = path.max(0.92 * yard),
            }
        }
        for lane in &self.lanes {
            let off = lane.distance(at) as f32 + 0.8 * (small - 0.5);
            let half = lane.half as f32;
            *path = path.max(0.95 * (1.0 - smooth(half - 0.5, half + 1.3, off)));
        }
        // Bare earth on the banks, and what trains and feet leave beside a track.
        *path = path.max(sample.bare * 0.9);
        *gravel = gravel.max(0.4 * sample.near * (0.4 + 1.2 * small).min(1.0));
        *path = path.max(0.8 * sample.near);

        *path = path.max(sand);

        // What the pictures are multiplied by to come out in these colours.
        let mut colors = COLORS.map(rgb);
        colors[0] = grass;
        let beach = rgb(SHORE).lerp(rgb(0x5f6f5c), 1.0 - smooth(-4.0, 0.0, shore));
        colors[2] = colors[2].lerp(beach, sand);
        for site in sites.iter().filter(|site| site.kind == SiteKind::Colliery) {
            let far = site.at.distance(at) as f32;
            colors[3] = colors[3].lerp(rgb(0x57534d), 1.0 - smooth(40.0, 70.0, far));
            colors[2] = colors[2].lerp(rgb(0x5f594f), 1.0 - smooth(40.0, 70.0, far));
        }
        let (mut wanted, mut shade) = (colors[0], shades[0]);
        for (index, share) in cover.iter().enumerate() {
            wanted = wanted.lerp(colors[index + 1], *share);
            shade = shade.lerp(shades[index + 1], *share);
        }
        ((wanted / shade.max(Vec3::splat(0.01))).extend(1.0), cover)
    }
}

fn smooth(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A number in 0..1 for a whole-numbered place, for looks only.
#[must_use]
pub fn scatter(at: DVec2) -> f32 {
    let mut hash = (at.x as i64 as u64)
        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
        .wrapping_add((at.y as i64 as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f));
    hash = (hash ^ (hash >> 29)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    hash ^= hash >> 32;
    (hash & 0xff_ffff) as f32 / 16_777_216.0
}

/// Smooth noise in 0..1.
#[must_use]
pub fn noise(at: DVec2) -> f32 {
    let cell = at.floor();
    let part = (at - cell).as_vec2();
    let part = part * part * (3.0 - 2.0 * part);
    let corner = |x: f64, y: f64| scatter(cell + DVec2::new(x, y));
    let top = corner(0.0, 0.0) * (1.0 - part.x) + corner(1.0, 0.0) * part.x;
    let bottom = corner(0.0, 1.0) * (1.0 - part.x) + corner(1.0, 1.0) * part.x;
    top * (1.0 - part.y) + bottom * part.y
}

#[cfg(test)]
mod tests {
    use super::*;
    use railhead_sim::command::{Anchor, Command, Course};
    use railhead_sim::crossing::Crossing;
    use railhead_sim::scenario::Scenario;
    use railhead_sim::world::World;

    /// The chunk (4, 4) of land without anything on it.
    fn bare(land: &Terrain, segments: &[Bed]) -> MeshData {
        let scenery = Scenery {
            land,
            sites: &[],
            farmland: &Farmland::default(),
            lanes: &[],
            shades: &[Vec3::ONE; LAYERS.len()],
        };
        chunk(&scenery, segments, (4, 4)).ground
    }

    #[test]
    fn crops_are_cut_out_of_the_ground_without_a_gap() {
        let land = Terrain::from_fn(-50.0, |at| (at.x / 40.0).sin() * 3.0);
        let farmland = Farmland {
            fields: vec![Field {
                middle: DVec2::new(250.0, 260.0),
                along: DVec2::from_angle(0.4),
                half: DVec2::new(60.0, 35.0),
                crop: Crop::Plough,
            }],
            lanes: Vec::new(),
        };
        let scenery = Scenery {
            land: &land,
            sites: &[],
            farmland: &farmland,
            lanes: &[],
            shades: &[Vec3::ONE; LAYERS.len()],
        };
        let Chunk { ground, crops } = chunk(&scenery, &[], (4, 4));
        // Seen from above, every triangle facing up.
        let area = |mesh: &MeshData| -> f64 {
            let corners = mesh.indices.chunks(3).map(|corner| {
                let [a, b, c] = [0, 1, 2].map(|i| mesh.positions[corner[i] as usize].as_dvec3());
                (b - a).cross(c - a).y / 2.0
            });
            corners.inspect(|area| assert!(*area > -1e-3)).sum()
        };
        let [(Crop::Plough, crop)] = &crops[..] else {
            panic!("{} crops", crops.len());
        };
        let field = (120.0 - 2.0 * HEADLAND) * (70.0 - 2.0 * HEADLAND);
        assert!((area(crop) - field).abs() < 1.0, "{}", area(crop));
        assert!((area(crop) + area(&ground) - 512.0 * 512.0).abs() < 1.0);
    }

    #[test]
    fn a_field_ends_in_a_line_beside_a_track() {
        let land = Terrain::from_fn(-50.0, |_| 10.0);
        let mut world = World::with(1, Scenario::FIRST_PAYING_LINE, land.clone(), Vec::new());
        let [from, to] = [DVec2::new(60.0, 200.0), DVec2::new(440.0, 290.0)];
        let lay = Command::LayTrack {
            from: Anchor::Ground(from),
            to: Anchor::Ground(to),
            gradient: 0.005,
            crossing: Crossing::Level,
            double: false,
            course: Course::default(),
        };
        world.apply(&lay).expect("the line is laid");
        let segments: Vec<Bed> = world.network.segments.values().map(|s| (s, None)).collect();
        let field = Field {
            middle: DVec2::new(250.0, 245.0),
            along: DVec2::from_angle(0.5),
            half: DVec2::new(70.0, 50.0),
            crop: Crop::Plough,
        };
        let farmland = Farmland {
            fields: vec![field],
            lanes: Vec::new(),
        };
        let scenery = Scenery {
            land: &land,
            sites: &[],
            farmland: &farmland,
            lanes: &[],
            shades: &[Vec3::ONE; LAYERS.len()],
        };
        let Chunk { crops, .. } = chunk(&scenery, &segments, (4, 4));
        let mesh = &crops[0].1;
        let away = |at: Vec3| {
            let at = DVec2::new(at.x.into(), at.z.into());
            segments[0].0.path.nearest(at).1
        };
        let verge = HALF_FORMATION + VERGE;
        let nearest = mesh.positions.iter().map(|at| away(*at));
        let nearest = nearest.fold(f64::INFINITY, f64::min);
        assert!((nearest - verge).abs() < 0.3, "{nearest} m from the track");
        // What the track takes is a band as wide as its verge, without steps.
        let area: f64 = mesh
            .indices
            .chunks(3)
            .map(|corner| {
                let [a, b, c] = [0, 1, 2].map(|i| mesh.positions[corner[i] as usize].as_dvec3());
                (b - a).cross(c - a).y / 2.0
            })
            .sum();
        let whole = (140.0 - 2.0 * HEADLAND) * (100.0 - 2.0 * HEADLAND);
        let slant = (to - from).normalize().dot(DVec2::from_angle(0.5));
        let band = 2.0 * verge * (140.0 - 2.0 * HEADLAND) / slant;
        assert!(
            (whole - area - band).abs() < 0.03 * band,
            "{} for {band}",
            whole - area
        );
    }

    #[test]
    fn the_ground_makes_room_for_a_cutting_and_faces_up() {
        // A ridge across the line, 5 m high.
        let land = Terrain::from_fn(-50.0, |at| (5.0 - (at.x - 200.0).abs() / 12.0).max(0.0));
        let mut world = World::with(1, Scenario::FIRST_PAYING_LINE, land, Vec::new());
        let lay = Command::LayTrack {
            from: Anchor::Ground(DVec2::new(60.0, 250.0)),
            to: Anchor::Ground(DVec2::new(400.0, 250.0)),
            gradient: 0.005,
            crossing: Crossing::Level,
            double: false,
            course: Course::default(),
        };
        world.apply(&lay).expect("the line is laid");
        let segments: Vec<Bed> = world.network.segments.values().map(|s| (s, None)).collect();
        assert_eq!(touched(segments[0].0), [(4, 4)]);
        let mesh = bare(&world.land, &segments);
        for corner in mesh.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| mesh.positions[corner[i] as usize]);
            assert!((b - a).cross(c - a).y > 0.0);
        }
        for (at, _) in mesh
            .positions
            .iter()
            .zip(&mesh.normals)
            .filter(|(at, _)| (at.z - 250.0).abs() < 1.0 && (70.0..390.0).contains(&at.x))
        {
            let (along, _) = segments[0]
                .0
                .path
                .nearest(DVec2::new(f64::from(at.x), f64::from(at.z)));
            let bed = segments[0].0.profile.height(along) as f32;
            assert!((at.y - bed).abs() < 0.2, "{at} over a bed at {bed}");
        }
    }

    #[test]
    fn a_tunnel_leaves_the_hill_whole_and_its_mouths_open() {
        let hill = |at: DVec2| 40.0 * (-((at.x - 256.0) / 90.0).powi(2)).exp();
        let land = Terrain::from_fn(-50.0, hill);
        let mut world = World::with(1, Scenario::FIRST_PAYING_LINE, land, Vec::new());
        let lay = Command::LayTrack {
            from: Anchor::Ground(DVec2::new(20.0, 250.0)),
            to: Anchor::Ground(DVec2::new(492.0, 250.0)),
            gradient: 0.03,
            crossing: Crossing::Level,
            double: false,
            course: Course::default(),
        };
        world.apply(&lay).expect("the line is laid");
        let segments: Vec<Bed> = world.network.segments.values().map(|s| (s, None)).collect();
        let segment = segments[0].0;
        let mouths = tunnels::mouths_of(segment);
        assert_eq!(mouths.len(), 2);
        let mesh = bare(&world.land, &segments);
        // The ground right below or above a place, highest first.
        let over = |at: DVec2| -> Vec<f64> {
            let mut heights = Vec::new();
            for corner in mesh.indices.chunks(3) {
                let [a, b, c] = [0, 1, 2].map(|i| mesh.positions[corner[i] as usize].as_dvec3());
                let flat = |p: glam::DVec3| DVec2::new(p.x, p.z);
                let whole = (flat(b) - flat(a)).perp_dot(flat(c) - flat(a));
                let share = |p: DVec2, q: DVec2| (p - at).perp_dot(q - at) / whole;
                let shares = [
                    share(flat(b), flat(c)),
                    share(flat(c), flat(a)),
                    share(flat(a), flat(b)),
                ];
                if whole != 0.0 && shares.iter().all(|share| *share >= 0.0) {
                    heights.push(shares[0] * a.y + shares[1] * b.y + shares[2] * c.y);
                }
            }
            heights.sort_by(|a, b| b.total_cmp(a));
            heights
        };
        // Whole over the middle of the tunnel.
        let middle = DVec2::new(256.3, 250.2);
        assert!((over(middle)[0] - world.land.height(middle)).abs() < 0.3);
        for mouth in &mouths {
            let place = |before: f64, aside: f64| {
                DVec2::new(mouth.at.x, mouth.at.z)
                    + mouth.out * (before + 0.03)
                    + perp(mouth.out) * (aside + 0.02)
            };
            // Before the mouth the bed is free, and beside it, behind the wall, is the bank.
            for aside in [-4.0, 0.0, 4.0] {
                let free = over(place(6.0, aside))[0] - mouth.at.y;
                assert!(free < 0.5, "{free:.1} m of ground before the mouth");
            }
            assert!(over(place(6.0, 7.5))[0] > mouth.at.y + 4.0);
            // Nothing stands in the bore, and behind the parapet the ground closes over it.
            for before in [-1.2, -1.6] {
                let inside = over(place(before, 0.0));
                let is_free =
                    |height: &f64| *height < mouth.at.y + 0.5 || *height > mouth.at.y + 9.0;
                assert!(inside.iter().all(is_free), "{inside:?} in the bore");
            }
            let behind = over(place(-3.5, 0.0))[0] - mouth.at.y;
            assert!((9.0..12.5).contains(&behind), "{behind:.1} m over the bed");
        }
    }
}
