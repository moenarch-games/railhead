//! Where the parts of a tunnel go: portals in the hillside, the walls of the cutting before them,
//! the shafts' towers, and the marks that show its course on the land above.
use glam::{DVec2, DVec3, Mat3, Mat4, Vec3};
use railhead_sim::double::SPACING;
use railhead_sim::geometry::{Path, perp};
use railhead_sim::survey::{Profile, Survey, rails};
use railhead_sim::terrain::Terrain;
use railhead_sim::track::{Network, Segment, SegmentId};
use railhead_sim::tunnel::Tunnel;

use crate::kit;
use crate::view::Mark;

/// The height of a portal's wall over the bed, without the parapet, and how deep it is.
pub const TOP: f64 = 10.0;
pub const DEPTH: f64 = 3.0;
/// Half the width of a portal for one bore. One for two is wider by the tracks' spacing.
pub const HALF: f64 = 7.0;
/// Half the width of the bore of one track, as far as the ground must leave it free.
pub const CLEAR: f64 = 3.4;
/// The length of a unit of retaining wall, and how far its face stands from the middle of the
/// track.
pub const WALL: f64 = 5.0;
pub const WALL_ASIDE: f64 = 4.7;
/// Where the ground begins behind the wall.
pub const BEHIND: f64 = 5.6;
/// How far from a portal the walls reach at most.
pub const WALLED: f64 = 30.0;
/// How far behind the portal's face the ground goes up.
pub const RISE: f64 = 1.5;
/// Ground so steep at a portal is rock and gets a stone one; elsewhere they are of brick.
const ROCK: f64 = 0.24;
/// The course's height over the land, and the length of its dashes.
const OVER: f64 = 1.8;
const DASH: f64 = 7.0;

/// One end of a tunnel.
#[derive(Clone, Copy, Debug)]
pub struct Mouth {
    /// The bed of the track at the face.
    pub at: DVec3,
    /// The level way out of the hill.
    pub out: DVec2,
    /// Metres of open track before it that have walls.
    pub walled: f64,
    /// Where along the track it is, and whether the open track lies towards the track's begin.
    pub along: f64,
    pub is_first: bool,
}

impl Mouth {
    /// How high the walls are `before` metres before the face, over the bed.
    #[must_use]
    pub fn wall(&self, before: f64) -> f64 {
        if before < -RISE || self.walled <= 0.0 {
            return 0.0;
        }
        (TOP - 0.3) * (1.0 - before.max(0.0) / self.walled).max(0.0)
    }

    /// How far `at` lies before the face, below zero behind it, and beside the track.
    #[must_use]
    pub fn local(&self, at: DVec2) -> (f64, f64) {
        let from = at - DVec2::new(self.at.x, self.at.z);
        (from.dot(self.out), from.dot(perp(self.out)))
    }
}

/// Both mouths of every tunnel on a track.
#[must_use]
pub fn mouths(path: &Path, profile: &Profile, tunnels: &[Tunnel]) -> Vec<Mouth> {
    let length = path.length();
    let mut mouths = Vec::new();
    for (index, tunnel) in tunnels.iter().enumerate() {
        let before = index.checked_sub(1).map(|index| tunnels[index].to);
        let after = tunnels.get(index + 1).map(|next| next.from);
        let half = |next: Option<f64>, end: f64, at: f64| match next {
            Some(next) => (next - at).abs() / 2.0,
            None => (end - at).abs(),
        };
        for (along, open, sign) in [
            (tunnel.from, half(before, 0.0, tunnel.from), -1.0),
            (tunnel.to, half(after, length, tunnel.to), 1.0),
        ] {
            mouths.push(Mouth {
                at: rails(path, profile, along).0,
                out: path.at(along).1 * sign,
                walled: open.min(WALLED),
                along,
                is_first: sign < 0.0,
            });
        }
    }
    mouths
}

#[must_use]
pub fn mouths_of(segment: &Segment) -> Vec<Mouth> {
    if segment.tunnels.is_empty() {
        return Vec::new();
    }
    mouths(&segment.path, &segment.profile, &segment.tunnels)
}

/// For each mouth of the segment `id` the other track's mouth beside it, if a second bore runs
/// there: its segment and where it is.
#[must_use]
pub fn twins(network: &Network, id: SegmentId) -> Vec<Option<(SegmentId, DVec3)>> {
    let own = mouths_of(&network.segments[&id]);
    if own.is_empty() {
        return Vec::new();
    }
    let others = network.segments.iter().filter(|(other, _)| **other != id);
    let others: Vec<(SegmentId, Mouth)> = others
        .flat_map(|(id, segment)| mouths_of(segment).into_iter().map(|mouth| (*id, mouth)))
        .collect();
    let beside = |mouth: &Mouth| {
        let twin = others.iter().find(|(_, other)| {
            let (before, aside) = mouth.local(DVec2::new(other.at.x, other.at.z));
            before.abs() < 1.5
                && (aside.abs() - SPACING).abs() < 0.25 * SPACING
                && other.out.dot(mouth.out) > 0.9
        });
        twin.map(|(id, other)| (*id, other.at))
    };
    own.iter().map(beside).collect()
}

/// `x` along `out` on the level, `y` up.
fn placed(at: DVec3, out: DVec2) -> Mat4 {
    let x = Vec3::new(out.x as f32, 0.0, out.y as f32).normalize_or(Vec3::X);
    let z = x.cross(Vec3::Y);
    Mat4::from_translation(at.as_vec3()) * Mat4::from_mat3(Mat3::from_cols(x, Vec3::Y, z))
}

/// The parts of the tunnels on a track: a model's name and its place. `twins` are the mouths
/// beside its own as [`twins`] gives them; the track `id` has the wide portal of both if it is the
/// older.
#[must_use]
pub fn parts(
    path: &Path,
    profile: &Profile,
    tunnels: &[Tunnel],
    land: &Terrain,
    id: SegmentId,
    twins: &[Option<(SegmentId, DVec3)>],
) -> Vec<(&'static str, Mat4)> {
    let mut parts = Vec::new();
    let mouths = mouths(path, profile, tunnels);
    for (index, mouth) in mouths.iter().enumerate() {
        let twin = twins.get(index).copied().flatten();
        let middle = twin.map_or(mouth.at, |(_, other)| (mouth.at + other) / 2.0);
        // Both tracks of a pair must come to the same answer.
        let is_rock = land.slope(DVec2::new(middle.x, middle.z), 16.0) > ROCK;
        if twin.is_none_or(|(other, _)| id < other) {
            let portal = match (twin.is_some(), is_rock) {
                (false, true) => kit::PORTAL_STONE,
                (false, false) => kit::PORTAL_BRICK,
                (true, true) => kit::PORTAL_WIDE_STONE,
                (true, false) => kit::PORTAL_WIDE_BRICK,
            };
            parts.push((portal, placed(middle, mouth.out)));
        }
        parts.push((kit::LINING, placed(mouth.at, mouth.out)));
        let wall = if is_rock {
            kit::WALL_STONE
        } else {
            kit::WALL_BRICK
        };
        let count = (mouth.walled / WALL).floor() as usize;
        for side in [-1.0, 1.0] {
            if twin
                .is_some_and(|(_, other)| mouth.local(DVec2::new(other.x, other.z)).1 * side > 0.0)
            {
                continue;
            }
            for unit in 0..count {
                let before = WALL * (unit as f64 + 0.5);
                let along = if mouth.is_first {
                    mouth.along - before
                } else {
                    mouth.along + before
                };
                let (bed, _) = rails(path, profile, along);
                let way = path.at(along).1;
                let out = if way.dot(mouth.out) > 0.0 { way } else { -way };
                let aside = perp(out) * side;
                let face = DVec2::new(bed.x, bed.z) + aside * WALL_ASIDE;
                // Its top falls with the ground behind it, from the end towards the mouth to the other.
                let [near, far] = [-WALL / 2.0, WALL / 2.0].map(|end| {
                    let at = face + aside * 1.6 + out * end;
                    let natural = land.height(at) - bed.y;
                    (mouth.wall(before + end) + 0.3).min(natural + 0.5)
                });
                if near < 0.8 {
                    continue;
                }
                let place = DVec3::new(face.x, bed.y + (near + far) / 2.0, face.y);
                // Its z looks into the ground.
                let along = -perp(aside);
                let falls = ((far - near) / WALL * along.dot(out).signum()) as f32;
                let mut slant = Mat4::IDENTITY;
                slant.x_axis.y = falls;
                parts.push((wall, placed(place, along) * slant));
            }
        }
    }
    for (index, tunnel) in tunnels.iter().enumerate() {
        // The second bore is dug from the first one's shafts.
        let has_older = |end: usize| {
            let twin = twins.get(2 * index + end).copied().flatten();
            twin.is_some_and(|(other, _)| other < id)
        };
        if has_older(0) || has_older(1) {
            continue;
        }
        for along in &tunnel.shafts {
            let (at, way) = path.at(*along);
            let ground = DVec3::new(at.x, land.height(at), at.y);
            parts.push((kit::SHAFT, placed(ground, way)));
        }
    }
    parts
}

/// The places smoke comes out of a tunnel, over the ground: its mouths, then its shafts.
#[must_use]
pub fn outlets(segment: &Segment, tunnel: &Tunnel, land: &Terrain) -> Vec<(f64, DVec3)> {
    let mouths = [tunnel.from, tunnel.to].map(|along| {
        let (at, _) = segment.rails(along);
        (along, at + DVec3::Y * 6.0)
    });
    let shafts = tunnel.shafts.iter().map(|along| {
        let at = segment.path.at(*along).0;
        (*along, DVec3::new(at.x, land.height(at) + SHAFT_HIGH, at.y))
    });
    mouths.into_iter().chain(shafts).collect()
}

/// The height of a shaft's tower.
pub const SHAFT_HIGH: f64 = 5.0;

/// A track as bands over it: whole where it lies open, and dashed on the land above where it runs
/// in a tunnel.
#[must_use]
pub fn course(
    land: &Terrain,
    path: &Path,
    profile: &Profile,
    tunnels: &[Tunnel],
    half: f32,
    color: u32,
) -> Vec<Mark> {
    let length = path.length();
    let mut runs = Vec::new();
    let mut from = 0.0;
    for tunnel in tunnels {
        runs.push((from, tunnel.from, false));
        runs.push((tunnel.from, tunnel.to, true));
        from = tunnel.to;
    }
    runs.push((from, length, false));
    let runs = runs.into_iter().filter(|(from, to, _)| to - from > 0.5);
    runs.map(|(from, to, dashed)| {
        let step = if dashed { DASH } else { 8.0 };
        let mut count = ((to - from) / step).ceil().max(1.0) as usize;
        if dashed {
            // Begins and ends with a dash.
            count |= 1;
        }
        let points = (0..=count).map(|index| {
            let along = from + (to - from) * index as f64 / count as f64;
            let (at, way) = path.at(along);
            let bed = profile.height(along);
            let height = if dashed { land.surface(at) } else { bed };
            (DVec3::new(at.x, height + OVER, at.y), way)
        });
        Mark {
            points: points.collect(),
            half,
            color,
            dashed,
        }
    })
    .collect()
}

#[must_use]
pub fn course_of(land: &Terrain, segment: &Segment, half: f32, color: u32) -> Vec<Mark> {
    let Segment {
        path,
        profile,
        tunnels,
        ..
    } = segment;
    course(land, path, profile, tunnels, half, color)
}

/// The course of what is surveyed; where it is cut into a hill the band lies on the land, for else
/// one would not see it.
#[must_use]
pub fn course_planned(land: &Terrain, survey: &Survey, half: f32, color: u32) -> Vec<Mark> {
    let Survey {
        path,
        profile,
        tunnels,
        ..
    } = survey;
    on_the_land(land, course(land, path, profile, tunnels, half, color))
}

/// The bands of a line nobody has dug yet: nowhere under the land as it lies.
#[must_use]
pub fn on_the_land(land: &Terrain, mut marks: Vec<Mark>) -> Vec<Mark> {
    for (at, _) in marks.iter_mut().flat_map(|mark| &mut mark.points) {
        at.y = at.y.max(land.height(DVec2::new(at.x, at.z)) + OVER);
    }
    marks
}
