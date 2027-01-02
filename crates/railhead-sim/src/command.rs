//! What a player can do: every action is one of these, applied to the simulation.

use glam::DVec2;
use serde::{Deserialize, Serialize};

use crate::build::{Draft, REFUND, Works};
use crate::cargo::Wagon;
use crate::changeover;
use crate::crossing::Crossing;
use crate::dispatch::{is_ahead, next_station};
use crate::double::Crossover;
use crate::signal::{Post, SignalKind};
use crate::survey::{Money, POUND, Refusal, Survey};
use crate::track::{NodeId, SegmentId, Spot, StationId, TrainId};
use crate::train::{Engine, MAX_WAGONS, Stop, Train, price_of};
use crate::tunnel::Through;
use crate::world::{Event, World};

/// The length of a platform's track.
pub const PLATFORM: f64 = 150.0;
/// What a station costs besides its track.
pub const STATION_PRICE: Money = 6_000 * POUND;
/// How long a passing loop is, how far it lies beside the line, and how long it takes to get there.
pub const LOOP_LENGTH: f64 = 330.0;
pub const LOOP_ASIDE: f64 = 14.0;

/// Where a stretch of track begins or ends.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Anchor {
    /// On open ground.
    Ground(DVec2),
    /// At the end of a track, or a junction.
    Node(NodeId),
    /// Somewhere along a track, which gets a junction there.
    Track(Spot),
}

/// How the surveyor takes a piece of track through the hills.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Course {
    pub through: Through,
    /// How far over the ground the rails are to be where the piece ends on open ground, or, below
    /// zero, how far under it. The surveyor chooses where this says nothing.
    pub lift: Option<f64>,
}

/// Where a station goes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum StationSite {
    /// On open ground, its track along `heading` radians from east towards south.
    Ground { at: DVec2, heading: f64 },
    /// On track that is already there, around the spot.
    Track(Spot),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Command {
    LayTrack {
        from: Anchor,
        to: Anchor,
        /// The steepest gradient the surveyor may use.
        gradient: f64,
        /// How it gets past other track.
        crossing: Crossing,
        /// Two tracks side by side, the second on from one that is there.
        double: bool,
        course: Course,
    },
    BuildStation(StationSite),
    /// A second track beside the line, around the spot; to its left or right.
    BuildLoop {
        at: Spot,
        left: bool,
    },
    /// A second track beside the line around the spot, to its left or right: all along it to the
    /// next stations or junctions, or `reach` metres of it. If `sign` names places along the line,
    /// both tracks get signals together with it, each for its own way.
    LaySecond {
        at: Spot,
        left: bool,
        reach: Option<f64>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        sign: Vec<DVec2>,
    },
    /// A track that leads from one of two tracks to the other, which is on the left or right.
    BuildCrossover {
        at: Spot,
        left: bool,
        shape: Crossover,
    },
    /// A signal for trains that run along the segment, or against it unless `forward`; with
    /// `every`, one each that many metres along all of the line.
    PlaceSignal {
        at: Spot,
        forward: bool,
        kind: SignalKind,
        every: Option<f64>,
    },
    RemoveSignal(Post),
    Remove(SegmentId),
    BuyTrain {
        station: StationId,
        engine: Engine,
        wagons: Vec<Wagon>,
    },
    /// Gives a train another engine or other wagons: at once in a station, else in the next one it
    /// comes to. What it had is taken back at what it fetches; loads in wagons that go are lost.
    Refit {
        train: TrainId,
        engine: Engine,
        wagons: Vec<Wagon>,
    },
    SetRoute {
        train: TrainId,
        stops: Vec<Stop>,
    },
    SetRunning {
        train: TrainId,
        running: bool,
    },
    /// Sends a train that stands on the line back to the last station behind it.
    TurnBack(TrainId),
    /// Sells a train that stands in a station, or lifts one that is locked in off the line.
    SellTrain(TrainId),
}

/// What a command would build and cost, worked out without doing it.
#[derive(Clone, Debug)]
pub struct Plan {
    /// The new track.
    pub surveys: Vec<Survey>,
    pub price: Money,
    /// The railway as it would be, if the command builds.
    pub works: Option<Box<Works>>,
    /// Trains that have to go on first. The command is then an order: it builds, and is paid for, as
    /// soon as they have.
    pub clear: Vec<TrainId>,
}

/// A second track that is ordered and waits for a train that stands between its points and a platform.
#[derive(Clone, Debug)]
pub struct Order {
    /// Where on the first track, and the rest of the command.
    pub at: DVec2,
    left: bool,
    reach: Option<f64>,
    sign: Vec<DVec2>,
    /// What it would cost now, without its signals.
    pub price: Money,
}

fn check_wagons(wagons: &[Wagon]) -> Result<(), Refusal> {
    match wagons.len() {
        0 => Err(Refusal::NoWagons),
        count if count > MAX_WAGONS => Err(Refusal::TooManyWagons { most: MAX_WAGONS }),
        _ => Ok(()),
    }
}

/// What it costs to make `train` one of `engine` and `wagons`: the price of what is new, less what
/// the old that goes fetches.
pub(crate) fn refit_price(train: &Train, engine: Engine, wagons: &[Wagon]) -> Money {
    let (old, had) = train.make();
    let mut price = 0;
    if engine != old {
        price += engine.price() - old.price() * REFUND / 100;
    }
    for kind in Wagon::ALL {
        let count = |wagons: &[Wagon]| wagons.iter().filter(|wagon| **wagon == kind).count();
        let more = count(wagons) as Money - count(had) as Money;
        price += more * kind.price() * if more > 0 { 100 } else { REFUND } / 100;
    }
    price
}

impl World {
    /// Works out `command`: what it would build, or why it cannot be done.
    ///
    /// # Errors
    ///
    /// Why the command is refused.
    pub fn plan(&self, command: &Command) -> Result<Plan, Refusal> {
        if !self.outcome.is_playing() {
            return Err(Refusal::GameOver);
        }
        let plan = self.plan_freely(command)?;
        if plan.price > 0 && plan.price > self.cash {
            return Err(Refusal::TooExpensive {
                price: plan.price,
                cash: self.cash,
            });
        }
        Ok(plan)
    }

    /// Works out `command` as if there were money for it.
    ///
    /// # Errors
    ///
    /// Why the command is refused.
    pub fn survey(&self, command: &Command) -> Result<Plan, Refusal> {
        self.plan_freely(command)
    }

    /// Works out `command` whatever it costs.
    pub(crate) fn plan_freely(&self, command: &Command) -> Result<Plan, Refusal> {
        let priced = |price| Plan {
            surveys: Vec::new(),
            price,
            works: None,
            clear: Vec::new(),
        };
        let mut draft = Draft::new(self);
        match command {
            Command::LayTrack {
                from,
                to,
                gradient,
                crossing,
                double,
                course,
            } => {
                let laid = draft.track(*from, *to, *gradient, *crossing, *course)?;
                if *double {
                    draft.second_to(laid)?;
                }
            }
            Command::BuildStation(site) => draft.station(site)?,
            Command::BuildLoop { at, left } => draft.loop_beside(*at, *left)?,
            Command::LaySecond {
                at, left, reach, ..
            } => draft.second(*at, *left, *reach)?,
            Command::BuildCrossover { at, left, shape } => draft.crossover(*at, *left, *shape)?,
            Command::PlaceSignal {
                at,
                forward,
                kind,
                every,
            } => draft.signals(*at, *forward, *kind, *every)?,
            Command::RemoveSignal(post) => draft.remove_signal(*post)?,
            Command::Remove(id) => {
                if !self.network.segments.contains_key(id) {
                    return Err(Refusal::NoTrackHere);
                }
                draft.take_up(*id)?;
            }
            Command::Refit {
                train,
                engine,
                wagons,
            } => {
                let train = self.trains.get(train).ok_or(Refusal::UnknownTrain)?;
                check_wagons(wagons)?;
                return Ok(priced(refit_price(train, *engine, wagons)));
            }
            Command::BuyTrain {
                station,
                engine,
                wagons,
            } => {
                let at = self.stations.get(station).ok_or(Refusal::UnknownStation)?;
                check_wagons(wagons)?;
                let platform = self.free_platform(at).ok_or(Refusal::StationBusy)?;
                if self.is_closed_by(*station, platform, wagons.len()) {
                    return Err(Refusal::Closes);
                }
                return Ok(priced(price_of(*engine, wagons)));
            }
            Command::SetRoute { train, stops } => {
                let train = self.trains.get(train).ok_or(Refusal::UnknownTrain)?;
                self.check_route(train, stops)?;
                return Ok(priced(0));
            }
            Command::SetRunning { train, .. } => {
                self.trains.get(train).ok_or(Refusal::UnknownTrain)?;
                return Ok(priced(0));
            }
            Command::TurnBack(train) => {
                let train = self.trains.get(train).ok_or(Refusal::UnknownTrain)?;
                self.way_back(train)?;
                return Ok(priced(0));
            }
            Command::SellTrain(id) => {
                let train = self.trains.get(id).ok_or(Refusal::UnknownTrain)?;
                if train.standing_at().is_none() && !train.locked {
                    return Err(Refusal::OnTheLine);
                }
                return Ok(priced(
                    -price_of(train.engine, &train.wagons) * REFUND / 100,
                ));
            }
        }
        draft.works.network.settle();
        let clear = match changeover::plan(self, &draft.works) {
            Ok(moves) => {
                draft.works.moves = moves;
                match command {
                    Command::LaySecond { sign, .. } => {
                        changeover::locks_in(self, &draft.works, sign)
                    }
                    _ => Vec::new(),
                }
            }
            Err(blocked) if matches!(command, Command::LaySecond { .. }) => blocked,
            Err(_) => return Err(Refusal::TrainInTheWay),
        };
        Ok(Plan {
            surveys: draft.surveys,
            price: draft.price,
            works: Some(Box::new(draft.works)),
            clear,
        })
    }

    /// Keeps a second track in mind until no train is in its way.
    fn order(&mut self, command: &Command, price: Money) {
        let Command::LaySecond {
            at,
            left,
            reach,
            sign,
        } = command
        else {
            unreachable!("nothing else waits for a train");
        };
        let at = self.network.segments[&at.segment].path.at(at.along).0;
        self.orders.retain(|order| order.at.distance(at) > 1.0);
        self.orders.push(Order {
            at,
            left: *left,
            reach: *reach,
            sign: sign.clone(),
            price,
        });
    }

    /// Builds what was ordered where the trains have gone on.
    pub(crate) fn work_off(&mut self) {
        let command = |order: &Order| {
            let at = self.network.nearest(order.at, 1.0);
            at.map(|at| Command::LaySecond {
                at,
                left: order.left,
                reach: order.reach,
                sign: order.sign.clone(),
            })
        };
        // The first that waits no longer, with what comes of it.
        let due = self.orders.iter().enumerate().find_map(|(index, order)| {
            let planned = command(order).ok_or(Refusal::NoTrackHere);
            let planned = planned.and_then(|command| Ok((self.plan(&command)?, command)));
            let waits = matches!(&planned, Ok((plan, _)) if !plan.clear.is_empty());
            (!waits).then_some((index, planned))
        });
        let Some((index, planned)) = due else {
            return;
        };
        let at = self.orders.remove(index).at;
        let done = planned.and_then(|(plan, command)| self.carry_out(&command, plan));
        self.events.push(match done {
            Ok(()) => Event::Laid { at },
            Err(why) => Event::NotLaid { at, why },
        });
    }

    /// Lays a second track as planned and the signals along both, or neither.
    fn lay_signed(&mut self, plan: Plan, places: &[DVec2]) -> Result<(), Refusal> {
        let mut trial = self.clone();
        if let Some(works) = plan.works {
            trial.take_over(*works);
        }
        trial.pay(plan.price);
        let signals = trial.signals_along(places).ok_or(Refusal::NoSignals)?;
        for signal in &signals {
            trial.apply(signal)?;
        }
        *self = trial;
        Ok(())
    }

    fn pay(&mut self, price: Money) {
        self.cash -= price;
        self.books.last_mut().expect("a year is open").built += price;
    }

    /// Applies `command`.
    ///
    /// # Errors
    ///
    /// Why it is refused; the state is then unchanged.
    pub fn apply(&mut self, command: &Command) -> Result<(), Refusal> {
        let plan = self.plan(command)?;
        self.carry_out(command, plan)
    }

    /// Does what was planned for `command`.
    fn carry_out(&mut self, command: &Command, plan: Plan) -> Result<(), Refusal> {
        if !plan.clear.is_empty() {
            self.order(command, plan.price);
            return Ok(());
        }
        if let Command::LaySecond { sign, .. } = command
            && !sign.is_empty()
        {
            return self.lay_signed(plan, sign);
        }
        if let Some(works) = plan.works {
            self.take_over(*works);
        }
        match command {
            Command::BuyTrain {
                station,
                engine,
                wagons,
            } => self.add_train(*station, *engine, wagons),
            Command::Refit {
                train,
                engine,
                wagons,
            } => {
                let train = self.trains.get_mut(train).expect("checked");
                train.ordered = Some((*engine, wagons.clone()));
                if train.standing_at().is_some() {
                    train.take_order();
                }
            }
            Command::SetRoute { train: id, stops } => {
                let train = self.trains.get_mut(id).expect("checked");
                train.route = stops.clone();
                train.next = 0;
                train.asked = None;
                train.refuge = None;
                train.running = !stops.is_empty();
                if let Some(at) = train.standing_at() {
                    let here = stops.iter().position(|stop| stop.station == at);
                    train.next = here.map_or(0, |here| (here + 1) % stops.len());
                }
                // One that is under way with its first stop behind it turns at the next station.
                let train = &self.trains[id];
                let leg = *train.trail.last().expect("a train stands on track");
                let at_last = self.network.segments[&leg.segment].station;
                let first = train.route.first().map(|stop| stop.station);
                let ahead =
                    first.is_some_and(|to| at_last == Some(to) || is_ahead(&self.network, leg, to));
                if train.standing_at().is_none() && !ahead {
                    let refuge = at_last.or_else(|| next_station(&self.network, leg));
                    self.trains.get_mut(id).expect("checked").refuge = refuge;
                }
            }
            Command::SetRunning { train, running } => {
                let train = self.trains.get_mut(train).expect("checked");
                train.running = *running;
                train.asked = None;
            }
            Command::TurnBack(id) => {
                let back = self.way_back(&self.trains[id])?;
                let train = self.trains.get_mut(id).expect("checked");
                train.turn_back(&mut self.network, *id, back);
            }
            Command::SellTrain(id) => {
                let train = self.trains.remove(id).expect("checked");
                for leg in train.trail {
                    let segment = self.network.segments.get_mut(&leg.segment);
                    segment.expect("known segment").holder = None;
                }
                self.network.epoch += 1;
            }
            _ => {}
        }
        self.pay(plan.price);
        Ok(())
    }
}
