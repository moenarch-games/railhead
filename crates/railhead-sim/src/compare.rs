//! What a tunnel saves: the same track laid over the hill, and laid round it.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

use glam::DVec2;

use crate::build::Draft;
use crate::command::{Anchor, Command, Course};
use crate::crossing::Crossing;
use crate::geometry::perp;
use crate::survey::{CLIMB_WORTH, Money, POUND, Refusal, Survey};
use crate::tunnel::{Through, Tunnel};
use crate::world::World;

/// How far to a side a way round goes, as shares of the way straight on.
const ASIDE: [f64; 6] = [0.12, 0.25, 0.4, 0.6, 0.85, 1.1];
/// How far off a place may be to be the one that was just laid to.
const SAME: f64 = 1.0;

/// One way to get from here to there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way {
    pub length: f64,
    /// What a train climbs on it there and back, in metres.
    pub climb: f64,
    pub price: Money,
    /// Metres of it in tunnels and on bridges.
    pub bored: f64,
    pub bridged: f64,
}

impl Way {
    fn of(surveys: &[Survey], price: Money) -> Self {
        let sum = |what: &dyn Fn(&Survey) -> f64| surveys.iter().map(what).sum();
        Self {
            length: sum(&|survey| survey.path.length()),
            climb: sum(&|survey| survey.profile.climb()),
            price,
            bored: sum(&|survey| survey.tunnels.iter().map(Tunnel::length).sum()),
            bridged: sum(&|survey| survey.bridges.iter().map(|b| b.length()).sum()),
        }
    }

    fn burden(&self) -> f64 {
        self.price as f64 / POUND as f64 + CLIMB_WORTH * self.climb
    }
}

/// A tunnel beside the ways that do without one.
#[derive(Clone, Debug)]
pub struct Comparison {
    pub tunnel: Way,
    /// The same way under the open sky, or why there is none.
    pub over: Result<Way, Refusal>,
    /// The best of a few ways round the hill and its track, if there is one.
    pub round: Option<(Way, Vec<Survey>)>,
}

impl World {
    /// Weighs the track `command` would lay, if a tunnel is in it, against track without one.
    /// It asks for no money, so that a tunnel to save up for can be weighed as well.
    #[must_use]
    pub fn compare(&self, command: &Command) -> Option<Comparison> {
        let Command::LayTrack {
            from,
            to,
            gradient,
            crossing,
            double,
            course,
        } = *command
        else {
            return None;
        };
        let laid = self.plan_freely(command).ok()?;
        if laid.surveys.iter().all(|survey| survey.tunnels.is_empty()) {
            return None;
        }
        let over = self.plan_freely(&Command::LayTrack {
            from,
            to,
            gradient,
            crossing,
            double,
            course: Course {
                through: Through::Open,
                ..course
            },
        });
        let (first, last) = (self.place(from)?, self.place(to)?);
        let rounds = ASIDE.iter().flat_map(|share| [*share, -share]);
        // By one place beside the hill, or by three on a bow round it.
        let bows = [&[FRAC_PI_2][..], &[FRAC_PI_4, FRAC_PI_2, 3.0 * FRAC_PI_4]];
        let rounds = rounds.flat_map(|share| bows.map(|bow| (share, bow)));
        let rounds = rounds.filter_map(|(share, bow)| {
            let places = bow.iter().map(|angle| {
                let on = 0.5 - 0.5 * libm::cos(*angle);
                first.lerp(last, on) + perp(last - first) * share * libm::sin(*angle)
            });
            let places: Vec<DVec2> = places.collect();
            self.by(from, &places, to, gradient, crossing, double)
        });
        Some(Comparison {
            tunnel: Way::of(&laid.surveys, laid.price),
            over: over.map(|plan| Way::of(&plan.surveys, plan.price)),
            round: rounds.min_by(|a, b| a.0.burden().total_cmp(&b.0.burden())),
        })
    }

    /// Open track by way of `places`.
    fn by(
        &self,
        from: Anchor,
        places: &[DVec2],
        to: Anchor,
        gradient: f64,
        crossing: Crossing,
        double: bool,
    ) -> Option<(Way, Vec<Survey>)> {
        let course = Course {
            through: Through::Open,
            lift: None,
        };
        let mut draft = Draft::new(self);
        let mut laid = Vec::new();
        let mut at = from;
        for place in places {
            let next = Anchor::Ground(*place);
            laid.push(draft.track(at, next, gradient, crossing, course).ok()?);
            at = Anchor::Node(draft.network().nearest_node(*place, SAME)?);
        }
        laid.push(draft.track(at, to, gradient, crossing, course).ok()?);
        if double {
            for piece in laid {
                draft.second_to(piece).ok()?;
            }
        }
        let way = Way::of(&draft.surveys, draft.price);
        Some((way, draft.surveys))
    }

    fn place(&self, anchor: Anchor) -> Option<DVec2> {
        match anchor {
            Anchor::Ground(at) => Some(at),
            Anchor::Node(id) => Some(self.network.nodes.get(&id)?.at),
            Anchor::Track(spot) => {
                let segment = self.network.segments.get(&spot.segment)?;
                Some(segment.path.at(spot.along).0)
            }
        }
    }
}
