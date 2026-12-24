//! Track that meets other track without joining it: on the level, over it or under it.

use glam::DVec2;

use crate::bridge::{Bridge, Opening};
use crate::geometry::{Meeting, Path};
use crate::survey::{Pin, Profile, Refusal};
use crate::track::{CLEARANCE, Diamond, FANNING, Network, SegmentId, Spot};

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
            // Under a bridge there may be room; that shows once the heights are known.
            if hit.bridged && crossing == Crossing::Level {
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

    /// Whether track with these heights and bridges gets past everything at `hits`, and nothing
    /// else is closer than it may be. The new track joins others at `shared`; it may run beside
    /// the segments in `beside`.
    ///
    /// # Errors
    ///
    /// What is in the way.
    pub fn passes(
        &self,
        path: &Path,
        profile: &Profile,
        bridges: &[Bridge],
        hits: &[Hit],
        shared: &[DVec2],
        beside: &[SegmentId],
    ) -> Result<(), Refusal> {
        for hit in hits {
            let segment = &self.segments[&hit.segment];
            let [here, there] = hit.meeting.along;
            let over = profile.height(here) - hit.height;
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
        if self.is_clear(path, hits, shared, beside) {
            Ok(())
        } else {
            Err(Refusal::TrackInTheWay)
        }
    }

    /// Whether `path` keeps clear of all other track, except where it leaves the places in
    /// `shared`, which lie on both, and where it crosses.
    fn is_clear(&self, path: &Path, hits: &[Hit], shared: &[DVec2], beside: &[SegmentId]) -> bool {
        // Beside a shared place track may fan out, but not lie on top of other track.
        let crosses = |at: DVec2| {
            hits.iter().any(|hit| {
                let reach = CLEARANCE / libm::sin(hit.meeting.angle) + 7.0;
                hit.meeting.at.distance(at) < reach
            })
        };
        let joined = |at: DVec2| shared.iter().any(|place| place.distance(at) < 1.0);
        let apart_from_all = [0.0, 0.5, 1.0].into_iter().all(|share| {
            let at = path.at(path.length() * share).0;
            joined(at) || crosses(at) || self.nearest(at, 0.5 * CLEARANCE).is_none()
        });
        if !apart_from_all {
            return false;
        }
        let steps = (path.length() / 6.0).ceil() as usize;
        let points: Vec<DVec2> = (0..=steps)
            .map(|i| path.at(path.length() * i as f64 / steps as f64).0)
            .collect();
        self.segments.iter().all(|(id, segment)| {
            if beside.contains(id) || apart(path, &segment.path) > CLEARANCE {
                return true;
            }
            let count = (segment.length() / 6.0).ceil() as usize;
            let mut spots = (0..=count).map(|i| {
                segment
                    .path
                    .at(segment.length() * i as f64 / count as f64)
                    .0
            });
            spots.all(|other| {
                points.iter().all(|point| {
                    point.distance_squared(other) >= CLEARANCE * CLEARANCE
                        || crosses(*point)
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

/// How far apart two paths are at least, by the boxes round them.
fn apart(a: &Path, b: &Path) -> f64 {
    let ((low, high), (other_low, other_high)) = (a.bounds(), b.bounds());
    (low - other_high)
        .max(other_low - high)
        .max(DVec2::ZERO)
        .length()
}
