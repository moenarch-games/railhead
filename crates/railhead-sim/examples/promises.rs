//! Holds what the surveyor promises for each remedy against what then comes: the scripted player that
//! never betters a line plays the seeds from the first to the second argument up to a month, the
//! fourth; then each line is bettered as the surveyor says, one game for each remedy, the trains it
//! names are bought as soon as a platform is free, and the company runs on for so many months, the
//! fifth. The third argument is how many play at once. What a remedy brings is what the company earns
//! more than if the line had been left alone.
//!
//! The surveyor tries a remedy in the same simulation, so what it says comes true if nothing else
//! happens. The sixth argument has the player think it over for so many ticks before it is done, and
//! with a seventh the company builds other lines meanwhile, as one does.
mod surveys;

use railhead_sim::autoplay::{Manager, Plan, Remedy, add_train};
use railhead_sim::command::Command;
use railhead_sim::replay::Session;
use railhead_sim::scenario::Scenario;
use railhead_sim::survey::{Money, POUND, Refusal};
use railhead_sim::surveyor::Proposal;
use railhead_sim::track::TrainId;
use railhead_sim::train::Stop;
use railhead_sim::world::{Event, MONTH};

const LOAN: Money = 2_000_000 * POUND;
/// How many ticks the player reads what the surveyor says before it is done, unless told otherwise.
const READS: u64 = 150;

/// What else happens while a remedy shows what it is worth.
#[derive(Clone, Copy)]
struct Meanwhile {
    /// After how many ticks it is done, and for how many months the company runs on.
    reads: u64,
    after: u64,
    builds: bool,
}

/// The operating profit of each month, in thousands of pounds, how often trains locked, and the month
/// by which all trains were bought.
struct Ran {
    months: Vec<f64>,
    jams: usize,
    full: u64,
}

fn thousands(money: Money) -> f64 {
    money as f64 / POUND as f64 / 1000.0
}

/// Runs the company on, and first does what `way` says if there is one.
fn run_on(
    mut session: Session,
    mut manager: Manager,
    way: Option<&Proposal>,
    line: &(Vec<TrainId>, [Stop; 2]),
    Meanwhile {
        reads,
        after,
        builds,
    }: Meanwhile,
) -> Option<Ran> {
    manager.plan.builds = builds;
    let mut missing = 0;
    let (trains, stops) = line;
    let begun = session.world.tick;
    let mut profit = session.world.profit();
    if let Some(way) = way {
        while session.world.tick < begun + reads {
            if session.world.tick.is_multiple_of(200) {
                manager.manage(&mut session);
            }
            session.world.tick();
        }
        way.lay(&mut session).ok()?;
        let fleet = &way.gain.as_ref()?.then;
        for train in trains {
            let (engine, wagons) = session.world.trains[train].make();
            if (engine, wagons) != (fleet.engine, fleet.wagons.as_slice()) {
                let refit = Command::Refit {
                    train: *train,
                    engine: fleet.engine,
                    wagons: fleet.wagons.clone(),
                };
                let _ = session.apply(refit);
            }
        }
        missing = fleet.trains.saturating_sub(trains.len());
    }
    let mut ran = Ran {
        months: Vec::new(),
        jams: 0,
        full: 0,
    };
    while session.world.tick < begun + after * MONTH && session.world.outcome.is_playing() {
        if session.world.tick.is_multiple_of(200) {
            manager.manage(&mut session);
            if missing > 0 && session.world.orders.is_empty() {
                let fleet = &way.expect("trains are bought for it").gain.as_ref()?.then;
                let mut stops = stops.to_vec();
                stops.rotate_left(missing % 2);
                if add_train(&mut session, fleet.engine, &fleet.wagons, &stops).is_ok() {
                    missing -= 1;
                    ran.full = (session.world.tick - begun) / MONTH;
                }
            }
        }
        session.world.tick();
        for event in session.world.take_events() {
            ran.jams += usize::from(matches!(event, Event::Locked { .. }));
        }
        if session.world.tick.is_multiple_of(MONTH) {
            let now = session.world.profit();
            ran.months.push(thousands(now - profit));
            profit = now;
        }
    }
    Some(ran)
}

fn mean(list: &[f64]) -> f64 {
    list.iter().sum::<f64>() / list.len().max(1) as f64
}

fn play(seed: u64, until: u64, meanwhile: Meanwhile) -> Vec<String> {
    let mut session = Session::new(seed, Scenario::FIRST_PAYING_LINE);
    session.world.scenario.years = 20;
    let leaves = Plan::ALL.into_iter().find(|plan| plan.name == "leaves");
    let mut manager = Manager::with(leaves.expect("one does nothing about its lines"));
    manager.ways = Some(surveys::ways(&session, &Plan::ALLROUND));
    while session.world.tick < until * MONTH && session.world.outcome.is_playing() {
        if session.world.tick.is_multiple_of(200) {
            manager.manage(&mut session);
        }
        session.world.tick();
    }
    session.world.cash += LOAN;
    let counts: Vec<usize> = manager.trains().map(<[_]>::len).collect();
    for (line, trains) in counts.iter().enumerate() {
        manager.grant(line, *trains);
    }
    let mut told = Vec::new();
    let lines: Vec<_> = manager.served().collect();
    let Some(leave) = run_on(
        session.clone(),
        manager.clone(),
        None,
        &(
            Vec::new(),
            lines.first().map_or(
                [Stop {
                    station: railhead_sim::track::StationId(0),
                    full_load: false,
                }; 2],
                |l| l.0,
            ),
        ),
        meanwhile,
    ) else {
        return told;
    };
    for (index, (stops, cargo, _)) in lines.iter().enumerate() {
        let trains = manager.trains().nth(index).unwrap_or_default().to_vec();
        if trains.is_empty() {
            continue;
        }
        let world = &session.world;
        let earns = |id: &TrainId| {
            let months = &world.trains[id].months;
            let last = &months[..months.len().min(6)];
            let net: Money = last.iter().map(|m| m.earned - m.spent).sum();
            thousands(net) / last.len().max(1) as f64
        };
        let now: f64 = trains.iter().map(earns).sum();
        let [from, to] = stops.map(|stop| stop.station);
        for remedy in Remedy::ALL {
            let begun = std::time::Instant::now();
            let found = world.remedy(from, to, remedy);
            let took = begun.elapsed().as_secs_f64();
            let head = format!("{seed} {index} {cargo:?} {} {remedy:?}", trains.len());
            let way = match found {
                Ok(way) => way,
                Err(Refusal::NothingGained) => {
                    told.push(format!("{head} no-gain took {took:.2} now {now:.1}"));
                    continue;
                }
                Err(why) => {
                    told.push(format!("{head} no-way ({why}) now {now:.1}"));
                    continue;
                }
            };
            let gain = way.gain.as_ref().expect("a remedy has a gain");
            let begun = std::time::Instant::now();
            let ran = run_on(
                session.clone(),
                manager.clone(),
                Some(&way),
                &(trains.clone(), *stops),
                meanwhile,
            );
            let ran_for = begun.elapsed().as_secs_f64();
            let Some(ran) = ran else {
                told.push(format!("{head} not-laid now {now:.1}"));
                continue;
            };
            let more: Vec<f64> = ran
                .months
                .iter()
                .zip(&leave.months)
                .map(|(a, b)| a - b)
                .collect();
            let part =
                |from: usize, to: usize| mean(&more[from.min(more.len())..to.min(more.len())]);
            told.push(format!(
                "{head} said {:.2} came {:.2} parts {:.2} {:.2} {:.2} price {:.0} trains {:.0} fleet {}>{} {:?} x{} loops {} double {} now {now:.1} reckoned {:.1} jams {} full {} took {took:.2} ran {ran_for:.2} least {:.2} most {:.2} repaid {:.0}",
                thousands(gain.monthly()),
                mean(&more),
                part(0, 6),
                part(6, 18),
                part(18, meanwhile.after as usize),
                thousands(way.price),
                thousands(gain.trains),
                gain.now.trains,
                gain.then.trains,
                gain.then.engine,
                gain.then.wagons.len(),
                gain.loops,
                gain.is_double,
                thousands(gain.now.monthly),
                ran.jams,
                ran.full,
                thousands(gain.more.as_ref().map_or(0, |more| more.least)),
                thousands(gain.more.as_ref().map_or(0, |more| more.most)),
                gain.months(way.price).unwrap_or(-1.0),
            ));
        }
    }
    told
}

fn main() {
    let arguments: Vec<u64> = std::env::args()
        .skip(1)
        .map(|text| text.parse().expect("a number"))
        .collect();
    let number = |index: usize, missing: u64| arguments.get(index).copied().unwrap_or(missing);
    let (first, last, threads) = (number(0, 1), number(1, 20), number(2, 4));
    let until = number(3, 24);
    let meanwhile = Meanwhile {
        after: number(4, 30),
        reads: number(5, READS),
        builds: arguments.len() > 6,
    };
    let next = std::sync::atomic::AtomicU64::new(first);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if seed > last {
                        return;
                    }
                    println!("{}", play(seed, until, meanwhile).join("\n"));
                }
            });
        }
    });
}
