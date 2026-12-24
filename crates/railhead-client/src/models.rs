//! Stand-ins for the railway kit's models, made of simple solids with vertex colours, and the
//! meshes that follow the land.
//!
//! Metres; x is a vehicle's front or a building's, y is up, the origin on the rails or the ground.
use std::f32::consts::{PI, TAU};

use glam::{DVec2, DVec3, Quat, Vec2, Vec3};
use railhead_sim::cargo::{Cargo, Wagon};
use railhead_sim::places::SiteKind;
use railhead_sim::track::Segment;
use render_engine::mesh::MeshData;

use crate::bridges;
use crate::kit;
use crate::ui::rgb;

/// The top of the rails over the track's bed.
pub const RAIL_TOP: f32 = 0.9;
/// Between the rails' middles. Stock is drawn about twice as large as real.
const GAUGE: f32 = 2.5;
/// The middles of the engine and of its tender within the two's 22 m.
const ENGINE_MIDDLE: f32 = 4.5;
const TENDER_MIDDLE: f32 = -6.5;
/// The length of one piece of platform.
pub const PLATFORM_PIECE: f64 = 15.0;
/// How far a platform's middle is from its track.
pub const PLATFORM_ASIDE: f32 = 6.2;

const IRON: u32 = 0x3a3d40;
const BLACK: u32 = 0x24262a;
const WOOD: u32 = 0x8a6741;
const SLATE: u32 = 0x59616b;
const TILE: u32 = 0xa9553c;
const STONE: u32 = 0xa79c88;
const BRICK: u32 = 0x9a5744;
const LIME: u32 = 0xdcd2bb;
const BRASS: u32 = 0xc9a24a;

/// A mesh under construction, flat shaded.
#[derive(Default)]
pub struct Mold {
    mesh: MeshData,
}

impl Mold {
    #[must_use]
    pub fn mesh(self) -> MeshData {
        self.mesh
    }

    fn shift(&mut self, by: [f32; 3]) {
        for at in &mut self.mesh.positions {
            *at += Vec3::from(by);
        }
    }

    /// A flat polygon, its corners counter-clockwise from outside.
    fn face(&mut self, corners: &[Vec3], color: u32) {
        let normal = (corners[1] - corners[0])
            .cross(corners[2] - corners[0])
            .normalize_or(Vec3::Y);
        let first = self.mesh.positions.len() as u32;
        for corner in corners {
            self.mesh.positions.push(*corner);
            self.mesh.normals.push(normal);
            self.mesh.uvs.push(Vec2::ZERO);
            self.mesh.colors.push(rgb(color).extend(1.0));
        }
        for index in 1..corners.len() as u32 - 1 {
            self.mesh
                .indices
                .extend([first, first + index, first + index + 1]);
        }
    }

    /// A solid between a base and a top polygon of as many corners, both counter-clockwise seen
    /// from above.
    fn hull(&mut self, base: &[Vec3], top: &[Vec3], color: u32) {
        for index in 0..base.len() {
            let next = (index + 1) % base.len();
            let side = [base[index], base[next], top[next], top[index]];
            // A side that ends in an edge or a point has fewer corners.
            let mut corners: Vec<Vec3> = Vec::with_capacity(4);
            for corner in side {
                if corners.iter().all(|other| other.distance(corner) > 1e-4) {
                    corners.push(corner);
                }
            }
            if corners.len() > 2 {
                self.face(&corners, color);
            }
        }
        self.face(top, color);
    }

    /// A box around `center`.
    fn block(&mut self, center: [f32; 3], size: [f32; 3], color: u32) {
        let (c, h) = (Vec3::from(center), Vec3::from(size) / 2.0);
        let ring = |y: f32| {
            [(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)]
                .map(|(x, z)| c + Vec3::new(x * h.x, y * h.y, z * h.z))
        };
        self.hull(&ring(-1.0), &ring(1.0), color);
    }

    /// A gable roof over a `length` (x) by `width` (z) plan whose eaves are at `center`.
    fn roof(&mut self, center: [f32; 3], [length, width]: [f32; 2], height: f32, color: u32) {
        let c = Vec3::from(center);
        let (x, z) = (length / 2.0, width / 2.0);
        let base = [(-x, z), (x, z), (x, -z), (-x, -z)].map(|(x, z)| c + Vec3::new(x, 0.0, z));
        let top = [-x, x, x, -x].map(|x| c + Vec3::new(x, height, 0.0));
        self.hull(&base, &top, color);
    }

    /// A cone or cylinder from `from` to `to`, with the given radii.
    fn turned(&mut self, from: [f32; 3], to: [f32; 3], radii: [f32; 2], sides: usize, color: u32) {
        let (from, to) = (Vec3::from(from), Vec3::from(to));
        let turn = Quat::from_rotation_arc(Vec3::Y, (to - from).normalize());
        let ring = |center: Vec3, radius: f32| -> Vec<Vec3> {
            (0..sides)
                .map(|index| {
                    let angle = -(index as f32) / sides as f32 * TAU;
                    center + turn * (Vec3::new(angle.cos(), 0.0, angle.sin()) * radius)
                })
                .collect()
        };
        let base = ring(from, radii[0]);
        self.hull(&base, &ring(to, radii[1]), color);
        self.face(&base.into_iter().rev().collect::<Vec<_>>(), color);
    }

    /// A round lump.
    fn ball(&mut self, center: [f32; 3], size: [f32; 3], sides: usize, color: u32) {
        let (c, size) = (Vec3::from(center), Vec3::from(size));
        let ring = |lift: f32| -> Vec<Vec3> {
            (0..sides)
                .map(|index| {
                    let angle = -(index as f32) / sides as f32 * TAU;
                    let flat = lift.cos();
                    c + size * Vec3::new(angle.cos() * flat, lift.sin(), angle.sin() * flat)
                })
                .collect()
        };
        for band in 0..4 {
            let lift = |band: usize| -PI / 2.0 + PI * band as f32 / 4.0;
            let (low, high) = (ring(lift(band)), ring(lift(band + 1)));
            for index in 0..sides {
                let next = (index + 1) % sides;
                let side = [low[index], low[next], high[next], high[index]];
                match band {
                    0 => self.face(&[side[0], side[2], side[3]], color),
                    3 => self.face(&[side[0], side[1], side[2]], color),
                    _ => self.face(&side, color),
                }
            }
        }
    }

    fn wheels(&mut self, places: &[f32], radius: f32, color: u32) {
        for x in places {
            for z in [-GAUGE / 2.0, GAUGE / 2.0] {
                let (inner, outer) = ([*x, radius, z - 0.12], [*x, radius, z + 0.12]);
                self.turned(inner, outer, [radius; 2], 10, color);
            }
        }
    }
}

/// The stand-in of every model, by the kit's name.
#[must_use]
pub fn all() -> Vec<(&'static str, MeshData)> {
    let mut all = vec![
        (kit::ENGINE, engine()),
        (kit::TENDER, tender()),
        (kit::PLATFORM, platform()),
        (kit::STATION, station()),
        (kit::CHURCH, church()),
        (kit::ARCH, arch()),
        (kit::GIRDER, girder()),
        (kit::TRUSS, truss()),
        (kit::PIER, pier()),
        (kit::ABUTMENT, abutment()),
        (kit::PUFF, puff()),
        (kit::TREES[0], tree(false)),
        (kit::TREES[1], tree(true)),
    ];
    all.extend(
        kit::HOUSES
            .iter()
            .enumerate()
            .map(|(i, name)| (*name, house(i))),
    );
    all.extend(Wagon::ALL.map(|kind| (kit::wagon(kind), wagon(kind))));
    all.extend(
        Cargo::ALL
            .into_iter()
            .filter_map(|cargo| Some((kit::load(cargo)?, load(cargo)?))),
    );
    all.extend(
        SiteKind::ALL
            .into_iter()
            .filter_map(|kind| Some((kit::site(kind)?, industry(kind)))),
    );
    all
}

/// An early engine without its tender, 13 m over its buffers. The origin is its middle.
#[must_use]
pub fn engine() -> MeshData {
    let mut m = Mold::default();
    let green = 0x2f5a3c;
    m.block([4.0, 1.75, 0.0], [13.0, 0.5, 3.6], IRON);
    m.block([10.6, 1.9, 0.0], [0.5, 0.9, 3.9], 0x9c2f25);
    m.wheels(&[8.8], 0.75, IRON);
    m.wheels(&[5.8, 2.6], 1.35, 0x9c2f25);
    m.turned([-0.6, 3.5, 0.0], [7.6, 3.5, 0.0], [1.45; 2], 14, green);
    m.turned([7.6, 3.5, 0.0], [10.0, 3.5, 0.0], [1.55; 2], 14, BLACK);
    m.turned([8.9, 4.8, 0.0], [8.9, 7.0, 0.0], [0.45, 0.6], 10, BLACK);
    m.turned([8.9, 7.0, 0.0], [8.9, 7.4, 0.0], [0.8, 0.7], 10, BLACK);
    m.ball([4.6, 4.9, 0.0], [0.8, 1.0, 0.8], 10, BRASS);
    m.turned([1.6, 4.7, 0.0], [1.6, 5.9, 0.0], [0.45, 0.35], 8, green);
    // Cab.
    m.block([-1.4, 3.0, 0.0], [2.2, 2.6, 3.8], green);
    for z in [-1.8, 1.8] {
        m.block([-0.5, 4.9, z], [0.25, 1.4, 0.2], BLACK);
        m.block([-2.4, 4.9, z], [0.25, 1.4, 0.2], BLACK);
    }
    m.block([-1.5, 5.7, 0.0], [3.0, 0.25, 4.3], BLACK);
    m.shift([-ENGINE_MIDDLE, 0.0, 0.0]);
    m.mesh()
}

/// Its tender, 9 m long.
#[must_use]
pub fn tender() -> MeshData {
    let mut m = Mold::default();
    let green = 0x2f5a3c;
    m.block([-6.9, 1.6, 0.0], [7.6, 0.4, 3.5], IRON);
    m.block([-6.9, 2.8, 0.0], [7.4, 2.0, 3.8], green);
    m.ball([-6.4, 3.8, 0.0], [2.6, 0.9, 1.5], 8, 0x17181a);
    m.wheels(&[-4.6, -6.9, -9.2], 0.8, IRON);
    m.block([-10.8, 1.9, 0.0], [0.3, 0.6, 3.6], 0x9c2f25);
    m.shift([-TENDER_MIDDLE, 0.0, 0.0]);
    m.mesh()
}

/// Where the engine's smoke leaves it.
pub const CHIMNEY: Vec3 = Vec3::new(8.9 - ENGINE_MIDDLE, 7.6, 0.0);

/// A wagon, 14 m over its buffers.
#[must_use]
pub fn wagon(kind: Wagon) -> MeshData {
    let mut m = Mold::default();
    m.block([0.0, 1.5, 0.0], [13.0, 0.4, 3.2], IRON);
    m.wheels(&[-4.2, 4.2], 0.75, IRON);
    match kind {
        Wagon::Coach => {
            let (maroon, cream) = (0x7b2b2a, 0xe4d3a8);
            m.block([0.0, 2.5, 0.0], [12.8, 1.6, 3.9], maroon);
            m.block([0.0, 3.9, 0.0], [12.8, 1.2, 3.9], cream);
            for x in [-5.0, -3.0, -1.0, 1.0, 3.0, 5.0] {
                m.block([x, 3.9, 0.0], [1.2, 0.8, 4.0], 0x2c3b44);
            }
            m.block([0.0, 4.65, 0.0], [13.2, 0.3, 4.2], 0x6b6f70);
            m.block([0.0, 4.95, 0.0], [12.8, 0.35, 2.6], 0x787c7c);
        }
        Wagon::Flat => {
            m.block([0.0, 1.85, 0.0], [12.8, 0.3, 3.7], WOOD);
            for x in [-5.8, -2.0, 2.0, 5.8] {
                for z in [-1.75, 1.75] {
                    m.block([x, 2.9, z], [0.25, 2.0, 0.25], IRON);
                }
            }
        }
        Wagon::Hopper => {
            let (x, z) = (6.3, 1.95);
            let ring = |y: f32, x: f32, z: f32| {
                [(-x, z), (x, z), (x, -z), (-x, -z)].map(|(x, z)| Vec3::new(x, y, z))
            };
            m.hull(&ring(1.6, 5.0, 1.3), &ring(3.7, x, z), 0x6d4b35);
            m.block([0.0, 3.75, 0.0], [12.0, 0.1, 3.5], 0x2a211b);
        }
        Wagon::Tub => {
            m.block([0.0, 2.7, 0.0], [12.4, 2.2, 3.8], 0x3b4247);
            for x in [-6.0, -2.0, 2.0, 6.0] {
                m.block([x, 2.7, 0.0], [0.3, 2.3, 4.0], IRON);
            }
            m.block([0.0, 3.75, 0.0], [12.0, 0.1, 3.4], 0x1b1b1c);
        }
        Wagon::Van => {
            m.block([0.0, 3.1, 0.0], [12.6, 2.9, 3.8], 0x7d6a4c);
            m.block([0.0, 3.0, 0.0], [2.6, 2.5, 4.0], 0x5d4d37);
            m.roof([0.0, 4.55, 0.0], [13.0, 4.2], 0.7, 0x565b5e);
        }
    }
    m.mesh()
}

/// What a wagon of `cargo` shows of its load; closed wagons show none.
#[must_use]
pub fn load(cargo: Cargo) -> Option<MeshData> {
    let mut m = Mold::default();
    match cargo {
        Cargo::Logs => {
            for (y, z) in [
                (2.6, -1.0),
                (2.6, 0.1),
                (2.6, 1.15),
                (3.5, -0.45),
                (3.5, 0.65),
            ] {
                m.turned([-5.9, y, z], [5.9, y, z], [0.55; 2], 7, 0x7a5533);
            }
        }
        Cargo::Ore => {
            for x in [-3.6, 0.0, 3.6] {
                m.ball([x, 3.6, 0.0], [2.6, 1.1, 1.7], 8, 0x86452c);
            }
        }
        Cargo::Coal => {
            for x in [-3.6, 0.0, 3.6] {
                m.ball([x, 3.7, 0.0], [2.6, 1.0, 1.7], 8, 0x1d1d20);
            }
        }
        Cargo::Lumber | Cargo::Iron | Cargo::Passengers => return None,
    }
    Some(m.mesh())
}

/// A house of one of three sorts, about 10 m by 8.
#[must_use]
pub fn house(sort: usize) -> MeshData {
    let mut m = Mold::default();
    let (wall, roof, length, floors) = [
        (LIME, TILE, 10.0, 1.0),
        (BRICK, SLATE, 9.0, 1.9),
        (STONE, 0x7d4a37, 12.0, 1.4),
    ][sort % 3];
    let height = 3.4 * floors + 0.6;
    m.block(
        [0.0, height / 2.0 - 1.0, 0.0],
        [length, height + 2.0, 7.6],
        wall,
    );
    m.roof([0.0, height, 0.0], [length + 1.0, 8.8], 3.4, roof);
    m.block([length * 0.3, height + 2.8, 0.0], [1.1, 2.6, 1.1], 0x7a4a3a);
    for z in [-3.85, 3.85] {
        for x in [-length * 0.3, length * 0.3] {
            m.block([x, height * 0.55, z], [1.3, 1.5, 0.1], 0x39444b);
        }
        m.block([0.0, 1.2, z], [1.4, 2.4, 0.12], 0x4b3524);
    }
    m.mesh()
}

/// A town's church.
#[must_use]
pub fn church() -> MeshData {
    let mut m = Mold::default();
    m.block([-4.0, 3.0, 0.0], [16.0, 8.0, 8.0], STONE);
    m.roof([-4.0, 7.0, 0.0], [16.6, 9.0], 5.0, SLATE);
    m.block([6.5, 7.0, 0.0], [5.4, 16.0, 5.4], STONE);
    m.turned([6.5, 15.0, 0.0], [6.5, 26.0, 0.0], [3.7, 0.0], 4, SLATE);
    m.mesh()
}

/// The buildings of an industry, inside a yard 36 m around its middle.
#[must_use]
pub fn industry(kind: SiteKind) -> MeshData {
    let mut m = Mold::default();
    let logs = |m: &mut Mold, x: f32, z: f32, length: f32| {
        for (y, aside) in [
            (0.8, -1.7),
            (0.8, 0.0),
            (0.8, 1.7),
            (2.2, -0.85),
            (2.2, 0.85),
            (3.6, 0.0),
        ] {
            let (from, to) = (
                [x - length / 2.0, y, z + aside],
                [x + length / 2.0, y, z + aside],
            );
            m.turned(from, to, [0.8; 2], 7, 0x7a5533);
        }
    };
    match kind {
        SiteKind::Forest => {
            m.block([-8.0, 1.8, -8.0], [9.0, 5.6, 7.0], WOOD);
            m.roof([-8.0, 4.6, -8.0], [10.4, 8.6], 3.0, 0x5b4a37);
            logs(&mut m, 9.0, 6.0, 14.0);
            logs(&mut m, 9.0, -9.0, 14.0);
            for (x, z) in [
                (-18.0, 12.0),
                (-10.0, 17.0),
                (-22.0, 2.0),
                (22.0, 18.0),
                (2.0, 20.0),
            ] {
                m.turned([x, -1.0, z], [x, 0.9, z], [0.8, 0.7], 7, 0x9a7a4e);
            }
        }
        SiteKind::Sawmill => {
            m.block([0.0, 2.8, -6.0], [30.0, 7.6, 13.0], WOOD);
            m.roof([0.0, 6.6, -6.0], [32.0, 15.0], 5.0, 0x6d5a45);
            m.block([-11.0, 3.0, 5.0], [7.0, 8.0, 8.0], BRICK);
            m.turned([-12.0, 6.0, 5.0], [-12.0, 21.0, 5.0], [1.6, 1.1], 10, BRICK);
            logs(&mut m, 14.0, 9.0, 15.0);
            for (x, height) in [(-1.0, 3.0), (3.4, 2.2)] {
                m.block([x, height / 2.0, 12.0], [3.4, height, 7.0], 0xd2ae6d);
            }
        }
        SiteKind::Mine => {
            // The headframe over the shaft, its wheel, the engine house and the spoil.
            for (x, z) in [(-3.5, -3.5), (3.5, -3.5), (3.5, 3.5), (-3.5, 3.5)] {
                m.turned(
                    [x, -1.0, z],
                    [x * 0.35, 17.0, z * 0.35],
                    [0.45, 0.35],
                    5,
                    0x5a4a3a,
                );
            }
            m.block([0.0, 9.0, 0.0], [5.6, 0.5, 5.6], 0x5a4a3a);
            m.turned([0.0, 17.5, -0.3], [0.0, 17.5, 0.3], [2.6; 2], 14, 0x7c2f22);
            m.block([-15.0, 3.0, -4.0], [12.0, 8.0, 10.0], BRICK);
            m.roof([-15.0, 7.0, -4.0], [13.0, 11.0], 3.6, SLATE);
            m.turned([-18.0, 7.0, 2.5], [-18.0, 19.0, 2.5], [1.4, 1.0], 10, BRICK);
            m.turned(
                [15.0, -2.0, 9.0],
                [15.0, 8.0, 9.0],
                [13.0, 1.5],
                11,
                0x6d4a37,
            );
            m.turned(
                [19.0, -2.0, -12.0],
                [19.0, 5.0, -12.0],
                [9.0, 1.2],
                9,
                0x7d5139,
            );
        }
        SiteKind::Colliery => {
            // Two headframes, the winding house between them, the screens and the black tip.
            for (at, height) in [(-10.0, 21.0), (6.0, 17.0)] {
                for z in [-3.0, 3.0] {
                    m.turned(
                        [at - 2.5, -1.0, z],
                        [at, height, z * 0.4],
                        [0.45, 0.35],
                        5,
                        IRON,
                    );
                    m.turned(
                        [at + 6.0, -1.0, z],
                        [at, height, z * 0.4],
                        [0.45, 0.35],
                        5,
                        IRON,
                    );
                }
                m.turned(
                    [at, height + 0.5, -0.3],
                    [at, height + 0.5, 0.3],
                    [2.6; 2],
                    14,
                    BLACK,
                );
            }
            m.block([-2.0, 3.0, -14.0], [22.0, 8.0, 9.0], STONE);
            m.roof([-2.0, 7.0, -14.0], [23.0, 10.0], 3.4, SLATE);
            m.turned(
                [12.0, 0.0, -14.0],
                [12.0, 23.0, -14.0],
                [1.8, 1.2],
                10,
                BRICK,
            );
            m.block([-6.0, 7.0, 14.0], [16.0, 6.0, 7.0], 0x4a4640);
            m.roof([-6.0, 10.0, 14.0], [17.0, 8.0], 2.4, BLACK);
            m.turned(
                [21.0, -2.0, 6.0],
                [21.0, 9.0, 6.0],
                [13.0, 1.5],
                11,
                0x2b2a2b,
            );
            m.turned(
                [-23.0, -2.0, 3.0],
                [-23.0, 4.0, 3.0],
                [8.0, 1.0],
                9,
                0x242325,
            );
        }
        SiteKind::Works => {
            m.block([-2.0, 4.0, -8.0], [36.0, 10.0, 14.0], BRICK);
            for x in [-13.0, -1.0, 11.0] {
                m.roof([x, 9.0, -8.0], [12.0, 15.0], 4.0, SLATE);
            }
            // The blast furnace and its stacks.
            m.turned(
                [12.0, -1.0, 10.0],
                [12.0, 14.0, 10.0],
                [5.4, 3.6],
                12,
                0x7b4636,
            );
            m.turned([12.0, 14.0, 10.0], [12.0, 16.0, 10.0], [4.0, 4.0], 12, IRON);
            for x in [-16.0, -8.0] {
                m.turned([x, 0.0, 8.0], [x, 25.0, 8.0], [1.9, 1.2], 10, BRICK);
            }
            m.block([-12.0, 2.0, 8.0], [14.0, 6.0, 7.0], BRICK);
        }
        SiteKind::Town => {}
    }
    m.mesh()
}

/// A piece of the platform to the left of its track; x runs along the track.
#[must_use]
pub fn platform() -> MeshData {
    let mut m = Mold::default();
    let length = PLATFORM_PIECE as f32;
    m.block([0.0, 0.3, 0.0], [length, 1.9, 5.4], 0xa09684);
    m.block([0.0, 1.28, 2.45], [length, 0.08, 0.5], LIME);
    m.block([0.0, 3.2, -1.6], [0.2, 4.0, 0.2], IRON);
    m.block([0.0, 5.3, -1.6], [0.6, 0.8, 0.6], 0xf2dd9a);
    m.mesh()
}

/// The station's house behind the platform's middle, and the awning over it.
#[must_use]
pub fn station() -> MeshData {
    let mut m = Mold::default();
    m.block([0.0, 2.2, -6.6], [26.0, 6.4, 7.0], BRICK);
    m.roof([0.0, 5.4, -6.6], [28.0, 8.6], 3.6, SLATE);
    m.block([-9.0, 8.2, -6.6], [1.2, 2.8, 1.2], 0x7a4a3a);
    m.block([9.0, 8.2, -6.6], [1.2, 2.8, 1.2], 0x7a4a3a);
    m.block([0.0, 4.6, -0.6], [30.0, 0.25, 5.4], 0x3f6b57);
    for x in [-13.0, -4.5, 4.5, 13.0] {
        m.block([x, 2.9, 1.6], [0.25, 3.4, 0.25], IRON);
    }
    m.mesh()
}

/// One arch of a viaduct, from the middle of a pier to the middle of the next, its origin in the
/// middle of the bed.
#[must_use]
pub fn arch() -> MeshData {
    let mut m = Mold::default();
    let (half, low) = (bridges::ARCH as f32 / 2.0, -bridges::ARCH_SEAT as f32);
    let depth = 3.7;
    let opening = half - 1.4;
    let steps = 10;
    let curve: Vec<Vec3> = (0..=steps)
        .map(|index| {
            let angle = PI * index as f32 / steps as f32;
            Vec3::new(-opening * angle.cos(), low + 6.4 * angle.sin(), 0.0)
        })
        .collect();
    let aside = Vec3::Z * depth;
    for pair in curve.windows(2) {
        let up = |at: Vec3| Vec3::new(at.x, 0.0, at.z);
        let (a, b) = (pair[0], pair[1]);
        m.face(&[a + aside, b + aside, up(b) + aside, up(a) + aside], STONE);
        m.face(&[b - aside, a - aside, up(a) - aside, up(b) - aside], STONE);
        m.face(&[a - aside, b - aside, b + aside, a + aside], 0x8f8574);
    }
    for x in [-half + 0.7, half - 0.7] {
        m.block([x, low / 2.0, 0.0], [1.4, -low, 2.0 * depth], STONE);
    }
    m.block(
        [0.0, -0.2, 0.0],
        [2.0 * half, 0.4, 2.0 * depth + 0.4],
        0xb7ac97,
    );
    for z in [-depth + 0.1, depth - 0.1] {
        m.block([0.0, 0.6, z], [2.0 * half, 1.2, 0.5], 0xb7ac97);
    }
    m.mesh()
}

/// A span of plate girders, its origin in the middle of the bed.
#[must_use]
pub fn girder() -> MeshData {
    let mut m = Mold::default();
    let length = bridges::GIRDER as f32;
    m.block([0.0, -0.3, 0.0], [length, 0.6, 7.0], WOOD);
    for z in [-3.5, 3.5] {
        m.block([0.0, -0.7, z], [length, 3.2, 0.4], 0x5d6f64);
        m.block([0.0, 0.95, z], [length, 0.2, 0.9], 0x6f8276);
    }
    m.mesh()
}

/// One bay of a truss, its origin in the middle of the bed.
#[must_use]
pub fn truss() -> MeshData {
    let mut m = Mold::default();
    let half = bridges::TRUSS_BAY as f32 / 2.0;
    let iron = 0x7a3a30;
    m.block([0.0, -0.3, 0.0], [2.0 * half, 0.6, 7.6], WOOD);
    for z in [-4.0, 4.0] {
        m.block([0.0, -0.8, z], [2.0 * half, 1.0, 0.5], iron);
        m.block([0.0, 9.2, z], [2.0 * half, 0.8, 0.6], iron);
        m.block([-half, 4.2, z], [0.5, 10.0, 0.5], iron);
        m.block([half, 4.2, z], [0.5, 10.0, 0.5], iron);
        m.turned([-half, -0.4, z], [half, 9.0, z], [0.28; 2], 4, iron);
        m.turned([half, -0.4, z], [-half, 9.0, z], [0.28; 2], 4, iron);
    }
    for x in [-half, half] {
        m.block([x, 9.3, 0.0], [0.5, 0.5, 8.0], iron);
    }
    m.mesh()
}

/// One course of a pier, its origin at the course's foot.
#[must_use]
pub fn pier() -> MeshData {
    let mut m = Mold::default();
    let height = bridges::PIER as f32;
    m.block([0.0, height / 2.0, 0.0], [2.8, height, 7.4], STONE);
    m.block([0.0, height - 0.3, 0.0], [3.0, 0.6, 7.6], 0xb7ac97);
    m.mesh()
}

/// The wall that ends a bridge, looking along x, its origin on the bed at the bridge's end.
#[must_use]
pub fn abutment() -> MeshData {
    let mut m = Mold::default();
    m.block([1.6, -5.2, 0.0], [3.2, 10.0, 8.4], STONE);
    for z in [-4.0, 4.0] {
        m.block([3.0, -3.0, z], [6.0, 8.4, 0.8], STONE);
        m.block([1.6, 1.5, z], [1.6, 0.9, 1.4], 0xb7ac97);
    }
    m.mesh()
}

/// A conifer or a leafy tree, about 14 m high.
#[must_use]
pub fn tree(leafy: bool) -> MeshData {
    let mut m = Mold::default();
    m.turned([0.0, -1.5, 0.0], [0.0, 4.5, 0.0], [0.6, 0.4], 4, 0x5b4630);
    if leafy {
        m.ball([0.0, 7.6, 0.0], [4.4, 4.8, 4.4], 6, 0x5c7a35);
    } else {
        m.turned([0.0, 2.6, 0.0], [0.0, 10.0, 0.0], [3.6, 0.9], 6, 0x34552f);
        m.turned([0.0, 7.6, 0.0], [0.0, 15.0, 0.0], [2.5, 0.0], 6, 0x3d6136);
    }
    m.mesh()
}

/// A puff of smoke, one metre in radius.
#[must_use]
pub fn puff() -> MeshData {
    let mut m = Mold::default();
    m.ball([0.0; 3], [1.0; 3], 7, 0xe8e6e0);
    m.mesh()
}

/// The track of a segment from `from` to `to` along it, relative to `origin`: ballast, sleepers
/// and rails.
#[must_use]
pub fn track(segment: &Segment, from: f64, to: f64, origin: DVec3) -> MeshData {
    let mut m = Mold::default();
    let frame = |along: f64| {
        let (at, direction) = segment.rails(along);
        let ahead = direction.as_vec3();
        (
            (at - origin).as_vec3(),
            ahead,
            ahead.cross(Vec3::Y).normalize(),
        )
    };
    let count = ((to - from) / 6.0).ceil().max(1.0) as usize;
    let place = |index: usize| from + (to - from) * index as f64 / count as f64;
    let bar = |a: (Vec3, Vec3, Vec3), aside: f32, up: f32| a.0 + a.2 * aside + Vec3::Y * up;
    for index in 0..count {
        let (a, b) = (frame(place(index)), frame(place(index + 1)));
        // Faces seen from above and the sides; `aside` grows to the right.
        let mut strip = |[left, low]: [f32; 2], [right, high]: [f32; 2], color: u32| {
            let corners = [
                bar(a, left, low),
                bar(a, right, high),
                bar(b, right, high),
                bar(b, left, low),
            ];
            m.face(&corners, color);
        };
        strip([-3.4, -0.1], [-2.5, 0.45], 0x8d877c);
        strip([-2.5, 0.45], [2.5, 0.45], 0x9b9589);
        strip([2.5, 0.45], [3.4, -0.1], 0x8d877c);
        for rail in [-GAUGE / 2.0, GAUGE / 2.0] {
            strip([rail - 0.16, 0.55], [rail - 0.12, RAIL_TOP], 0x5d5148);
            strip([rail - 0.12, RAIL_TOP], [rail + 0.12, RAIL_TOP], 0xc3c6c8);
            strip([rail + 0.12, RAIL_TOP], [rail + 0.16, 0.55], 0x5d5148);
        }
    }
    let sleepers = ((to - from) / 1.7).round().max(1.0) as usize;
    for index in 0..sleepers {
        let (at, ahead, right) = frame(from + (to - from) * (index as f64 + 0.5) / sleepers as f64);
        let corner = |along: f32, aside: f32, up: f32| {
            at + ahead * along * 0.35 + right * aside * 2.0 + Vec3::Y * up
        };
        let color = 0x5a4634;
        let (low, high) = (0.4, 0.66);
        m.face(
            &[
                corner(-1.0, -1.0, high),
                corner(-1.0, 1.0, high),
                corner(1.0, 1.0, high),
                corner(1.0, -1.0, high),
            ],
            color,
        );
        for (along, side) in [(-1.0, 1.0), (1.0, -1.0)] {
            m.face(
                &[
                    corner(along, -side, low),
                    corner(along, side, low),
                    corner(along, side, high),
                    corner(along, -side, high),
                ],
                color,
            );
        }
    }
    m.mesh()
}

/// A flat band over a line of points, for what is planned or marked.
#[must_use]
pub fn band(points: &[(DVec3, DVec2)], half: f32) -> MeshData {
    let mut m = Mold::default();
    for pair in points.windows(2) {
        let [a, b] = [pair[0], pair[1]].map(|(at, direction)| {
            let right = Vec3::new(-direction.y as f32, 0.0, direction.x as f32) * half;
            (at.as_vec3() - right, at.as_vec3() + right)
        });
        m.face(&[a.0, a.1, b.1, b.0], 0xffffff);
    }
    m.mesh()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solids_face_outwards() {
        // The signed volume of a closed mesh whose faces wind outwards is positive.
        let volume = |mesh: &MeshData| -> f32 {
            mesh.indices
                .chunks(3)
                .map(|corner| {
                    let [a, b, c] = [0, 1, 2].map(|i| mesh.positions[corner[i] as usize]);
                    a.dot(b.cross(c)) / 6.0
                })
                .sum()
        };
        let mut block = Mold::default();
        block.block([0.0; 3], [2.0, 2.0, 2.0], IRON);
        // Blocks have no underside: a bottom through the origin's plane adds the missing part.
        assert!((volume(&block.mesh()) - 8.0 * 5.0 / 6.0).abs() < 1e-3);
        let mut rod = Mold::default();
        rod.turned([1.0, 0.0, 3.0], [1.0, 2.0, 5.0], [1.0; 2], 32, IRON);
        let full = PI * 8.0f32.sqrt();
        let rod = volume(&rod.mesh());
        assert!((rod - full).abs() < 0.1, "{rod} of {full}");
        let mut ball = Mold::default();
        ball.ball([3.0, 1.0, 2.0], [1.0; 3], 24, IRON);
        assert!(volume(&ball.mesh()) > 2.5);
    }

    #[test]
    fn a_band_faces_up() {
        let points = [(DVec3::ZERO, DVec2::X), (DVec3::X * 5.0, DVec2::X)];
        let mesh = band(&points, 1.0);
        assert!(mesh.normals.iter().all(|normal| normal.y > 0.9));
    }
}
