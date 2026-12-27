//! Lets scripted players of different plans play the seeds from the first to the second argument,
//! and tells which plans win where, what the money goes into and what the building tools do. The
//! third argument is how many play at once; plans named after it play alone.
use std::sync::Arc;

use railhead_sim::autoplay::{Manager, Plan, Style, Way, survey_ways};
use railhead_sim::cargo::Cargo;
use railhead_sim::replay::Session;
use railhead_sim::scenario::{Outcome, Scenario};
use railhead_sim::survey::POUND;
use railhead_sim::train::Engine;
use railhead_sim::world::{MONTH, World};

/// The figures of a game, each summed up over all games of a plan.
const FIGURES: [&str; 22] = [
    "lines",
    "trains",
    "months idle",
    "waits %",
    "fill %",
    "coal %",
    "upkeep %",
    "track k",
    "trains k",
    "bridge",
    "tunnel",
    "double",
    "signals",
    "crossing",
    "goods engine",
    "express",
    "tank",
    "wagons",
    "grown",
    "shrunk",
    "past the range",
    "bettered",
];

struct Played {
    won: bool,
    month: u64,
    figures: [f64; FIGURES.len()],
    earned: [f64; Cargo::ALL.len()],
}

fn figures(world: &World, idle: f64, bettered: usize) -> [f64; FIGURES.len()] {
    let segments = || world.network.segments.values();
    let of = |test: bool| f64::from(u8::from(test));
    let (mut out, mut waited, mut carried) = (0.0, 0.0, 0.0);
    for month in &world.months {
        out += f64::from(month.out);
        waited += f64::from(month.waited);
        carried += f64::from(month.carried);
    }
    let room: f64 = world.trains.values().map(|t| f64::from(t.fill().1)).sum();
    let sum = |of: fn(&railhead_sim::world::Year) -> i64| {
        world.books.iter().map(of).sum::<i64>() as f64 / POUND as f64 / 1000.0
    };
    let income = sum(railhead_sim::world::Year::income).max(50.0);
    let with = |engine| of(world.trains.values().any(|train| train.engine == engine));
    let wagons: f64 = world.trains.values().map(|t| t.wagons.len() as f64).sum();
    let sites = |test: &dyn Fn(f64) -> bool| {
        let customs = world.sites.iter().map(|site| site.service.custom);
        customs.filter(|custom| test(*custom)).count() as f64
    };
    let trains: i64 = world
        .trains
        .values()
        .map(|train| railhead_sim::train::price_of(train.engine, &train.wagons))
        .sum();
    let trains = trains as f64 / POUND as f64 / 1000.0;
    [
        world.stations.len() as f64 / 2.0,
        world.trains.len() as f64,
        idle,
        100.0 * waited / out.max(1.0),
        carried / world.months.len().max(1) as f64 / room.max(1.0) * 100.0,
        100.0 * sum(|year| year.steam) / income,
        100.0 * sum(|year| year.upkeep) / income,
        sum(|year| year.built) - trains,
        trains,
        of(segments().any(|segment| !segment.bridges.is_empty())),
        of(segments().any(|segment| !segment.tunnels.is_empty())),
        of(segments().any(|segment| segment.running.is_some())),
        of(world.network.signals().next().is_some()),
        of(!world.network.diamonds.is_empty()),
        with(Engine::Goods),
        with(Engine::Express),
        with(Engine::Tank),
        wagons / world.trains.len().max(1) as f64,
        sites(&|custom| custom > 1.1),
        sites(&|custom| custom < 0.95),
        of(world.stations.values().any(|station| {
            let range = world.land.range();
            range.is_some_and(|range| range.place(station.at).1 > 0.0)
        })),
        bettered as f64,
    ]
}

/// The lines there are on a map in the styles of a plan. Surveying them takes most of a game's time,
/// so they are kept in `target/surveys`, by seed and style: clear the directory after changing the
/// prices and rules of building, or the maps.
fn ways(session: &Session, plan: &Plan) -> Arc<Vec<Way>> {
    let mut ways = Vec::new();
    for (index, style) in plan.styles.iter().enumerate() {
        for mut way in known_ways(session, style) {
            way.style = index;
            ways.push(way);
        }
    }
    Arc::new(ways)
}

fn known_ways(session: &Session, style: &Style) -> Vec<Way> {
    let name = format!("target/surveys/{}-{}.json", session.world.seed, style.name);
    if let Some(ways) = std::fs::read(&name)
        .ok()
        .and_then(|text| serde_json::from_slice(&text).ok())
    {
        return ways;
    }
    let ways = survey_ways(session, std::slice::from_ref(style));
    std::fs::create_dir_all("target/surveys").expect("target can be written");
    // Another worker may write the same one.
    let fresh = format!("{name}.{:?}", std::thread::current().id());
    std::fs::write(&fresh, serde_json::to_vec(&ways).expect("plain data")).expect("written");
    std::fs::rename(fresh, name).expect("renamed");
    ways
}

fn play(seed: u64, plan: Plan) -> Played {
    let mut session = Session::new(seed, Scenario::FIRST_PAYING_LINE);
    let mut manager = Manager::with(plan);
    manager.ways = Some(ways(&session, &plan));
    let mut idle = 0.0;
    while session.world.outcome == Outcome::Open {
        if session.world.tick.is_multiple_of(200) {
            manager.manage(&mut session);
        }
        session.world.tick();
        if session.world.tick.is_multiple_of(MONTH) && session.world.cash > 60_000 * POUND {
            idle += 1.0;
        }
    }
    let world = &session.world;
    Played {
        won: world.outcome == Outcome::Won,
        month: world.tick / MONTH,
        figures: figures(world, idle, manager.bettered()),
        earned: Cargo::ALL.map(|cargo| {
            let all = world.books.iter().map(|year| year.earned[cargo.index()]);
            all.sum::<i64>() as f64 / POUND as f64 / 1000.0
        }),
    }
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let number = |index: usize, missing: u64| {
        let text = arguments.get(index);
        text.map_or(missing, |text| text.parse().expect("a number"))
    };
    let (first, last, threads) = (number(0, 1), number(1, 40), number(2, 4));
    let named = |plan: &Plan| arguments.len() < 4 || arguments[3..].iter().any(|n| n == plan.name);
    let plans: Vec<Plan> = Plan::ALL.into_iter().filter(named).collect();
    // One plan after the other, so that no two workers survey the same map at once.
    let games: Vec<(u64, usize)> = (0..plans.len())
        .flat_map(|plan| (first..=last).map(move |seed| (seed, plan)))
        .collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut played: Vec<((u64, usize), Played)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut played = Vec::new();
                    loop {
                        let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(game) = games.get(index) else {
                            return played;
                        };
                        played.push((*game, play(game.0, plans[game.1])));
                    }
                })
            })
            .collect();
        let played = workers
            .into_iter()
            .map(|worker| worker.join().expect("played"));
        played.flatten().collect()
    });
    played.sort_by_key(|(game, _)| *game);
    let mut soonest = vec![0.0; plans.len()];
    let mut hopeless = 0;
    println!(
        "the month each plan won in, by seed: {}",
        plans.iter().map(|p| p.name).collect::<Vec<_>>().join(" ")
    );
    for games in played.chunks(plans.len()) {
        let months: Vec<String> = games
            .iter()
            .map(|(_, p)| {
                if p.won {
                    format!("{:3}", p.month)
                } else {
                    "  -".into()
                }
            })
            .collect();
        println!("{:4}: {}", games[0].0.0, months.join(" "));
        let won = games.iter().filter(|(_, p)| p.won).map(|(_, p)| p.month);
        match won.min() {
            Some(best) => {
                let first: Vec<usize> = (0..games.len())
                    .filter(|plan| games[*plan].1.won && games[*plan].1.month == best)
                    .collect();
                for plan in &first {
                    soonest[*plan] += 1.0 / first.len() as f64;
                }
            }
            None => hopeless += 1,
        }
    }
    let count = played.len() / plans.len();
    println!("\n{count} seeds, {hopeless} won by no plan");
    for (index, plan) in plans.iter().enumerate() {
        let of: Vec<&Played> = played
            .iter()
            .filter(|((_, p), _)| *p == index)
            .map(|(_, p)| p)
            .collect();
        let mut months: Vec<u64> = of.iter().filter(|p| p.won).map(|p| p.month).collect();
        months.sort_unstable();
        let mean = |of_one: &dyn Fn(&Played) -> f64| {
            of.iter().map(|p| of_one(p)).sum::<f64>() / count as f64
        };
        let figures: Vec<String> = FIGURES
            .iter()
            .enumerate()
            .map(|(i, name)| format!("{name} {:.2}", mean(&|p| p.figures[i])))
            .collect();
        let earned: Vec<String> = Cargo::ALL
            .iter()
            .map(|cargo| format!("{} {:.0}", cargo.name(), mean(&|p| p.earned[cargo.index()])))
            .collect();
        println!(
            "{:9} won {:3}, median month {:?}, soonest on {:.1}\n          {}\n          earned k: {}",
            plan.name,
            months.len(),
            months.get(months.len() / 2),
            soonest[index],
            figures.join(", "),
            earned.join(", ")
        );
    }
}
