//! Tunnels: where a surveyed track goes under the ground, what that costs, and what cannot be bored.
//!
//! A tunnel goes from portal to portal within one piece of track, as a bridge goes from bank to
//! bank, and nothing is cut on it. Where the rails lie less deep a cutting is the answer. A long
//! tunnel is dug from shafts, which stay to let the smoke out.

use crate::geometry::Path;
use crate::survey::{MAX_EARTH, Refusal};
use crate::terrain::Terrain;

/// How deep under the ground the rails lie at a portal at least: the bore, its crown and a little
/// ground over it.
pub const PORTAL: f64 = 10.0;
/// The longest and the shortest tunnel.
pub const MAX_LENGTH: f64 = 1_200.0;
pub const MIN_LENGTH: f64 = 40.0;
/// The tightest curve in one.
pub const MIN_RADIUS: f64 = 200.0;
/// The steepest ground a portal is built into, and over how many metres to each side that is
/// measured.
pub const STEEPEST: f64 = 0.6;
const FACE: f64 = 16.0;
/// How far apart in height the rails of a tunnel and those of track over or under it are.
pub const APART: f64 = 12.0;
/// How far from a shaft's middle track must stay.
pub const SHAFT_CLEAR: f64 = 9.0;
/// The furthest from one shaft, or a portal, to the next.
const REACH: f64 = 260.0;
/// Two tunnels with less open cutting between them are one, if the bore still fits there.
const BETWEEN: f64 = 40.0;
const BORE: f64 = 8.5;
/// How far over the lakes' level a portal's rails are.
const DRY: f64 = 1.0;

/// Pounds: for a metre, for a portal with its walls, and for a shaft and each metre of its depth.
const METRE: f64 = 240.0;
const PORTAL_PRICE: f64 = 4_500.0;
const SHAFT: f64 = 600.0;
const SHAFT_METRE: f64 = 60.0;
/// The share of the price of a metre and of the portals that a second bore beside the first needs:
/// the shafts are there, and the ground is known.
const SECOND_METRE: f64 = 0.85;
const SECOND_PORTAL: f64 = 0.6;

/// How a line gets past high ground.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Through {
    /// By a tunnel where the open line cannot be built, or where what the tunnel saves in earth
    /// and climbing is worth it.
    #[default]
    Auto,
    /// Under the open sky: on the surface or in a cutting.
    Open,
    /// By a tunnel.
    Tunnel,
}

/// A tunnel, in metres along the track that runs through it.
#[derive(Clone, Debug, PartialEq)]
pub struct Tunnel {
    pub from: f64,
    pub to: f64,
    /// Where its shafts are.
    pub shafts: Vec<f64>,
    /// The deepest its rails lie under the ground.
    pub depth: f64,
}

impl Tunnel {
    #[must_use]
    pub fn length(&self) -> f64 {
        self.to - self.from
    }

    /// Whether the place `along` the track lies in the tunnel, not only at a portal.
    #[must_use]
    pub fn holds(&self, along: f64) -> bool {
        along > self.from + 1e-6 && along < self.to - 1e-6
    }

    /// The same tunnel with its places along the track given by `place`, which keeps their order.
    pub(crate) fn mapped(&self, place: impl Fn(f64) -> f64) -> Self {
        Self {
            from: place(self.from),
            to: place(self.to),
            shafts: self.shafts.iter().map(|along| place(*along)).collect(),
            depth: self.depth,
        }
    }
}

/// The ground over a track at evenly spaced places, and the rails under it.
pub(crate) struct Section<'a> {
    pub land: &'a Terrain,
    pub path: &'a Path,
    /// Metres between two places.
    pub step: f64,
    pub ground: &'a [f64],
    pub rails: &'a [f64],
    pub through: Through,
}

impl Section<'_> {
    fn depth(&self, index: usize) -> f64 {
        self.ground[index] - self.rails[index]
    }

    /// The tunnels this track needs, or gets because one is asked for, and their price in pounds.
    pub fn tunnels(&self) -> Result<(Vec<Tunnel>, f64), Refusal> {
        let last = self.ground.len() - 1;
        if self.through == Through::Open {
            return Ok((Vec::new(), 0.0));
        }
        for end in [0, last] {
            if self.depth(end) > MAX_EARTH {
                return Err(Refusal::EndsInHill {
                    depth: self.depth(end),
                });
            }
        }
        // Between a portal and the end of the track there is always a little open line.
        let mut runs: Vec<(usize, usize)> = Vec::new();
        let mut index = 1;
        while index < last {
            if self.depth(index) < PORTAL {
                index += 1;
                continue;
            }
            let first = index;
            while index < last && self.depth(index) >= PORTAL {
                index += 1;
            }
            let run = (first, index - 1);
            let is_near = |before: &(usize, usize)| {
                (run.0 - before.1) as f64 * self.step < BETWEEN
                    && (before.1..run.0).all(|index| self.depth(index) >= BORE)
            };
            match runs.last_mut() {
                Some(before) if is_near(before) => before.1 = run.1,
                _ => runs.push(run),
            }
        }
        if self.through == Through::Auto {
            let is_deep = |index: usize| self.depth(index) > MAX_EARTH;
            runs.retain(|(from, to)| (*from..=*to).any(is_deep));
        } else {
            runs.retain(|(from, to)| (to - from) as f64 * self.step >= MIN_LENGTH);
            let level = self.land.water_level();
            if runs.is_empty() && self.ground.iter().any(|bed| *bed < level) {
                return Err(Refusal::UnderWater);
            }
            if runs.is_empty() {
                let depth = (0..=last).map(|index| self.depth(index));
                return Err(Refusal::TunnelTooShallow {
                    depth: depth.fold(0.0, f64::max),
                });
            }
        }
        let mut price = 0.0;
        let tunnels = runs
            .into_iter()
            .map(|run| {
                let tunnel = self.tunnel(run)?;
                let shafts = tunnel.shafts.iter().map(|along| {
                    let index = ((along / self.step).round() as usize).min(last);
                    SHAFT + SHAFT_METRE * self.depth(index)
                });
                price += shafts.sum::<f64>() + METRE * tunnel.length() + 2.0 * PORTAL_PRICE;
                Ok(tunnel)
            })
            .collect::<Result<Vec<_>, Refusal>>()?;
        Ok((tunnels, price))
    }

    fn tunnel(&self, (first, last): (usize, usize)) -> Result<Tunnel, Refusal> {
        let (from, to) = (first as f64 * self.step, last as f64 * self.step);
        let length = to - from;
        let depth = (first..=last)
            .map(|index| self.depth(index))
            .fold(0.0, f64::max);
        if length < MIN_LENGTH {
            return Err(Refusal::TunnelTooShallow { depth });
        }
        if length > MAX_LENGTH {
            return Err(Refusal::TunnelTooLong { length });
        }
        let level = self.land.water_level();
        let is_flooded = self.rails[first].min(self.rails[last]) < level + DRY;
        if is_flooded || self.ground[first..=last].iter().any(|bed| *bed < level) {
            return Err(Refusal::UnderWater);
        }
        let radius = self.path.tightest_between(from, to);
        if radius < MIN_RADIUS {
            return Err(Refusal::TunnelTooTight { radius });
        }
        for portal in [from, to] {
            let slope = self.land.slope(self.path.at(portal).0, FACE);
            if slope > STEEPEST {
                return Err(Refusal::PortalTooSteep { slope });
            }
        }
        let parts = (length / REACH).ceil();
        let shafts = (1..parts as usize).map(|index| from + length * index as f64 / parts);
        Ok(Tunnel {
            from,
            to,
            shafts: shafts.collect(),
            depth,
        })
    }
}

/// What a second bore beside `tunnel` costs in pounds.
pub(crate) fn second_price(tunnel: &Tunnel) -> f64 {
    SECOND_METRE * METRE * tunnel.length() + SECOND_PORTAL * 2.0 * PORTAL_PRICE
}
