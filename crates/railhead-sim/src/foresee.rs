//! Whether the trains there are will lock each other in if nobody does anything about it, found out by
//! running a copy of the world on. No train that would close the line is sold any more, but games from
//! before that have some, and one can still take up a loop.

use crate::autoplay::MONTHS;
use crate::command::Command;
use crate::errand::{Errand, pause};
use crate::survey::{Money, POUND};
use crate::track::TrainId;
use crate::world::{Event, MONTH, World};

/// How many ticks pass between two pauses, and between two tries to sell a train.
const LOOKS: u64 = 50;
/// What the company on paper can spend, and the years it has.
const PLENTY: Money = 1_000_000 * POUND;
const YEARS: u32 = 1_000;

/// Trains that will lock each other in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Jam {
    pub trains: Vec<TrainId>,
    /// The tick at which they will.
    pub at: u64,
    /// What keeps them from it, once it is known.
    pub cure: Option<Cure>,
    /// They and those they wait for.
    around: Vec<TrainId>,
}

/// What is to be done about one train so that the others can go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cure {
    /// It goes back to the station behind it.
    TurnBack(TrainId),
    /// It is sold, at the station where it stands or the next it comes to.
    Sell(TrainId),
}

impl Cure {
    #[must_use]
    pub fn train(self) -> TrainId {
        match self {
            Self::TurnBack(id) | Self::Sell(id) => id,
        }
    }

    #[must_use]
    pub fn command(self) -> Command {
        match self {
            Self::TurnBack(id) => Command::TurnBack(id),
            Self::Sell(id) => Command::SellTrain(id),
        }
    }
}

impl World {
    /// The next trains to lock each other in within [`MONTHS`] if the company is left as it is, a bit
    /// at a time. What helps them is another search: [`Self::curing`].
    #[must_use]
    pub fn foreseeing(&self) -> Errand<Option<Jam>> {
        let world = self.clone();
        Errand::new(async move { world.next_jam(None, &[]).await })
    }

    /// What is to be done so that the trains of `jam` do not lock.
    #[must_use]
    pub fn curing(&self, jam: &Jam) -> Errand<Option<Cure>> {
        let (world, around) = (self.clone(), jam.around.clone());
        Errand::new(async move { world.cure(&around).await })
    }

    async fn cure(&self, around: &[TrainId]) -> Option<Cure> {
        // To turn one back costs nothing. A train that can be sold here and now is told before others.
        let there = || around.iter().filter(|id| self.trains.contains_key(id));
        let is_here = |id: &TrainId| self.trains[id].standing_at().is_some();
        let sells = |here: bool| {
            let those = there().filter(move |id| is_here(id) == here);
            those.map(|id| Cure::Sell(*id))
        };
        let turns = there().map(|id| Cure::TurnBack(*id));
        let turns = turns.filter(|cure| self.plan(&cure.command()).is_ok());
        let cures: Vec<Cure> = turns.chain(sells(true)).chain(sells(false)).collect();
        for cure in cures {
            // Others that lock elsewhere are another matter.
            if self.next_jam(Some(cure), around).await.is_none() {
                return Some(cure);
            }
        }
        None
    }

    /// Runs on until trains lock, one of `whose` among them if it names any.
    async fn next_jam(&self, cure: Option<Cure>, whose: &[TrainId]) -> Option<Jam> {
        let mut world = self.clone();
        world.scenario.years = YEARS;
        world.cash = PLENTY;
        world.events.clear();
        let mut cure = cure;
        while world.tick < self.tick + MONTHS as u64 * MONTH {
            if (world.tick - self.tick).is_multiple_of(LOOKS) {
                cure = cure.filter(|cure| world.apply(&cure.command()).is_err());
                pause().await;
            }
            world.tick();
            for event in std::mem::take(&mut world.events) {
                let Event::Locked { trains } = event else {
                    continue;
                };
                if !whose.is_empty() && !trains.iter().any(|id| whose.contains(id)) {
                    continue;
                }
                let mut around = trains.clone();
                let holds = trains.iter().filter_map(|id| world.trains[id].hold?.by);
                around.extend(holds.filter(|id| !trains.contains(id)));
                return Some(Jam {
                    trains,
                    at: world.tick,
                    cure: None,
                    around,
                });
            }
        }
        None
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
                self.help = found.as_ref().map(|jam| world.curing(jam));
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
