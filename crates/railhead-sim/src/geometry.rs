//! The plan of a track: straights and circular arcs joined without a kink.
//!
//! Positions are metres on the map (x east, y south). A direction is a unit vector. Curvature is
//! one over the radius, positive where the track bends from x towards y.

use glam::DVec2;

/// Curvature below which a piece counts as straight.
const STRAIGHT: f64 = 1e-7;

/// `v` turned a quarter from x towards y.
#[must_use]
pub fn perp(v: DVec2) -> DVec2 {
    DVec2::new(-v.y, v.x)
}

/// `v` turned by `angle` radians from x towards y.
#[must_use]
pub fn turned(v: DVec2, angle: f64) -> DVec2 {
    let (sin, cos) = libm::sincos(angle);
    v * cos + perp(v) * sin
}

/// A straight or a circular arc.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub start: DVec2,
    pub direction: DVec2,
    pub curvature: f64,
    pub length: f64,
}

impl Piece {
    /// The place and direction `along` metres into the piece.
    #[must_use]
    pub fn at(&self, along: f64) -> (DVec2, DVec2) {
        if self.curvature.abs() < STRAIGHT {
            return (self.start + self.direction * along, self.direction);
        }
        let (sin, cos) = libm::sincos(self.curvature * along);
        let side = perp(self.direction);
        (
            self.start + (self.direction * sin + side * (1.0 - cos)) / self.curvature,
            self.direction * cos + side * sin,
        )
    }

    /// The arc that leaves `start` along `direction` and ends at `end`, or `None` where the two
    /// places coincide or `end` lies behind.
    #[must_use]
    pub fn arc(start: DVec2, direction: DVec2, end: DVec2) -> Option<Self> {
        let chord = end - start;
        let (ahead, aside) = (chord.dot(direction), chord.dot(perp(direction)));
        let square = chord.length_squared();
        if square < 1e-6 || ahead <= 0.0 {
            return None;
        }
        let curvature = 2.0 * aside / square;
        let length = if curvature.abs() < STRAIGHT {
            square.sqrt()
        } else {
            2.0 * libm::atan2(aside, ahead) / curvature
        };
        Some(Self {
            start,
            direction,
            curvature,
            length,
        })
    }

    fn reversed(&self) -> Self {
        let (end, direction) = self.at(self.length);
        Self {
            start: end,
            direction: -direction,
            curvature: -self.curvature,
            length: self.length,
        }
    }
}

/// Where two paths cross.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meeting {
    pub at: DVec2,
    /// How far along the one path and the other.
    pub along: [f64; 2],
    /// The sharper angle between them, in radians.
    pub angle: f64,
}

/// Pieces laid end to end, each leaving in the direction the one before arrived in.
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    pieces: Vec<Piece>,
    length: f64,
}

impl Path {
    fn new(pieces: Vec<Piece>) -> Self {
        let length = pieces.iter().map(|piece| piece.length).sum();
        Self { pieces, length }
    }

    /// The straight from `start` to `end`.
    #[must_use]
    pub fn straight(start: DVec2, end: DVec2) -> Option<Self> {
        let direction = (end - start).try_normalize()?;
        Piece::arc(start, direction, end).map(|piece| Self::new(vec![piece]))
    }

    /// The path from `start` to `end` that leaves along `leave` and arrives along `arrive`,
    /// where they are given: a straight, an arc, or two arcs that meet without a kink.
    #[must_use]
    pub fn between(
        start: DVec2,
        leave: Option<DVec2>,
        end: DVec2,
        arrive: Option<DVec2>,
    ) -> Option<Self> {
        match (leave, arrive) {
            (None, None) => Self::straight(start, end),
            (Some(leave), None) => Piece::arc(start, leave, end).map(|arc| Self::new(vec![arc])),
            (None, Some(arrive)) => {
                Piece::arc(end, -arrive, start).map(|arc| Self::new(vec![arc.reversed()]))
            }
            (Some(leave), Some(arrive)) => Self::biarc(start, leave, end, arrive),
        }
    }

    /// Two arcs with tangents of equal length at both ends.
    fn biarc(start: DVec2, leave: DVec2, end: DVec2, arrive: DVec2) -> Option<Self> {
        let chord = end - start;
        let both = leave + arrive;
        let spread = 2.0 * (1.0 - leave.dot(arrive));
        let across = chord.dot(both);
        let reach = if spread < 1e-9 {
            let ahead = 4.0 * chord.dot(arrive);
            if ahead <= 1e-9 {
                return None;
            }
            chord.length_squared() / ahead
        } else {
            let root = (across * across + spread * chord.length_squared()).sqrt();
            (root - across) / spread
        };
        let joint = (start + end + (leave - arrive) * reach) * 0.5;
        let first = Piece::arc(start, leave, joint)?;
        let second = Piece::arc(end, -arrive, joint)?.reversed();
        Some(Self::new(vec![first, second]))
    }

    /// The paths of `parts` as one; each begins where the one before ends.
    #[must_use]
    pub fn joined(parts: impl IntoIterator<Item = Self>) -> Self {
        Self::new(parts.into_iter().flat_map(|part| part.pieces).collect())
    }

    /// The same way travelled from its end.
    #[must_use]
    pub fn reversed(&self) -> Self {
        Self::new(self.pieces.iter().rev().map(Piece::reversed).collect())
    }

    #[must_use]
    pub fn length(&self) -> f64 {
        self.length
    }

    #[must_use]
    pub fn pieces(&self) -> &[Piece] {
        &self.pieces
    }

    /// The piece holding the place `along` metres in, and how far into the piece that is.
    fn piece_at(&self, along: f64) -> (&Piece, f64) {
        let mut rest = along.clamp(0.0, self.length);
        for piece in &self.pieces {
            if rest <= piece.length {
                return (piece, rest);
            }
            rest -= piece.length;
        }
        let last = self.pieces.last().expect("a path has a piece");
        (last, last.length)
    }

    /// The place and direction `along` metres in.
    #[must_use]
    pub fn at(&self, along: f64) -> (DVec2, DVec2) {
        let (piece, rest) = self.piece_at(along);
        piece.at(rest)
    }

    #[must_use]
    pub fn curvature(&self, along: f64) -> f64 {
        self.piece_at(along).0.curvature
    }

    /// The tightest radius along the way; infinite for a straight.
    #[must_use]
    pub fn tightest_radius(&self) -> f64 {
        let sharpest = self
            .pieces
            .iter()
            .map(|piece| piece.curvature.abs())
            .fold(0.0, f64::max);
        if sharpest < STRAIGHT {
            f64::INFINITY
        } else {
            1.0 / sharpest
        }
    }

    /// The tightest radius from `from` to `to` along the way; infinite for a straight.
    #[must_use]
    pub fn tightest_between(&self, from: f64, to: f64) -> f64 {
        self.split(to).0.split(from).1.tightest_radius()
    }

    /// How far the path turns in all, in radians.
    #[must_use]
    pub fn turn(&self) -> f64 {
        self.pieces
            .iter()
            .map(|piece| (piece.curvature * piece.length).abs())
            .sum()
    }

    /// Up to `along`, and from there on.
    #[must_use]
    pub fn split(&self, along: f64) -> (Self, Self) {
        let (mut before, mut after) = (Vec::new(), Vec::new());
        let mut rest = along;
        for piece in &self.pieces {
            if rest >= piece.length {
                before.push(*piece);
            } else if rest <= 0.0 {
                after.push(*piece);
            } else {
                let (start, direction) = piece.at(rest);
                before.push(Piece {
                    length: rest,
                    ..*piece
                });
                after.push(Piece {
                    start,
                    direction,
                    length: piece.length - rest,
                    ..*piece
                });
            }
            rest -= piece.length;
        }
        (Self::new(before), Self::new(after))
    }

    /// A track beside this one between `from` and `to`, `aside` metres towards [`perp`]: it
    /// swings out over `throw` metres, runs parallel and swings back.
    #[must_use]
    pub fn beside(&self, from: f64, to: f64, aside: f64, throw: f64) -> Option<Self> {
        let stretch = self.split(to).0.split(from).1;
        let (start, leave) = stretch.at(0.0);
        let (end, arrive) = stretch.at(stretch.length);
        let shifted = |along: f64| {
            let (at, direction) = stretch.at(along);
            (at + perp(direction) * aside, direction)
        };
        let (out, out_direction) = shifted(throw);
        let (back, back_direction) = shifted(stretch.length - throw);
        let mut pieces = Self::biarc(start, leave, out, out_direction)?.pieces;
        let middle = stretch.split(stretch.length - throw).0.split(throw).1;
        pieces.extend(middle.offset(aside)?.pieces);
        pieces.extend(Self::biarc(back, back_direction, end, arrive)?.pieces);
        Some(Self::new(pieces))
    }

    /// The path that runs `aside` metres towards [`perp`] of this one all the way, piece by piece.
    #[must_use]
    pub fn offset(&self, aside: f64) -> Option<Self> {
        let pieces = self.pieces.iter().map(|piece| {
            let scale = 1.0 - piece.curvature * aside;
            (scale > 0.1).then(|| Piece {
                start: piece.start + perp(piece.direction) * aside,
                direction: piece.direction,
                curvature: piece.curvature / scale,
                length: piece.length * scale,
            })
        });
        Some(Self::new(pieces.collect::<Option<Vec<_>>>()?))
    }

    /// The corners of a box that holds the path.
    #[must_use]
    pub fn bounds(&self) -> (DVec2, DVec2) {
        let mut low = DVec2::INFINITY;
        let mut high = DVec2::NEG_INFINITY;
        for piece in &self.pieces {
            // An arc bows out of its chord by less than half its length.
            let ends = [piece.start, piece.at(piece.length).0];
            let bow = if piece.curvature.abs() < STRAIGHT {
                0.0
            } else {
                piece.length * piece.length * piece.curvature.abs() / 8.0
            };
            for end in ends {
                low = low.min(end - bow);
                high = high.max(end + bow);
            }
        }
        (low, high)
    }

    /// Places every `spacing` metres or closer, both ends included, and how far along each is.
    fn sampled(&self, spacing: f64) -> Vec<(f64, DVec2)> {
        let count = (self.length / spacing).ceil().max(1.0) as usize;
        (0..=count)
            .map(|index| {
                let along = self.length * index as f64 / count as f64;
                (along, self.at(along).0)
            })
            .collect()
    }

    /// Where this path and `other` cross, in the order they come along this one.
    #[must_use]
    pub fn meets(&self, other: &Self) -> Vec<Meeting> {
        const STEP: f64 = 8.0;
        let (mine, theirs) = (self.sampled(STEP), other.sampled(STEP));
        let mut meetings: Vec<Meeting> = Vec::new();
        for a in mine.windows(2) {
            let way = a[1].1 - a[0].1;
            for b in theirs.windows(2) {
                // An arc bows out of its chord by less than a metre.
                if a[0].1.distance_squared(b[0].1) > 9.0 * STEP * STEP {
                    continue;
                }
                let across = b[1].1 - b[0].1;
                let turn = way.perp_dot(across);
                if turn.abs() < 1e-9 {
                    continue;
                }
                let gap = b[0].1 - a[0].1;
                let shares = [gap.perp_dot(across) / turn, gap.perp_dot(way) / turn];
                if shares.iter().any(|share| !(-0.2..=1.2).contains(share)) {
                    continue;
                }
                let near =
                    |pair: &[(f64, DVec2)], share: f64| pair[0].0 + (pair[1].0 - pair[0].0) * share;
                let first = [near(a, shares[0]), near(b, shares[1])];
                if let Some(meeting) = self.refine(other, first)
                    && meetings
                        .iter()
                        .all(|known| (known.along[0] - meeting.along[0]).abs() > 1.0)
                {
                    meetings.push(meeting);
                }
            }
        }
        meetings.sort_by(|a, b| a.along[0].total_cmp(&b.along[0]));
        meetings
    }

    /// The crossing near `along` this path and `other`, found by following their tangents.
    fn refine(&self, other: &Self, mut along: [f64; 2]) -> Option<Meeting> {
        for _ in 0..12 {
            let ((a, way), (b, across)) = (self.at(along[0]), other.at(along[1]));
            let turn = way.perp_dot(across);
            if turn.abs() < 1e-3 {
                return None;
            }
            let gap = b - a;
            along[0] += gap.perp_dot(across) / turn;
            along[1] += gap.perp_dot(way) / turn;
        }
        let inside = |along: f64, path: &Self| (-1e-6..=path.length + 1e-6).contains(&along);
        if !inside(along[0], self) || !inside(along[1], other) {
            return None;
        }
        let ((at, way), (there, across)) = (self.at(along[0]), other.at(along[1]));
        let turn = way.perp_dot(across).abs();
        (at.distance(there) < 1e-3).then(|| Meeting {
            at,
            along,
            angle: libm::atan2(turn, way.dot(across).abs()),
        })
    }

    /// The place on the path nearest to `point`: how far along, and how far off.
    #[must_use]
    pub fn nearest(&self, point: DVec2) -> (f64, f64) {
        let steps = (self.length / 10.0).ceil().max(1.0) as usize;
        let step = self.length / steps as f64;
        let off = |along: f64| self.at(along).0.distance(point);
        let best = (0..=steps)
            .map(|i| i as f64 * step)
            .min_by(|a, b| off(*a).total_cmp(&off(*b)))
            .unwrap_or(0.0);
        let (mut low, mut high) = ((best - step).max(0.0), (best + step).min(self.length));
        for _ in 0..56 {
            let third = (high - low) / 3.0;
            if off(low + third) < off(high - third) {
                high -= third
            } else {
                low += third
            }
        }
        let along = 0.5 * (low + high);
        (along, off(along))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn joined(path: &Path) {
        for pair in path.pieces().windows(2) {
            let (end, direction) = pair[0].at(pair[0].length);
            assert!(end.distance(pair[1].start) < 1e-6, "{path:?}");
            assert!(direction.distance(pair[1].direction) < 1e-6, "{path:?}");
        }
    }

    #[test]
    fn an_arc_reaches_its_end_from_its_tangent() {
        for end in [
            DVec2::new(100.0, 40.0),
            DVec2::new(300.0, -200.0),
            DVec2::new(50.0, 0.0),
        ] {
            let path = Path::between(DVec2::ZERO, Some(DVec2::X), end, None).unwrap();
            assert!(path.at(path.length()).0.distance(end) < 1e-6);
            assert_eq!(path.at(0.0).1, DVec2::X);
        }
        assert!(Path::between(DVec2::ZERO, Some(DVec2::X), -DVec2::X, None).is_none());
    }

    #[test]
    fn two_directions_are_joined_without_a_kink() {
        let arrive = DVec2::new(0.6, 0.8);
        for (end, arrive) in [
            (DVec2::new(400.0, 90.0), DVec2::X),
            (DVec2::new(400.0, 300.0), arrive),
        ] {
            let path = Path::between(DVec2::ZERO, Some(DVec2::X), end, Some(arrive)).unwrap();
            joined(&path);
            let (at, direction) = path.at(path.length());
            assert!(at.distance(end) < 1e-6 && direction.distance(arrive) < 1e-6);
        }
    }

    #[test]
    fn splitting_keeps_the_way() {
        let path = Path::between(
            DVec2::ZERO,
            Some(DVec2::X),
            DVec2::new(400.0, 90.0),
            Some(DVec2::X),
        )
        .unwrap();
        let (before, after) = path.split(150.0);
        assert!((before.length() - 150.0).abs() < 1e-9);
        assert!((before.length() + after.length() - path.length()).abs() < 1e-9);
        assert!(after.at(60.0).0.distance(path.at(210.0).0) < 1e-6);
        let (along, off) = path.nearest(path.at(210.0).0 + perp(path.at(210.0).1) * 5.0);
        assert!((along - 210.0).abs() < 0.01 && (off - 5.0).abs() < 0.01);
    }

    #[test]
    fn a_track_beside_starts_and_ends_on_the_main_one() {
        let main =
            Path::between(DVec2::ZERO, Some(DVec2::X), DVec2::new(600.0, 150.0), None).unwrap();
        for aside in [14.0, -14.0] {
            let loop_ = main.beside(50.0, 450.0, aside, 90.0).unwrap();
            joined(&loop_);
            assert!(loop_.at(0.0).0.distance(main.at(50.0).0) < 1e-6);
            assert!(loop_.at(loop_.length()).0.distance(main.at(450.0).0) < 1e-6);
            assert!((main.nearest(loop_.at(200.0).0).1 - 14.0).abs() < 1e-3);
            assert!(
                loop_.tightest_radius() > 100.0,
                "{}",
                loop_.tightest_radius()
            );
        }
    }

    #[test]
    fn crossings_are_found_where_the_lines_meet() {
        let line = Path::straight(DVec2::new(-200.0, 3.0), DVec2::new(200.0, 3.0)).unwrap();
        let bow = Path::between(
            DVec2::new(-120.0, -60.0),
            Some(DVec2::new(0.6, 0.8)),
            DVec2::new(150.0, -40.0),
            None,
        )
        .unwrap();
        let meetings = line.meets(&bow);
        assert_eq!(meetings.len(), 2, "{meetings:?}");
        for meeting in &meetings {
            assert!(line.at(meeting.along[0]).0.distance(meeting.at) < 1e-6);
            assert!(bow.at(meeting.along[1]).0.distance(meeting.at) < 1e-3);
            assert!((0.1..1.6).contains(&meeting.angle));
        }
        assert_eq!(bow.meets(&line).len(), 2);
        assert!(line.meets(&line.offset(10.0).unwrap()).is_empty());
    }
}
