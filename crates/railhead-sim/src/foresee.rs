//! Whether the trains there are will lock each other in if nobody does anything about it, and what
//! helps, found out by running copies of the world on. No train that closes the line at once is sold,
//! but one more may also lock the others in after months, and so may signals, another route, a second
//! track or a loop that is taken up: [`Lookout`] looks anew whenever something was done.

use std::collections::{BTreeMap, BTreeSet};

use crate::autoplay::MONTHS;
use crate::command::Command;
use crate::errand::{Errand, pause};
use crate::signal::Post;
use crate::survey::{Money, POUND};
use crate::track::TrainId;
use crate::train::Stop;
use crate::world::{Event, MONTH, World};

/// How many ticks pass between two pauses, and between two tries to do something for the trains.
const BIT: u64 = 10;
const LOOKS: u64 = 50;
/// How long trains may take to come loose once something was done for them.
const LOOSENS: u64 = MONTH / 4;
/// What the company on paper can spend, and the years it has.
const PLENTY: Money = 1_000_000 * POUND;
const YEARS: u32 = 1_000;

/// Trains that will lock each other in, or have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Jam {
    pub trains: Vec<TrainId>,
    /// The tick at which they will, or at which they were found to have.
    pub at: u64,
    /// What gets them out of it, once it is known.
    pub cure: Option<Cure>,
    /// They and those they wait for.
    around: Vec<TrainId>,
}

/// What is to be done so that the trains can go on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cure {
    /// Signals that were placed since all was well are taken away.
    Unsign(Vec<Post>),
    /// A train gets back the route it had when all was well.
    Reroute(TrainId, Vec<Stop>),
    /// A train goes back to the station behind it.
    TurnBack(TrainId),
    /// It does once they have locked each other in. That happens once, and not again.
    TurnBackThen(TrainId),
    /// It is sold, at the station where it stands or the next it comes to.
    Sell(TrainId),
    /// It is lifted off once they have locked each other in: none comes to a station before that.
    SellThen(TrainId),
    /// It is sold first. That alone is not enough, but of all single sales it gives the most time.
    SellFirst(TrainId),
}

impl Cure {
    /// The train it is about, if it is about one.
    #[must_use]
    pub fn train(&self) -> Option<TrainId> {
        match self {
            Self::Unsign(_) => None,
            Self::Reroute(id, _)
            | Self::TurnBack(id)
            | Self::TurnBackThen(id)
            | Self::Sell(id)
            | Self::SellThen(id)
            | Self::SellFirst(id) => Some(*id),
        }
    }

    #[must_use]
    pub fn commands(&self) -> Vec<Command> {
        match self {
            Self::Unsign(posts) => posts.iter().copied().map(Command::RemoveSignal).collect(),
            Self::Reroute(id, stops) => vec![Command::SetRoute {
                train: *id,
                stops: stops.clone(),
            }],
            Self::TurnBack(id) | Self::TurnBackThen(id) => vec![Command::TurnBack(*id)],
            Self::Sell(id) | Self::SellThen(id) | Self::SellFirst(id) => {
                vec![Command::SellTrain(*id)]
            }
        }
    }

    /// Whether it waits until they have locked.
    #[must_use]
    pub fn is_for_then(&self) -> bool {
        matches!(self, Self::TurnBackThen(_) | Self::SellThen(_))
    }

    /// Whether it is time for it.
    #[must_use]
    pub fn is_due(&self, world: &World) -> bool {
        let train = self.train().and_then(|id| world.trains.get(&id));
        !self.is_for_then() || train.is_some_and(|train| train.locked)
    }

    /// Does it if it can be done now.
    fn is_done(&self, world: &mut World) -> bool {
        self.is_due(world)
            && self
                .commands()
                .iter()
                .all(|command| world.apply(command).is_ok())
    }
}

impl World {
    /// The next trains to lock each other in within [`MONTHS`] if the company is left as it is, or
    /// those that have already, a bit at a time. What helps them is another search: [`Self::curing`].
    #[must_use]
    pub fn foreseeing(&self) -> Errand<Option<Jam>> {
        let world = self.clone();
        Errand::new(async move { world.next_jam(None, &[]).await })
    }

    /// What is to be done for the trains of `jam`, if it is not one of `undoes`, which take back what
    /// was done of late.
    #[must_use]
    pub fn curing(&self, jam: &Jam, undoes: Vec<Cure>) -> Errand<Option<Cure>> {
        let (world, around, at) = (self.clone(), jam.around.clone(), jam.at);
        Errand::new(async move { world.cure(&around, at, undoes).await })
    }

    async fn cure(&self, around: &[TrainId], at: u64, undoes: Vec<Cure>) -> Option<Cure> {
        let there = || around.iter().filter(|id| self.trains.contains_key(id));
        let is_here = |id: &TrainId| self.trains[id].standing_at().is_some();
        // What costs nothing first. A train that can be sold here and now is told before others.
        let turns = there().map(|id| Cure::TurnBack(*id));
        let turns = turns.filter(|cure| self.plan(&cure.commands()[0]).is_ok());
        let is_locked = there().any(|id| self.trains[id].locked);
        let then = || there().filter(|_| !is_locked);
        let sells = |here: bool| {
            let those = there().filter(move |id| is_here(id) == here);
            those.map(|id| Cure::Sell(*id))
        };
        let cures: Vec<Cure> = turns
            .chain(then().map(|id| Cure::TurnBackThen(*id)))
            .chain(undoes)
            .chain(sells(true))
            .chain(sells(false))
            .chain(then().map(|id| Cure::SellThen(*id)))
            .collect();
        let mut first = None;
        let mut latest = at;
        for cure in cures {
            // Others that lock elsewhere are another matter.
            let Some(next) = self.next_jam(Some(&cure), around).await else {
                return Some(cure);
            };
            if let Cure::Sell(id) = cure
                && next.at > latest
            {
                (first, latest) = (Some(Cure::SellFirst(id)), next.at);
            }
        }
        first
    }

    /// Runs on until trains lock, one of `whose` among them if it names any, although `cure` was done
    /// as soon as it could be.
    async fn next_jam(&self, cure: Option<&Cure>, whose: &[TrainId]) -> Option<Jam> {
        let mut world = self.clone();
        world.scenario.years = YEARS;
        world.cash = PLENTY;
        world.events.clear();
        let mut cure = cure;
        // When it was done, or when it was time for it.
        let mut cured = self.tick;
        let is_theirs = |id: &TrainId| whose.is_empty() || whose.contains(id);
        while world.tick < self.tick + MONTHS as u64 * MONTH {
            if (world.tick - self.tick).is_multiple_of(LOOKS) {
                if cure.is_some_and(|cure| cure.is_done(&mut world)) {
                    cure = None;
                    cured = world.tick;
                }
                // Of those that are locked as it begins no event tells again. They may be about to come
                // loose, because one of them was turned back a moment ago.
                if world.tick >= cured + LOOSENS {
                    let stuck = world.trains.iter().filter(|(_, train)| train.locked);
                    let stuck: Vec<TrainId> = stuck.map(|(id, _)| *id).collect();
                    if stuck.iter().any(is_theirs) {
                        let at = self.tick;
                        return Some(Jam {
                            at,
                            ..world.jam_of(stuck)
                        });
                    }
                }
            }
            if world.tick.is_multiple_of(BIT) {
                pause().await;
            }
            world.tick();
            for event in std::mem::take(&mut world.events) {
                let Event::Locked { trains } = event else {
                    continue;
                };
                let awaits = cure.filter(|cure| cure.is_for_then());
                if awaits
                    .and_then(Cure::train)
                    .is_some_and(|id| trains.contains(&id))
                {
                    cured = world.tick;
                } else if trains.iter().any(is_theirs) {
                    return Some(world.jam_of(trains));
                }
            }
        }
        // What could never be done is no help.
        cure.map(|_| Jam {
            at: self.tick,
            ..world.jam_of(whose.to_vec())
        })
    }

    fn jam_of(&self, trains: Vec<TrainId>) -> Jam {
        let mut around = trains.clone();
        let holds = trains.iter().filter_map(|id| self.trains.get(id)?.hold?.by);
        around.extend(holds.filter(|id| !trains.contains(id)));
        Jam {
            trains,
            at: self.tick,
            cure: None,
            around,
        }
    }
}

/// After how many ticks with nothing done it is looked ahead again: a lock is then known of for more
/// than a year before it comes.
const AGAIN: u64 = 15 * MONTH;

/// Looks ahead for as long as a game is played: anew whenever something was done, and now and then
/// when nothing was, so that no lock comes without a word.
#[derive(Debug, Default)]
pub struct Lookout {
    known: Option<Jam>,
    /// What it is at: first whether trains lock, then what helps them.
    ahead: Option<Errand<Option<Jam>>>,
    help: Option<Errand<Option<Cure>>>,
    /// The tick from which it last looked.
    from: u64,
    /// The signals and the routes there were when all was well.
    well: Option<Well>,
}

/// What can be had back for nothing.
#[derive(Debug)]
struct Well {
    signals: BTreeSet<Post>,
    routes: BTreeMap<TrainId, Vec<Stop>>,
}

impl Well {
    fn of(world: &World) -> Self {
        let trains = world.trains.iter();
        Self {
            signals: world.network.signals().map(|(post, _)| post).collect(),
            routes: trains
                .map(|(id, train)| (*id, train.route.clone()))
                .collect(),
        }
    }

    /// What brings them back, each by itself.
    fn undoes(&self, world: &World) -> Vec<Cure> {
        let signals = world.network.signals().map(|(post, _)| post);
        let new: Vec<Post> = signals
            .filter(|post| !self.signals.contains(post))
            .collect();
        let unsign = (!new.is_empty()).then_some(Cure::Unsign(new));
        let routes = self.routes.iter().filter(|(id, had)| {
            let is_other = world
                .trains
                .get(id)
                .is_some_and(|train| train.route != **had);
            is_other && had.len() > 1
        });
        let reroutes = routes.map(|(id, had)| Cure::Reroute(*id, had.clone()));
        unsign.into_iter().chain(reroutes).collect()
    }
}

impl Lookout {
    /// The trains that will lock each other in next, as far as it knows.
    #[must_use]
    pub fn jam(&self) -> Option<&Jam> {
        self.known.as_ref()
    }

    #[must_use]
    pub fn is_looking(&self) -> bool {
        self.ahead.is_some() || self.help.is_some()
    }

    /// Whether it knows that trains will lock, but not yet what helps.
    #[must_use]
    pub fn seeks_help(&self) -> bool {
        self.help.is_some()
    }

    /// Something was done: it looks anew. What it knew holds until it has.
    pub fn look(&mut self, world: &World) {
        self.help = None;
        self.from = world.tick;
        let on_their_way = world.trains.values().filter(|train| train.running);
        // One alone finds its way closed at most, and that is said when it does.
        self.ahead = (on_their_way.count() > 0).then(|| world.foreseeing());
        if self.ahead.is_none() {
            self.known = None;
            self.well = Some(Well::of(world));
        }
    }

    /// Something happened by itself that changes what comes, or came as it was foreseen.
    pub fn hear(&mut self, world: &World, event: &Event) {
        if matches!(
            event,
            Event::Locked { .. } | Event::Laid { .. } | Event::NotLaid { .. }
        ) {
            self.look(world);
        }
    }

    /// Looks a bit further. Whether there is more to look at.
    pub fn go_on(&mut self, world: &World) -> bool {
        if let Some(work) = &mut self.ahead {
            if let Some(found) = work.go_on() {
                self.ahead = None;
                if found.is_none() {
                    self.well = Some(Well::of(world));
                }
                let undoes = || self.well.as_ref().map(|well| well.undoes(world));
                self.help = found
                    .as_ref()
                    .map(|jam| world.curing(jam, undoes().unwrap_or_default()));
                self.known = found;
            }
        } else if let Some(work) = &mut self.help {
            if let Some(cure) = work.go_on() {
                self.help = None;
                if let Some(jam) = &mut self.known {
                    jam.cure = cure;
                }
            }
        } else if world.tick >= self.from + AGAIN {
            self.look(world);
        }
        self.is_looking()
    }
}
