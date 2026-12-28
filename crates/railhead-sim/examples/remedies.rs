//! Asks what would be the best thing to do to each line that is there: the scripted player plays the
//! seeds from the first to the second argument up to a month, the fourth; then every line is bettered
//! in every way there is, one game for each, and what the company has more after thirty months than if
//! the line had been left alone is told, with what was reckoned, the price and the trains bought (and
//! an exclamation mark for each time trains locked each other in). The third argument is how many
//! play at once. What is told first comes from trains that ran.
mod surveys;

use railhead_sim::autoplay::{Manager, Plan, Remedy};
use railhead_sim::replay::Session;
use railhead_sim::scenario::Scenario;
use railhead_sim::survey::POUND;
use railhead_sim::world::{Event, MONTH};

const AFTER: u64 = 30;
/// How many trains more than there are a line may get.
const MORE: usize = 4;
const LOAN: i64 = 2_000_000 * POUND;

/// What the company has after so many months if it only runs its trains, in thousands of pounds, and
/// how often its trains locked each other in.
fn run_on(mut session: Session, mut manager: Manager) -> (f64, usize) {
    let mut jams = 0;
    manager.plan.builds = false;
    let end = session.world.tick + AFTER * MONTH;
    while session.world.tick < end && session.world.outcome.is_playing() {
        if session.world.tick.is_multiple_of(200) {
            manager.manage(&mut session);
        }
        session.world.tick();
        for event in session.world.take_events() {
            jams += usize::from(matches!(event, Event::Locked { .. }));
        }
    }
    (session.world.cash as f64 / POUND as f64 / 1000.0, jams)
}

fn play(seed: u64, until: u64) -> Vec<String> {
    let mut session = Session::new(seed, Scenario::FIRST_PAYING_LINE);
    session.world.scenario.years = 20;
    let leaves = Plan::ALL.into_iter().find(|plan| plan.mends.is_empty());
    let mut manager = Manager::with(leaves.expect("one does nothing about its lines"));
    manager.ways = Some(surveys::ways(&session, &Plan::ALLROUND));
    while session.world.tick < until * MONTH && session.world.outcome.is_playing() {
        if session.world.tick.is_multiple_of(200) {
            manager.manage(&mut session);
        }
        session.world.tick();
    }
    manager.plan = Plan::ALLROUND;
    session.world.cash += LOAN;
    let counts: Vec<usize> = manager.trains().map(<[_]>::len).collect();
    for (line, trains) in counts.into_iter().enumerate() {
        manager.grant(line, trains);
    }
    let (leave, _) = run_on(session.clone(), manager.clone());
    let mut told = Vec::new();
    let served: Vec<_> = manager.served().collect();
    for (index, (_, cargo, most)) in served.iter().enumerate() {
        let trains = manager.trains().nth(index).map_or(0, <[_]>::len);
        let ways = [None].into_iter().chain(Remedy::ALL.map(Some));
        let gains = ways.map(|what| {
            let (mut session, mut manager) = (session.clone(), manager.clone());
            let before = session.world.cash;
            let mut reckoned = 0.0;
            if let Some(what) = what {
                let months = AFTER as f64;
                let Some(worth) = manager.better_by(&mut session, index, what, months) else {
                    return "     - (    -    -  )".into();
                };
                reckoned = worth / 1000.0;
            }
            let price = (before - session.world.cash) as f64 / POUND as f64 / 1000.0;
            // As many trains as serve it best.
            let tried = (0..=MORE).map(|more| {
                let mut manager = manager.clone();
                manager.grant(index, trains + more);
                let (cash, jams) = run_on(session.clone(), manager);
                (cash - leave, more, jams)
            });
            let (gain, more, jams) = tried
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .expect("some were tried");
            format!(
                "{gain:6.0} ({reckoned:5.0} {price:4.0} {more:+}{})",
                "!".repeat(jams)
            )
        });
        let gains: Vec<String> = gains.collect();
        let stops = served[index].0;
        let course = session.world.course(stops[0].station, stops[1].station);
        let (steep, back) = course.map_or((0.0, 0.0), |c| {
            (
                c.steepest(134.0) * 100.0,
                c.reversed().steepest(134.0) * 100.0,
            )
        });
        let wagons = manager
            .trains()
            .nth(index)
            .and_then(|t| t.first())
            .map_or(0, |id| session.world.trains[id].wagons.len());
        told.push(format!(
            "{seed} {index} {cargo:?} {trains}/{most} x{wagons} {steep:.1}% back {back:.1}% {}",
            gains.join(" ")
        ));
    }
    told
}

fn main() {
    let arguments: Vec<u64> = std::env::args()
        .skip(1)
        .map(|text| text.parse().expect("a number"))
        .collect();
    let number = |index: usize, missing: u64| arguments.get(index).copied().unwrap_or(missing);
    let (first, last, threads, until) = (number(0, 1), number(1, 20), number(2, 4), number(3, 24));
    println!(
        "seed line cargo trains: thousands of pounds more after {AFTER} months than left alone (reckoned, price, trains) with {:?}",
        Remedy::ALL
    );
    let next = std::sync::atomic::AtomicU64::new(first);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if seed > last {
                        return;
                    }
                    println!("{}", play(seed, until).join("\n"));
                }
            });
        }
    });
}
