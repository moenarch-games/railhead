//! Lets a scripted player for each charter play the seeds from the first to the second argument, and
//! tells when its railway would have met each of the others, too: whether the charters ask for
//! different railways, and whether one is easier than the others. The third argument is how many play
//! at once; `told` after it tells of every game, and a plan's name has the player follow that one.
//! Every charter that could be drawn on a map is played, whether or not it is offered.
mod surveys;

use railhead_sim::autoplay::{Manager, Plan};
use railhead_sim::charter::{Charter, Kind, Tally};
use railhead_sim::replay::Session;
use railhead_sim::scenario::Scenario;
use railhead_sim::survey::POUND;
use railhead_sim::train::Engine;
use railhead_sim::tunnel::Tunnel;
use railhead_sim::world::{Event, MONTH, World};

/// What tells one railway from another, at the end of the years.
const FIGURES: [&str; 12] = [
    "lines",
    "trains",
    "wagons a train",
    "goods engines",
    "expresses",
    "with a tunnel %",
    "m bored",
    "with double track %",
    "steepest %",
    "places grown by half",
    "track k",
    "profit k",
];

fn figures(world: &World) -> [f64; FIGURES.len()] {
    let segments = || world.network.segments.values();
    let trains = world.trains.len().max(1) as f64;
    let with = |engine| world.trains.values().filter(|t| t.engine == engine).count() as f64;
    let wagons: usize = world.trains.values().map(|train| train.wagons.len()).sum();
    let bored: f64 = segments()
        .flat_map(|s| &s.tunnels)
        .map(Tunnel::length)
        .sum();
    let percent = |test: bool| if test { 100.0 } else { 0.0 };
    let steepest = segments().map(|s| s.profile.steepest()).fold(0.0, f64::max);
    let grown = world.sites.iter().filter(|site| site.service.custom >= 1.5);
    let track: i64 = segments().map(|segment| segment.price).sum();
    let thousands = |money: i64| (money / POUND) as f64 / 1000.0;
    [
        world.stations.len() as f64 / 2.0,
        world.trains.len() as f64,
        wagons as f64 / trains,
        with(Engine::Goods),
        with(Engine::Express),
        percent(bored > 0.0),
        bored,
        percent(segments().any(|segment| segment.running.is_some())),
        steepest * 100.0,
        grown.count() as f64,
        thousands(track),
        thousands(world.profit()),
    ]
}

/// One player's game: the month in which it met each charter, and how far it got with each.
struct Played {
    met: Vec<Option<u64>>,
    done: Vec<f64>,
    figures: [f64; FIGURES.len()],
    lines: String,
}

/// A seed and the charter played for, the charters of the map, and what came of it.
type Game = ((u64, usize), (Vec<Charter>, Played));

fn play(seed: u64, own: usize, plan: Plan) -> Option<(Vec<Charter>, Played)> {
    let mut session = Session::new(seed, Scenario::FIRST_PAYING_LINE);
    let mut charters = vec![session.world.scenario.charter];
    charters.extend(
        Kind::ALL
            .iter()
            .filter_map(|kind| session.world.charter_of(*kind)),
    );
    let charter = *charters.get(own)?;
    session.world.take_charter(charter);
    let mut manager = Manager::with(plan);
    manager.ways = Some(surveys::ways(&session, &Plan::ALLROUND));
    let mut tallies: Vec<Tally> = charters.iter().copied().map(Tally::of).collect();
    let mut met = vec![None; charters.len()];
    let mut figures = figures(&session.world);
    while session.world.outcome.is_playing() && session.world.months_left() > 0 {
        if session.world.tick.is_multiple_of(200) {
            manager.manage(&mut session);
        }
        session.world.tick();
        let world = &mut session.world;
        for event in world.take_events() {
            if let Event::Paid { load, .. } = event {
                for tally in &mut tallies {
                    tally.note(world, &load);
                }
            }
        }
        if world.tick.is_multiple_of(MONTH) {
            for (tally, met) in tallies.iter_mut().zip(&mut met) {
                tally.close_month(world);
                if met.is_none() && world.cash >= 0 && tally.standing(world).is_met() {
                    *met = Some(world.tick / MONTH);
                }
            }
            // The railway as it stands when its charter is met, or at the end.
            if met[own].is_none_or(|month| month == world.tick / MONTH) {
                figures = crate::figures(world);
            }
        }
    }
    let world = &session.world;
    let done = tallies.iter().map(|tally| {
        let standing = tally.standing(world);
        standing.done / standing.asked
    });
    let played = Played {
        met,
        done: done.collect(),
        figures,
        lines: format!("{:?}, {}", world.outcome, manager.describe()),
    };
    Some((charters, played))
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let number = |index: usize, missing: u64| {
        let text = arguments.get(index);
        text.map_or(missing, |text| text.parse().expect("a number"))
    };
    let (first, last, threads) = (number(0, 1), number(1, 20), number(2, 4));
    let is_told = arguments.iter().any(|word| word == "told");
    let named = |plan: &Plan| arguments.iter().any(|word| word == plan.name);
    let plan = Plan::ALL.into_iter().find(named).unwrap_or_default();
    let games: Vec<(u64, usize)> = (first..=last)
        .flat_map(|seed| (0..3).map(move |own| (seed, own)))
        .collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut played: Vec<Game> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut played = Vec::new();
                    loop {
                        let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(game) = games.get(index) else {
                            return played;
                        };
                        played.extend(play(game.0, game.1, plan).map(|one| (*game, one)));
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
    let kind = |charter: &Charter| match charter {
        Charter::Dividend { .. } => 0,
        Charter::Feed { .. } => 1,
        Charter::Join { .. } => 2,
    };
    const NAMES: [&str; 3] = ["dividend", "pit", "join"];
    println!("month each charter was met in, by the player of each: {NAMES:?}");
    for ((seed, own), (charters, game)) in &played {
        let met = game
            .met
            .iter()
            .zip(&game.done)
            .map(|(met, done)| match met {
                Some(month) => format!("{month:3}      "),
                None => format!("  - {:3.0}% ", done * 100.0),
            });
        let met: String = met.collect();
        println!(
            "{seed:4} {:8}: {met} {:?}",
            NAMES[kind(&charters[*own])],
            charters[*own]
        );
        if is_told {
            println!("     {}", game.lines);
        }
    }
    println!("\nwon, of the maps it could be drawn on, and the mean month (a loss counts as 72):");
    let heads = NAMES.map(|name| format!("{name:>14}"));
    println!("player    {}", heads.concat());
    let of = |own: usize| {
        let games = played.iter();
        games.filter(move |((_, index), (charters, _))| kind(&charters[*index]) == own)
    };
    for (own, name) in NAMES.iter().enumerate() {
        let mut row = format!("{name:9} ");
        for asked in 0..NAMES.len() {
            let games = of(own).filter_map(|(_, (charters, game))| {
                let at = charters.iter().position(|charter| kind(charter) == asked)?;
                Some(game.met[at])
            });
            let games: Vec<Option<u64>> = games.collect();
            let count = games.len().max(1) as f64;
            let won = games.iter().flatten().count() as f64;
            let months: u64 = games.iter().map(|met| met.unwrap_or(72)).sum();
            let (share, mean) = (100.0 * won / count, months as f64 / count);
            row.push_str(&format!("{share:6.0}% {mean:5.1} "));
        }
        println!("{row}");
    }
    println!(
        "\nthe railway of each when its charter is met, or at the end of the years, in the mean:"
    );
    println!("{:22}{}", "", heads.concat());
    for (index, figure) in FIGURES.iter().enumerate() {
        let row = (0..NAMES.len()).map(|own| {
            let sum: f64 = of(own).map(|(_, (_, game))| game.figures[index]).sum();
            format!("{:14.1}", sum / of(own).count().max(1) as f64)
        });
        println!("{figure:22}{}", row.collect::<String>());
    }
}
