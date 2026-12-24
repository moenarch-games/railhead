//! Lets the scripted player play the scenario on the seeds from the first to the second argument
//! and prints a line for each, and what they add up to.
use railhead_sim::autoplay::Manager;
use railhead_sim::cargo::Cargo;
use railhead_sim::replay::Session;
use railhead_sim::scenario::{Outcome, Scenario};
use railhead_sim::survey::POUND;
use railhead_sim::world::MONTH;

fn play(seed: u64) -> (Outcome, u64, usize, String) {
    let mut session = Session::new(seed, Scenario::FIRST_PAYING_LINE);
    let mut manager = Manager::default();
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
    let line = format!(
        "seed {seed:4}: {:?} in month {month}, {} stations, {} trains, {count} bridges of {length:.0} m; {}",
        world.outcome,
        world.stations.len(),
        world.trains.len(),
        earned.join(", ")
    );
    (world.outcome, month, count, line)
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
    let mut played = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|worker| {
                scope.spawn(move || {
                    (first..=last)
                        .filter(|seed| seed % threads == worker)
                        .map(|seed| (seed, play(seed)))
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
    for (_, (.., line)) in &played {
        println!("{line}");
    }
    let mut months: Vec<u64> = played
        .iter()
        .filter(|(_, played)| played.0 == Outcome::Won)
        .map(|(_, played)| played.1)
        .collect();
    months.sort_unstable();
    let bridged = played.iter().filter(|(_, played)| played.2 > 0).count();
    println!(
        "{} seeds: {} won, months {months:?}; {bridged} with a bridge",
        played.len(),
        months.len()
    );
}
