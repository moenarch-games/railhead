//! Track that meets other track without joining it: on the level, over it or under it.

use glam::DVec2;

use crate::bridge::Opening;
use crate::geometry::{Meeting, Path};
use crate::survey::{Pin, Refusal, Survey};
use crate::track::{CLEARANCE, Diamond, FANNING, Network, SegmentId, Spot};
use crate::tunnel;

/// How far the rails that cross over others are above them: an engine's chimney, the deck of the
/// bridge, and a hand's breadth.
pub const OVER: f64 = 10.0;
/// The flattest angle tracks cross at on the level, and one over the other.
pub const LEAST_LEVEL: f64 = 0.35;
pub const LEAST_OVER: f64 = 0.4;
/// A crossing keeps this far from any junction, signal, end or station on either track.
pub const APART: f64 = 14.0;
/// Rails cross on the level if they are no further apart in height than this.
const LEVEL: f64 = 0.35;
/// Half the way that a bridge leaves free for a track under it, and half its own width.
const HALF_WAY: f64 = 5.2;
const HALF_DECK: f64 = 4.2;
/// How near to the middle of a track a pier may stand.
const PIER_CLEAR: f64 = 4.6;

/// How new track crosses what is in its way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Crossing {
    /// The rails of both meet in one plane.
    #[default]
    Level,
    /// A bridge carries the new track over the other.
    Over,
}

/// A place where planned track meets track that is there.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub segment: SegmentId,
    pub meeting: Meeting,
    /// The height of the rails that are there.
    pub height: f64,
    /// Whether these are on a bridge.
    pub bridged: bool,
    /// Whether these are in a tunnel.
    pub buried: bool,
}

impl Network {
    /// The places where `path` meets other track, except at the places in `shared`, where it joins.
    #[must_use]
    pub fn hits(&self, path: &Path, shared: &[DVec2]) -> Vec<Hit> {
        let mut hits = Vec::new();
        for (id, segment) in &self.segments {
            if apart(path, &segment.path) > 40.0 {
                continue;
            }
            for meeting in path.meets(&segment.path) {
                if shared.iter().any(|at| at.distance(meeting.at) < 1.0) {
                    continue;
                }
                hits.push(Hit {
                    segment: *id,
                    meeting,
                    height: segment.profile.height(meeting.along[1]),
                    bridged: segment.is_bridge(meeting.along[1]),
                    buried: segment.is_tunnel(meeting.along[1]),
                });
            }
        }
        hits.sort_by(|a, b| a.meeting.along[0].total_cmp(&b.meeting.along[0]));
        hits
    }

    /// What the track at `hits` asks of the heights of track that crosses it as `crossing` says.
    ///
    /// # Errors
    ///
    /// Why it cannot be crossed there.
    pub fn pins(&self, hits: &[Hit], crossing: Crossing) -> Result<Vec<Pin>, Refusal> {
        let mut pins: Vec<Pin> = Vec::new();
        for hit in hits {
            let segment = &self.segments[&hit.segment];
            // Under a bridge there may be room, and over a tunnel; that shows once the heights are
            // known.
            if hit.buried || (hit.bridged && crossing == Crossing::Level) {
                continue;
            }
            let least = match crossing {
                Crossing::Level => LEAST_LEVEL,
                Crossing::Over => LEAST_OVER,
            };
            let angle = hit.meeting.angle;
            if angle < least {
                return Err(Refusal::CrossesTooFlat { angle, least });
            }
            let along = hit.meeting.along[0];
            match crossing {
                Crossing::Level => {
                    if segment.station.is_some() {
                        return Err(Refusal::StationHere);
                    }
                    let there = hit.meeting.along[1];
                    if there < APART || there > segment.length() - APART {
                        return Err(Refusal::CrossesTooNear { needed: APART });
                    }
                    pins.push(Pin::Level {
                        along,
                        height: hit.height,
                    });
                }
                Crossing::Over => {
                    let (sin, cos) = libm::sincos(angle);
                    let half = (HALF_WAY + HALF_DECK * cos) / sin;
                    let height = hit.height + OVER;
                    match pins.last_mut() {
                        // Two tracks side by side take one span.
                        Some(Pin::Over {
                            opening,
                            height: before,
                        }) if along - half < opening.to + 6.0 => {
                            opening.to = along + half;
                            *before = before.max(height);
                        }
                        _ => pins.push(Pin::Over {
                            opening: Opening {
                                from: along - half,
                                to: along + half,
                            },
                            height,
                        }),
                    }
                }
            }
        }
        Ok(pins)
    }

    /// Whether the surveyed track gets past everything at `hits`, and nothing else is closer than
    /// it may be. The new track joins others at `shared`; it may run beside
    /// the segments in `beside`.
    ///
    /// # Errors
    ///
    /// What is in the way.
    pub fn passes(
        &self,
        survey: &Survey,
        hits: &[Hit],
        shared: &[DVec2],
        beside: &[SegmentId],
    ) -> Result<(), Refusal> {
        let Survey {
            path,
            profile,
            bridges,
            ..
        } = survey;
        for hit in hits {
            let segment = &self.segments[&hit.segment];
            let [here, there] = hit.meeting.along;
            let over = profile.height(here) - hit.height;
            if hit.buried || survey.is_tunnel(here) {
                if is_apart((-over, survey.is_tunnel(here)), hit.buried) {
                    continue;
                }
                return Err(Refusal::TooNearTunnel { apart: over });
            }
            let is_bridge = bridges.iter().any(|bridge| bridge.holds(here));
            if over >= OVER - 0.3 && is_bridge {
                continue;
            }
            if hit.bridged {
                if over > -(OVER - 0.3) {
                    return Err(Refusal::TrackInTheWay);
                }
                let bridge = segment.bridges.iter().find(|bridge| bridge.holds(there));
                let spans = bridge.map_or(&[][..], |bridge| &bridge.spans);
                let sin = libm::sin(hit.meeting.angle);
                let near = |along: f64| (along - there).abs() * sin < PIER_CLEAR;
                if spans.iter().any(|span| near(span.from) || near(span.to)) {
                    return Err(Refusal::PierInTheWay);
                }
                continue;
            }
            if hit.meeting.angle < LEAST_LEVEL {
                return Err(Refusal::CrossesTooFlat {
                    angle: hit.meeting.angle,
                    least: LEAST_LEVEL,
                });
            }
            if segment.station.is_some() || over.abs() > LEVEL {
                return Err(Refusal::TrackInTheWay);
            }
            if is_bridge {
                return Err(Refusal::OnABridge);
            }
            let ends = [here, path.length() - here, there, segment.length() - there];
            if ends.iter().any(|end| *end < APART) {
                return Err(Refusal::CrossesTooNear { needed: APART });
            }
        }
        if self.is_on_shaft(survey) {
            Err(Refusal::ShaftInTheWay)
        } else if self.is_clear(survey, hits, shared, beside) {
            Ok(())
        } else {
            Err(Refusal::TrackInTheWay)
        }
    }

    /// Whether a shaft that comes up at `at` keeps clear of all track above the ground.
    pub(crate) fn is_free_for_shaft(&self, at: DVec2) -> bool {
        self.segments.values().all(|segment| {
            let (along, off) = segment.path.nearest(at);
            off >= tunnel::SHAFT_CLEAR || segment.is_tunnel(along)
        })
    }

    /// Whether a shaft of the surveyed track comes up in other track, or it runs over one.
    fn is_on_shaft(&self, survey: &Survey) -> bool {
        let on = |path: &Path, is_tunnel: &dyn Fn(f64) -> bool, shaft: DVec2| {
            let (along, off) = path.nearest(shaft);
            off < tunnel::SHAFT_CLEAR && !is_tunnel(along)
        };
        let shafts = survey.tunnels.iter().flat_map(|tunnel| &tunnel.shafts);
        let mut own = shafts.map(|along| survey.path.at(*along).0);
        let others = || self.segments.values();
        let is_under = own.any(|shaft| {
            others().any(|other| on(&other.path, &|along| other.is_tunnel(along), shaft))
        });
        is_under
            || others().any(|other| {
                let shafts = other.tunnels.iter().flat_map(|tunnel| &tunnel.shafts);
                let mut places = shafts.map(|along| other.path.at(*along).0);
                places.any(|shaft| on(&survey.path, &|along| survey.is_tunnel(along), shaft))
            })
    }

    /// Whether the surveyed track keeps clear of all other, except where it leaves the places in
    /// `shared`, which lie on both, and where it crosses.
    fn is_clear(
        &self,
        survey: &Survey,
        hits: &[Hit],
        shared: &[DVec2],
        beside: &[SegmentId],
    ) -> bool {
        let path = &survey.path;
        // How high the rails are, and whether in a tunnel.
        let here = |along: f64| (survey.profile.height(along), survey.is_tunnel(along));
        // Beside a shared place track may fan out, but not lie on top of other track.
        let crosses = |at: DVec2| {
            hits.iter().any(|hit| {
                let reach = CLEARANCE / libm::sin(hit.meeting.angle) + 7.0;
                hit.meeting.at.distance(at) < reach
            })
        };
        let joined = |at: DVec2| shared.iter().any(|place| place.distance(at) < 1.0);
        let near = || {
            let all = self.segments.values();
            all.filter(|other| apart(path, &other.path) <= CLEARANCE)
        };
        let apart_from_all = [0.0, 0.5, 1.0].into_iter().all(|share| {
            let along = path.length() * share;
            let at = path.at(along).0;
            let is_on = |other: &crate::track::Segment| {
                let (there, off) = other.path.nearest(at);
                let (height, buried) = here(along);
                let gap = other.profile.height(there) - height;
                off <= 0.5 * CLEARANCE && !is_apart((gap, buried), other.is_tunnel(there))
            };
            joined(at) || crosses(at) || !near().any(is_on)
        });
        if !apart_from_all {
            return false;
        }
        let steps = (path.length() / 6.0).ceil() as usize;
        let points: Vec<(DVec2, (f64, bool))> = (0..=steps)
            .map(|i| {
                let along = path.length() * i as f64 / steps as f64;
                (path.at(along).0, here(along))
            })
            .collect();
        self.segments.iter().all(|(id, segment)| {
            if beside.contains(id) || apart(path, &segment.path) > CLEARANCE {
                return true;
            }
            let count = (segment.length() / 6.0).ceil() as usize;
            let mut spots = (0..=count).map(|i| {
                let along = segment.length() * i as f64 / count as f64;
                let height = segment.profile.height(along);
                (segment.path.at(along).0, height, segment.is_tunnel(along))
            });
            spots.all(|(other, there, is_tunnel)| {
                points.iter().all(|(point, (height, buried))| {
                    point.distance_squared(other) >= CLEARANCE * CLEARANCE
                        || crosses(*point)
                        || is_apart((there - height, *buried), is_tunnel)
                        || shared.iter().any(|at| {
                            at.distance_squared(other) < FANNING * FANNING
                                && at.distance_squared(*point) < FANNING * FANNING
                        })
                })
            })
        })
    }

    /// Notes where the newly laid `segment` crosses others on the level.
    pub(crate) fn note_diamonds(&mut self, segment: SegmentId) {
        let laid = &self.segments[&segment];
        let ends = laid.nodes.map(|id| self.nodes[&id].at);
        let mut found = Vec::new();
        for hit in self.hits(&laid.path, &ends) {
            if hit.segment == segment {
                continue;
            }
            let [here, there] = hit.meeting.along;
            let height = laid.profile.height(here);
            if (height - hit.height).abs() <= LEVEL && !hit.bridged && !laid.is_bridge(here) {
                found.push(Diamond {
                    at: hit.meeting.at,
                    height,
                    segments: [segment, hit.segment],
                    along: [here, there],
                });
            }
        }
        self.diamonds.extend(found);
    }

    /// Whether the spot keeps `needed` metres from every level crossing.
    pub(crate) fn off_diamonds(&self, spot: Spot, needed: f64) -> Result<(), Refusal> {
        if self.to_diamond(spot) < needed {
            Err(Refusal::CrossingHere)
        } else {
            Ok(())
        }
    }
}

/// Whether enough ground is between two tracks, the other `gap` metres over this one: the lower one is
/// in a tunnel.
fn is_apart((gap, buried): (f64, bool), other_buried: bool) -> bool {
    (buried && gap >= tunnel::APART - 0.1) || (other_buried && gap <= 0.1 - tunnel::APART)
}

/// How far apart two paths are at least, by the boxes round them.
fn apart(a: &Path, b: &Path) -> f64 {
    let ((low, high), (other_low, other_high)) = (a.bounds(), b.bounds());
    (low - other_high)
        .max(other_low - high)
        .max(DVec2::ZERO)
        .length()
}
