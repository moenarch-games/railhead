//! Bridges: which parts of a surveyed track need one, how it is carried, what it costs, and what
//! cannot be bridged.
//!
//! A bridge goes from bank to bank within one piece of track. Its supports stand on the ground or
//! in shallow water; where the water is deep one long span has to reach over it.

use serde::{Deserialize, Serialize};

use crate::geometry::Path;
use crate::survey::{MAX_EARTH, Refusal};

/// How far over the water the rails must be.
pub const CLEARANCE: f64 = 5.0;
/// The highest the rails may be over the ground or the water.
pub const MAX_HEIGHT: f64 = 45.0;
/// The longest span between two supports.
pub const MAX_SPAN: f64 = 90.0;
/// Water deeper than this takes no pier.
pub const DEEP: f64 = 9.0;
/// The tightest curve on any bridge.
pub const MIN_RADIUS: f64 = 200.0;
/// How far a curve may leave the straight a span is built along.
const BOW: f64 = 1.2;
/// Where the rails are less high than this over the ground, an embankment takes over.
const ABUTMENT: f64 = 4.0;
/// What a span of either kind measures at most.
const ARCH: f64 = 16.0;
const GIRDER: f64 = 30.0;
/// Two bridges with less ground between them are one.
const APART: f64 = 30.0;
/// How far a bridge over other track goes on beyond the opening, so that the bank's foot keeps off.
const APPROACH: f64 = 14.0;
/// Between two openings there is a support only where this much is left for it.
const SLIVER: f64 = 5.0;

/// What carries the track from one support to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SpanKind {
    /// A stone arch of a viaduct over dry ground.
    Arch,
    /// Iron girders from pier to pier through shallow water.
    Girder,
    /// An iron truss over water too deep for a pier.
    Truss,
}

impl SpanKind {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Arch => "stone arches",
            Self::Girder => "iron girders",
            Self::Truss => "iron truss",
        }
    }

    /// Pounds for a metre of a span `length` metres long.
    fn rate(self, length: f64) -> f64 {
        match self {
            Self::Arch => 120.0,
            Self::Girder => 150.0,
            Self::Truss => 170.0 + 2.2 * length,
        }
    }
}

/// The part of a bridge between two supports, in metres along the track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub from: f64,
    pub to: f64,
    pub kind: SpanKind,
}

/// A bridge, in metres along the track that crosses it.
#[derive(Clone, Debug, PartialEq)]
pub struct Bridge {
    pub from: f64,
    pub to: f64,
    /// From bank to bank, each beginning where the one before ends.
    pub spans: Vec<Span>,
    /// The highest the rails are over the ground or the water.
    pub height: f64,
}

impl Bridge {
    #[must_use]
    pub fn length(&self) -> f64 {
        self.to - self.from
    }

    #[must_use]
    pub fn longest_span(&self) -> f64 {
        self.spans
            .iter()
            .map(|span| span.to - span.from)
            .fold(0.0, f64::max)
    }

    /// Whether the place `along` the track lies on the bridge, not only at its end.
    #[must_use]
    pub fn holds(&self, along: f64) -> bool {
        along > self.from + 1e-6 && along < self.to - 1e-6
    }

    /// The same bridge on a track of which `along` metres of this one's make the start.
    pub(crate) fn shifted(&self, along: f64) -> Self {
        self.mapped(|at| at + along)
    }

    /// The same bridge on the track of `length` travelled from its end.
    pub(crate) fn reversed(&self, length: f64) -> Self {
        let mut turned = self.mapped(|at| length - at);
        std::mem::swap(&mut turned.from, &mut turned.to);
        turned.spans.reverse();
        for span in &mut turned.spans {
            std::mem::swap(&mut span.from, &mut span.to);
        }
        turned
    }

    fn mapped(&self, place: impl Fn(f64) -> f64) -> Self {
        Self {
            from: place(self.from),
            to: place(self.to),
            spans: self
                .spans
                .iter()
                .map(|span| Span {
                    from: place(span.from),
                    to: place(span.to),
                    ..*span
                })
                .collect(),
            height: self.height,
        }
    }
}

/// A part of a track, in metres along it, where nothing may stand under the rails: other track
/// passes there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opening {
    pub from: f64,
    pub to: f64,
}

/// What the parts of a bridge cost in pounds: its decks, and its supports, whose height and
/// whether they stand in water `support` tells.
pub(crate) fn price(spans: &[Span], support: impl Fn(f64) -> (f64, bool)) -> (f64, f64) {
    let decks = spans
        .iter()
        .map(|span| (span.to - span.from) * span.kind.rate(span.to - span.from))
        .sum();
    let last = spans.last().map(|span| span.to);
    let ends = spans.iter().map(|span| span.from).chain(last);
    let supports = ends
        .map(|along| {
            let (height, wet) = support(along);
            400.0 + 55.0 * height.max(0.0) + if wet { 900.0 } else { 0.0 }
        })
        .sum();
    (decks, supports)
}

/// The ground under a track at evenly spaced places, and the rails over it.
pub(crate) struct Section<'a> {
    /// Metres between two places.
    pub step: f64,
    pub ground: &'a [f64],
    pub rails: &'a [f64],
    pub water_level: f64,
    pub openings: &'a [Opening],
}

impl Section<'_> {
    fn is_wet(&self, index: usize) -> bool {
        self.ground[index] < self.water_level
    }

    /// The height of the rails over the ground, negative in a cutting.
    fn fill(&self, index: usize) -> f64 {
        self.rails[index] - self.ground[index]
    }

    /// The bridges this track needs, and their price in pounds.
    pub fn bridges(&self, path: &Path) -> Result<(Vec<Bridge>, f64), Refusal> {
        let last = self.ground.len() - 1;
        let mut runs: Vec<(usize, usize)> = Vec::new();
        let mut index = 0;
        while index <= last {
            if !self.is_wet(index) && self.fill(index) <= MAX_EARTH {
                index += 1;
                continue;
            }
            let along = |index: usize| index as f64 * self.step;
            let carried = |index: usize| {
                self.is_wet(index) || self.fill(index) > ABUTMENT || self.is_open(along(index))
            };
            let (mut from, mut to) = (index, index);
            while from > 0 && carried(from) {
                from -= 1;
            }
            while to < last && carried(to) {
                to += 1;
            }
            runs.push((from, to));
            index = to + 1;
        }
        // Over other track a bridge is only as long as the banks' feet ask for.
        for opening in self.openings {
            let from = ((opening.from - APPROACH) / self.step).floor().max(0.0) as usize;
            let to = ((opening.to + APPROACH) / self.step).ceil() as usize;
            runs.push((from, to.min(last)));
        }
        runs.sort_unstable();
        let mut joined: Vec<(usize, usize)> = Vec::new();
        for (from, to) in runs {
            match joined.last_mut() {
                Some(run) if from as f64 * self.step - run.1 as f64 * self.step < APART => {
                    run.1 = run.1.max(to);
                }
                _ => joined.push((from, to)),
            }
        }
        let mut price = 0.0;
        let bridges = joined
            .into_iter()
            .map(|run| {
                let (bridge, pounds) = self.bridge(path, run)?;
                price += pounds;
                Ok(bridge)
            })
            .collect::<Result<Vec<_>, Refusal>>()?;
        Ok((bridges, price))
    }

    fn bridge(&self, path: &Path, (from, to): (usize, usize)) -> Result<(Bridge, f64), Refusal> {
        if self.is_wet(from) || self.is_wet(to) {
            return Err(Refusal::EndsInWater);
        }
        let along = |index: usize| index as f64 * self.step;
        let mut height = 0.0f64;
        for index in from..=to {
            if self.is_wet(index) {
                let over = self.rails[index] - self.water_level;
                if over < CLEARANCE - 1e-6 {
                    return Err(Refusal::LowOverWater { over });
                }
            }
            height = height.max(self.rails[index] - self.ground[index].max(self.water_level));
        }
        if height > MAX_HEIGHT {
            return Err(Refusal::BridgeTooHigh { height });
        }
        let spans = self.spans(from, to);
        for span in &spans {
            let length = span.to - span.from;
            if length > MAX_SPAN {
                return Err(Refusal::SpanTooLong { span: length });
            }
            let radius = path.tightest_between(span.from, span.to);
            let limit = MIN_RADIUS.max(length * length / (8.0 * BOW));
            if radius < limit {
                return Err(Refusal::BridgeTooTight { radius, limit });
            }
        }
        let (decks, supports) = price(&spans, |place| {
            let index = ((place / self.step).round() as usize).min(self.ground.len() - 1);
            (self.fill(index), self.is_wet(index))
        });
        let bridge = Bridge {
            from: along(from),
            to: along(to),
            spans,
            height,
        };
        Ok((bridge, decks + supports))
    }

    /// Divides a bridge into spans: one over each stretch where no support can stand, which is deep
    /// water or other track, and even ones between.
    fn spans(&self, from: usize, to: usize) -> Vec<Span> {
        let deep = |index: usize| self.water_level - self.ground[index] > DEEP;
        let along = |index: usize| index as f64 * self.step;
        let mut free: Vec<(f64, f64, bool)> = Vec::new();
        let mut index = from;
        while index <= to {
            if !deep(index) {
                index += 1;
                continue;
            }
            // Neither end of the bridge is wet, so there is a place before and after.
            let before = index - 1;
            while deep(index) {
                index += 1;
            }
            free.push((along(before), along(index), true));
        }
        let (start, end) = (along(from), along(to));
        for opening in self.openings {
            let clamped = (opening.from.max(start), opening.to.min(end));
            if clamped.0 < clamped.1 {
                free.push((clamped.0, clamped.1, false));
            }
        }
        free.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut merged: Vec<(f64, f64, bool)> = Vec::new();
        for (from, to, wet) in free {
            match merged.last_mut() {
                Some(last) if from - last.1 < SLIVER => {
                    *last = (last.0, last.1.max(to), last.2 || wet);
                }
                _ => merged.push((from, to, wet)),
            }
        }
        let mut spans = Vec::new();
        let mut even = |from: f64, to: f64| {
            if to - from < 1e-6 {
                return;
            }
            let wet = |index: usize| {
                (from - 1e-6..=to + 1e-6).contains(&along(index)) && self.is_wet(index)
            };
            let (kind, most) = if (0..self.ground.len()).any(wet) {
                (SpanKind::Girder, GIRDER)
            } else {
                (SpanKind::Arch, ARCH)
            };
            let length = to - from;
            let count = (length / most).ceil().max(1.0) as usize;
            let place = |index: usize| from + length * index as f64 / count as f64;
            spans.extend((0..count).map(|index| Span {
                from: place(index),
                to: if index + 1 == count {
                    to
                } else {
                    place(index + 1)
                },
                kind,
            }));
        };
        let mut at = start;
        for (from, to, _) in &merged {
            even(at, *from);
            at = *to;
        }
        even(at, end);
        spans.extend(merged.into_iter().map(|(from, to, wet)| Span {
            from,
            to,
            kind: if wet || to - from > GIRDER {
                SpanKind::Truss
            } else {
                SpanKind::Girder
            },
        }));
        spans.sort_by(|a, b| a.from.total_cmp(&b.from));
        spans
    }

    fn is_open(&self, along: f64) -> bool {
        let holds = |opening: &Opening| opening.from <= along && along <= opening.to;
        self.openings.iter().any(holds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survey::{Ends, POUND, Survey, survey};
    use crate::terrain::Terrain;
    use glam::DVec2;

    /// Water from x = 0 to `width` with a bed `depth` below it; the banks are 5 m high.
    fn lake(width: f64, depth: f64) -> Terrain {
        Terrain::from_fn(0.0, move |at| {
            if (0.0..=width).contains(&at.x) {
                -depth
            } else {
                5.0
            }
        })
    }

    /// Level ground at 0 with a valley `depth` deep from x = 0 to 200.
    fn valley(depth: f64) -> Terrain {
        Terrain::from_fn(-500.0, move |at| {
            if (0.0..=200.0).contains(&at.x) {
                -depth
            } else {
                0.0
            }
        })
    }

    fn across(land: &Terrain, from: f64, to: f64) -> Result<Survey, Refusal> {
        let path = Path::straight(DVec2::new(from, 0.0), DVec2::new(to, 0.0)).unwrap();
        survey(land, path, 0.04, Ends::default())
    }

    #[test]
    fn shallow_water_takes_piers_and_costs_more_than_the_ground() {
        let survey = across(&lake(150.0, 5.0), -200.0, 400.0).unwrap();
        let [bridge] = &survey.bridges[..] else {
            panic!("{:?}", survey.bridges);
        };
        // Along the track, which begins 200 m before the water.
        assert!(bridge.from <= 200.0 && bridge.to >= 350.0);
        assert!(bridge.spans.iter().all(|s| s.kind == SpanKind::Girder));
        assert!(bridge.longest_span() <= GIRDER && bridge.spans.len() >= 5);
        assert_eq!(bridge.spans[0].from, bridge.from);
        assert_eq!(bridge.spans.last().unwrap().to, bridge.to);
        for pair in bridge.spans.windows(2) {
            assert_eq!(pair[0].to, pair[1].from);
        }
        let dry = across(&Terrain::from_fn(-9.0, |_| 5.0), -200.0, 400.0).unwrap();
        assert!(survey.price - dry.price > (bridge.length() * 120.0) as i64 * POUND);
        let wider = across(&lake(300.0, 5.0), -200.0, 400.0).unwrap();
        assert!(wider.price > survey.price);
    }

    #[test]
    fn deep_water_takes_one_span_or_none() {
        let survey = across(&lake(60.0, 15.0), -200.0, 300.0).unwrap();
        let truss = |s: &&Span| s.kind == SpanKind::Truss;
        assert_eq!(survey.bridges[0].spans.iter().filter(truss).count(), 1);
        let refusal = across(&lake(200.0, 15.0), -200.0, 400.0).unwrap_err();
        assert!(matches!(refusal, Refusal::SpanTooLong { span } if span > 190.0));
    }

    #[test]
    fn a_valley_takes_a_viaduct_up_to_a_height() {
        let low = across(&valley(20.0), -300.0, 500.0).unwrap();
        let high = across(&valley(40.0), -300.0, 500.0).unwrap();
        assert!(
            low.bridges[0]
                .spans
                .iter()
                .all(|s| s.kind == SpanKind::Arch)
        );
        assert!((8.0..=20.0).contains(&low.bridges[0].height));
        assert!(high.price > low.price, "{} {}", high.price, low.price);
        let refusal = across(&valley(80.0), -300.0, 500.0).unwrap_err();
        assert!(
            matches!(refusal, Refusal::BridgeTooHigh { height } if height > MAX_HEIGHT),
            "{refusal}"
        );
    }

    #[test]
    fn a_bridge_reaches_both_banks_high_enough_and_does_not_bend_much() {
        let land = lake(150.0, 5.0);
        assert_eq!(
            across(&land, -200.0, 80.0).unwrap_err(),
            Refusal::EndsInWater
        );
        let path = Path::straight(DVec2::new(-40.0, 0.0), DVec2::new(300.0, 0.0)).unwrap();
        let ends = Ends {
            start: Some(0.5),
            end: None,
        };
        let refusal = survey(&land, path, 0.02, ends).unwrap_err();
        assert!(matches!(refusal, Refusal::LowOverWater { over } if over < CLEARANCE));
        let bent = Path::between(
            DVec2::new(-30.0, 0.0),
            Some(DVec2::new(0.6, 0.8)),
            DVec2::new(180.0, 0.0),
            None,
        )
        .unwrap();
        let refusal = survey(&land, bent, 0.04, Ends::default()).unwrap_err();
        assert!(
            matches!(refusal, Refusal::BridgeTooTight { .. }),
            "{refusal}"
        );
    }

    #[test]
    fn a_bridge_reads_the_same_from_its_other_end() {
        let survey = across(&lake(60.0, 15.0), -200.0, 300.0).unwrap();
        let (bridge, length) = (&survey.bridges[0], survey.path.length());
        let turned = bridge.reversed(length);
        assert!(turned.spans.iter().all(|span| span.from < span.to));
        assert_eq!(turned.spans[0].from, turned.from);
        assert_eq!(turned.reversed(length).spans.len(), bridge.spans.len());
        assert!((turned.from - (length - bridge.to)).abs() < 1e-9);
    }
}
