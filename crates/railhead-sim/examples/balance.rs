//! Lets the scripted player play the scenario on the seeds from the first to the second argument
//! and prints a line for each, and what they add up to. The third argument is how many play at
//! once, the fourth another target in thousands of pounds; `single` after it forbids double track.
use railhead_sim::autoplay::{Manager, Plan};
use railhead_sim::cargo::Cargo;
use railhead_sim::charter::{Charter, DIVIDEND};
use railhead_sim::replay::Session;
use railhead_sim::scenario::{Outcome, Scenario};
use railhead_sim::survey::POUND;
use railhead_sim::world::MONTH;

struct Played {
    outcome: Outcome,
    month: u64,
    bridges: usize,
    tunnels: usize,
    doubled: usize,
    signals: usize,
    line: String,
}

fn play(seed: u64, scenario: Scenario, single: bool) -> Played {
    let mut session = Session::new(seed, scenario);
    let mut manager = Manager::default();
    if single {
        let plan = Plan::ALL.into_iter().find(|plan| plan.name == "single");
        manager.plan = plan.expect("one lays no second track");
    }
    while session.world.outcome == Outcome::Open {
        if session.world.tick.is_multiple_of(200) {
            manager.manage(&mut session);
        }
        session.world.tick();
    }
    let world = &session.world;
    let bridges: Vec<_> = world.network.segments.values().collect();
    let bridges = bridges.iter().flat_map(|segment| &segment.bridges);
    let (count, length) =
        bridges.fold((0, 0.0), |sum, bridge| (sum.0 + 1, sum.1 + bridge.length()));
    let tunnels = world.network.segments.values().flat_map(|s| &s.tunnels);
    let (bores, bored) = tunnels.fold((0, 0.0), |sum, tunnel| (sum.0 + 1, sum.1 + tunnel.length()));
    let mut earned = Cargo::ALL.map(|cargo| {
        let sum: i64 = world.books.iter().map(|y| y.earned[cargo.index()]).sum();
        (sum / POUND / 1000, cargo.name())
    });
    earned.sort_unstable_by_key(|(sum, _)| -sum);
    let earned: Vec<String> = earned
        .iter()
        .filter(|(sum, _)| *sum > 0)
        .map(|(sum, name)| format!("{name} {sum}k"))
        .collect();
    let month = world.tick / MONTH;
    let doubled = |segment: &&railhead_sim::track::Segment| segment.running == Some(true);
    let doubled = world.network.segments.values().filter(doubled).count();
    let signals = world.network.signals().count();
    let line = format!(
        "seed {seed:4}: {:?} in month {month} with £{}k, {} stations, {} trains, {count} bridges of {length:.0} m, {bores} tunnels of {bored:.0} m, {signals} signals; {}",
        world.outcome,
        world.profit() / POUND / 1000,
        world.stations.len(),
        world.trains.len(),
        earned.join(", ")
    );
    Played {
        outcome: world.outcome,
        month,
        bridges: count,
        tunnels: bores,
        doubled,
        signals,
        line,
    }
}

fn main() {
    let mut numbers = std::env::args().skip(1);
    let mut number = |missing: u64| {
        numbers
            .next()
            .map_or(missing, |text| text.parse().expect("a seed is a number"))
    };
    let (first, last) = (number(1), number(40));
    let threads = number(3);
    let mut scenario = Scenario::FIRST_PAYING_LINE;
    let profit = number((DIVIDEND / POUND / 1000) as u64) as i64 * 1000 * POUND;
    scenario.charter = Charter::Dividend { profit };
    let single = numbers.next().is_some();
    let mut played = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|worker| {
                scope.spawn(move || {
                    (first..=last)
                        .filter(|seed| seed % threads == worker)
                        .map(|seed| (seed, play(seed, scenario, single)))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        let played = workers
            .into_iter()
            .map(|worker| worker.join().expect("played"));
        played.flatten().collect::<Vec<_>>()
    });
    played.sort_by_key(|(seed, _)| *seed);
    for (_, played) in &played {
        println!("{}", played.line);
    }
    let mut months: Vec<u64> = played
        .iter()
        .filter(|(_, played)| played.outcome == Outcome::Won)
        .map(|(_, played)| played.month)
        .collect();
    months.sort_unstable();
    let count = |test: fn(&Played) -> bool| played.iter().filter(|(_, p)| test(p)).count();
    println!(
        "{} seeds: {} won, months {months:?}; {} with a bridge, {} with a tunnel, {} with double track, {} with signals",
        played.len(),
        months.len(),
        count(|p| p.bridges > 0),
        count(|p| p.tunnels > 0),
        count(|p| p.doubled > 0),
        count(|p| p.signals > 0)
    );
}
