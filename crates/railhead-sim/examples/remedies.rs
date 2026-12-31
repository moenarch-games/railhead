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
//!
//! In the end it tells of each remedy what was said and what came, how often that lay between the least
//! and the most the surveyor named for a company that builds on, and how far these lie apart; what
//! came where it said "steady", "it varies" or "a gamble"; and what a line is worth to those who do
//! as the surveyor says and to those who have one answer to every line.
mod surveys;

use railhead_sim::autoplay::{Manager, Plan, Remedy, Trust, add_train};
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

/// What came of one remedy for one line, in thousands of pounds.
#[derive(Clone, Copy)]
struct Tried {
    remedy: Remedy,
    /// The mean month, as it was said and as it was.
    said: f64,
    came: f64,
    /// The least and the most it was said to be if the company builds on, and the word for that.
    builds: [f64; 2],
    trust: Trust,
    /// Track and trains.
    price: f64,
    is_jammed: bool,
}

impl Tried {
    /// What is left after so many months of a mean month like this.
    fn worth(&self, monthly: f64, after: u64) -> f64 {
        monthly * after as f64 - self.price
    }

    /// Whether it came as was said.
    fn holds(&self) -> bool {
        let [least, most] = self.builds;
        (least..=most).contains(&self.came)
    }
}

fn mean(list: &[f64]) -> f64 {
    list.iter().sum::<f64>() / list.len().max(1) as f64
}

/// Every line of one game, and what came of what could be done about it.
fn play(seed: u64, until: u64, meanwhile: Meanwhile) -> Vec<Vec<Tried>> {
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
    let lines: Vec<_> = manager.served().collect();
    let Some((stops, ..)) = lines.first() else {
        return Vec::new();
    };
    let nothing = (Vec::new(), *stops);
    let leave = run_on(session.clone(), manager.clone(), None, &nothing, meanwhile);
    let leave = leave.expect("nothing is laid");
    let mut all = Vec::new();
    for (index, (stops, cargo, _)) in lines.iter().enumerate() {
        let trains = manager.trains().nth(index).unwrap_or_default().to_vec();
        if trains.is_empty() {
            continue;
        }
        let [from, to] = stops.map(|stop| stop.station);
        let mut line = Vec::new();
        for remedy in Remedy::ALL {
            let head = format!("{seed} {index} {cargo:?} {} {remedy:?}", trains.len());
            let way = match session.world.remedy(from, to, remedy) {
                Ok(way) => way,
                Err(Refusal::NothingGained) => {
                    println!("{head} no-gain");
                    continue;
                }
                Err(why) => {
                    println!("{head} no-way ({why})");
                    continue;
                }
            };
            let gain = way.gain.as_ref().expect("a remedy has a gain");
            let on = (trains.clone(), *stops);
            let ran = run_on(session.clone(), manager.clone(), Some(&way), &on, meanwhile);
            let Some(ran) = ran else {
                println!("{head} not-laid");
                continue;
            };
            let both = ran.months.iter().zip(&leave.months);
            let apart: Vec<f64> = both.map(|(with, without)| with - without).collect();
            let part = |from: usize, to: usize| {
                let [from, to] = [from, to].map(|month| month.min(apart.len()));
                mean(&apart[from..to])
            };
            let more = gain.more.as_ref().expect("it was tried");
            let tried = Tried {
                remedy,
                builds: more.builds.map(thousands),
                trust: more.trust(),
                said: thousands(gain.monthly()),
                came: mean(&apart),
                price: thousands(way.price + gain.trains),
                is_jammed: ran.jams > 0,
            };
            println!(
                "{head} said {:.2} came {:.2} parts {:.2} {:.2} {:.2} price {:.0} trains {:.0} fleet {}>{} {:?} x{} loops {} double {} reckoned {:.1} jams {} full {} least {:.2} most {:.2} builds {:.2} {:.2} {:?} {:?} repaid {:.0}",
                tried.said,
                tried.came,
                part(0, 6),
                part(6, 18),
                part(18, usize::MAX),
                thousands(way.price),
                thousands(gain.trains),
                gain.now.trains,
                gain.then.trains,
                gain.then.engine,
                gain.then.wagons.len(),
                gain.loops,
                gain.is_double,
                thousands(gain.then.monthly - gain.now.monthly),
                ran.jams,
                ran.full,
                thousands(more.least),
                thousands(more.most),
                tried.builds[0],
                tried.builds[1],
                tried.trust,
                more.hinge,
                gain.months(way.price).unwrap_or(-1.0),
            );
            line.push(tried);
        }
        all.push(line);
    }
    all
}

/// What was said against what came, and what each way to choose is worth.
fn sum_up(lines: &[Vec<Tried>], after: u64) {
    println!("\n{} lines; thousands of pounds a month", lines.len());
    println!("remedy   found  said   came  off by  locked  best on");
    let came = |tried: &Tried| tried.worth(tried.came, after);
    let best = |line: &[Tried], worth: &dyn Fn(&Tried) -> f64| {
        let good = line.iter().copied().filter(|tried| worth(tried) > 0.0);
        good.max_by(|a, b| worth(a).total_cmp(&worth(b)))
    };
    let of = |remedy: Remedy| {
        let all = lines.iter().flatten();
        all.filter(move |tried| tried.remedy == remedy)
    };
    for remedy in Remedy::ALL {
        let list = |what: &dyn Fn(&Tried) -> f64| mean(&of(remedy).map(what).collect::<Vec<_>>());
        let is_best = |line: &&Vec<Tried>| best(line, &came).is_some_and(|t| t.remedy == remedy);
        println!(
            "{:8} {:5} {:5.2}  {:5.2}   {:5.2}  {:6}  {:7}",
            remedy.name(),
            of(remedy).count(),
            list(&|tried| tried.said),
            list(&|tried| tried.came),
            list(&|tried| (tried.came - tried.said).abs()),
            of(remedy).filter(|tried| tried.is_jammed).count(),
            lines.iter().filter(is_best).count(),
        );
    }
    println!("remedy   held     below  above  apart  came less said: tenth, half, ninetieth");
    for remedy in Remedy::ALL {
        let list: Vec<&Tried> = of(remedy).collect();
        let count = |is: &dyn Fn(&Tried) -> bool| list.iter().filter(|tried| is(tried)).count();
        let mut off: Vec<f64> = list.iter().map(|tried| tried.came - tried.said).collect();
        off.sort_by(f64::total_cmp);
        let part = |tenths: usize| off.get(off.len() * tenths / 10).copied().unwrap_or(0.0);
        let apart: Vec<f64> = list.iter().map(|t| t.builds[1] - t.builds[0]).collect();
        println!(
            "{:8} {:3} of {:3}  {:4}  {:4}  {:5.2}  {:5.2} {:5.2} {:5.2}",
            remedy.name(),
            count(&Tried::holds),
            list.len(),
            count(&|tried| tried.came < tried.builds[0]),
            count(&|tried| tried.came > tried.builds[1]),
            mean(&apart),
            part(1),
            part(5),
            part(9),
        );
    }
    for trust in [Trust::Close, Trust::Rough, Trust::Loose] {
        let list: Vec<&Tried> = lines
            .iter()
            .flatten()
            .filter(|t| t.trust == trust)
            .collect();
        let above = |share: f64| list.iter().filter(|t| t.came > share * t.said).count();
        println!(
            "{trust:?}: {} times; more than half of what was said came {} times, something {} times",
            list.len(),
            above(0.5),
            above(0.0),
        );
    }
    let left = |line: &&Vec<Tried>| best(line, &came).is_none();
    println!("best left alone: {}", lines.iter().filter(left).count());
    println!("\nthousands of pounds a line is worth more after {after} months to who ...");
    let each = |of: &dyn Fn(&Vec<Tried>) -> f64| mean(&lines.iter().map(of).collect::<Vec<_>>());
    let asks = |line: &Vec<Tried>| {
        let said = |tried: &Tried| tried.worth(tried.said, after);
        best(line, &said).map_or(0.0, |tried| came(&tried))
    };
    println!("  does what the surveyor says: {:.1}", each(&asks));
    let knows = |line: &Vec<Tried>| best(line, &came).map_or(0.0, |tried| came(&tried));
    println!("  knew what would come: {:.1}", each(&knows));
    for remedy in Remedy::ALL {
        let always = |line: &Vec<Tried>| {
            let tried = line.iter().find(|tried| tried.remedy == remedy);
            tried.map_or(0.0, came)
        };
        println!("  always takes {}: {:.1}", remedy.name(), each(&always));
    }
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
    let lines: Vec<Vec<Tried>> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut lines = Vec::new();
                    loop {
                        let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if seed > last {
                            return lines;
                        }
                        lines.extend(play(seed, until, meanwhile));
                    }
                })
            })
            .collect();
        let done = workers.into_iter();
        done.flat_map(|worker| worker.join().expect("a game went wrong"))
            .collect()
    });
    sum_up(&lines, meanwhile.after);
}
