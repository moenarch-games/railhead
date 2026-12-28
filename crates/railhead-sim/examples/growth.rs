//! Tells how the lines of a railway fare after their first trains: a scripted player for each charter
//! plays the seeds from the first to the second argument, and what is counted is how many lines it has,
//! how full they are, and what it does to them later and whether that paid. The third argument is how
//! many play at once; `told` after it tells of every line.
mod surveys;

use railhead_sim::autoplay::{Manager, Plan, Remedy};
use railhead_sim::cargo::Wagon;
use railhead_sim::charter::Kind;
use railhead_sim::replay::Session;
use railhead_sim::scenario::Scenario;
use railhead_sim::survey::{Money, POUND};
use railhead_sim::world::MONTH;

/// How many months before and after a work what a line earns is compared.
const AROUND: usize = 8;

/// A line, month by month since it was opened: what its trains earned and cost, how many there were, and
/// whether more than a trainload waited while it had all the trains it may have.
#[derive(Default, Clone)]
struct Life {
    opened: u64,
    price: Money,
    nets: Vec<Money>,
    trains: Vec<usize>,
    full: Vec<bool>,
    waits: Vec<f64>,
    custom: f64,
    works: Vec<(u64, Remedy, Money)>,
}

struct Played {
    seed: u64,
    own: usize,
    month: u64,
    won: bool,
    /// Lines at month 12, 24 and at the end.
    lines: [usize; 3],
    lives: Vec<Life>,
}

fn play(seed: u64, own: usize, plan: Plan) -> Option<Played> {
    let mut session = Session::new(seed, Scenario::FIRST_PAYING_LINE);
    if own > 0 {
        let charter = session.world.charter_of(Kind::ALL[own - 1])?;
        session.world.take_charter(charter);
    }
    let mut manager = Manager::with(plan);
    manager.ways = Some(surveys::ways(&session, &plan));
    let mut lives: Vec<Life> = Vec::new();
    let mut lines = [0; 3];
    while session.world.outcome == railhead_sim::scenario::Outcome::Open {
        if session.world.tick.is_multiple_of(200) {
            manager.manage(&mut session);
        }
        session.world.tick();
        let world = &session.world;
        if !world.tick.is_multiple_of(MONTH) {
            continue;
        }
        let month = world.tick / MONTH;
        lives.resize(manager.trains().count(), Life::default());
        let served = manager.served();
        for ((life, trains), (stops, cargo, most)) in
            lives.iter_mut().zip(manager.trains()).zip(served)
        {
            let trains: Vec<_> = trains
                .iter()
                .filter_map(|id| world.trains.get(id))
                .collect();
            let of =
                |t: &&railhead_sim::train::Train| t.months.first().copied().unwrap_or_default();
            life.nets
                .push(trains.iter().map(|t| of(t).earned - of(t).spent).sum());
            life.trains.push(trains.len());
            let (out, waited) = trains
                .iter()
                .fold((0, 0), |s, t| (s.0 + of(t).out, s.1 + of(t).waited));
            life.waits.push(f64::from(waited) / f64::from(out.max(1)));
            let load =
                trains.first().map_or(0, |t| t.wagons.len()) as f64 * f64::from(Wagon::CAPACITY);
            let waiting = stops
                .iter()
                .map(|s| world.stations[&s.station].waiting[cargo.index()])
                .fold(0.0, f64::max);
            life.full.push(trains.len() >= most && waiting > load);
            let (site, _) = world.stations[&stops[0].station].serves[0];
            life.custom = world.sites[site].service.custom;
        }
        if month == 12 || month == 24 {
            lines[month as usize / 12 - 1] = lives.len();
        }
    }
    for work in &manager.works {
        let life = &mut lives[work.line];
        match work.what {
            None => (life.opened, life.price) = (work.month, work.price),
            Some(what) => life.works.push((work.month, what, work.price)),
        }
    }
    lines[2] = lives.len();
    let month = session.world.tick / MONTH;
    if month < 24 {
        lines[1] = lines[2];
    }
    let won = session.world.outcome == railhead_sim::scenario::Outcome::Won;
    Some(Played {
        seed,
        own,
        month,
        won,
        lines,
        lives,
    })
}

fn mean(values: impl Iterator<Item = f64>) -> f64 {
    let (sum, count) = values.fold((0.0, 0.0), |(s, c), v| (s + v, c + 1.0));
    if count == 0.0 { f64::NAN } else { sum / count }
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let number = |index: usize, missing: u64| {
        arguments
            .get(index)
            .map_or(missing, |text| text.parse().expect("a number"))
    };
    let (first, last, threads) = (number(0, 1), number(1, 20), number(2, 4));
    let is_told = arguments.len() > 3;
    let games: Vec<(u64, usize)> = (first..=last)
        .flat_map(|seed| (0..3).map(move |own| (seed, own)))
        .collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut played: Vec<Played> = std::thread::scope(|scope| {
        let work = || {
            let mut played = Vec::new();
            loop {
                let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some((seed, own)) = games.get(index) else {
                    return played;
                };
                played.extend(play(*seed, *own, Plan::ALLROUND));
            }
        };
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().expect("played"))
            .collect()
    });
    played.sort_by_key(|p| (p.seed, p.own));
    const NAMES: [&str; 3] = ["dividend", "pit", "join"];
    if is_told {
        for game in &played {
            println!(
                "{} {}: {} in {}",
                game.seed,
                NAMES[game.own],
                if game.won { "won" } else { "lost" },
                game.month
            );
            for life in &game.lives {
                let every = |list: &[usize]| {
                    list.iter()
                        .step_by(6)
                        .map(|n| n.to_string())
                        .collect::<Vec<_>>()
                        .join(" ")
                };
                let nets: Vec<String> = life
                    .nets
                    .chunks(6)
                    .map(|c| {
                        format!(
                            "{:.1}",
                            c.iter().sum::<Money>() as f64 / c.len() as f64 / 1e5
                        )
                    })
                    .collect();
                let full = life.full.iter().filter(|f| **f).count();
                println!(
                    "   opened {} for {}k, trains {}, net k {}, full {}/{}, custom {:.2}, {:?}",
                    life.opened,
                    life.price / POUND / 1000,
                    every(&life.trains),
                    nets.join(" "),
                    full,
                    life.full.len(),
                    life.custom,
                    life.works
                        .iter()
                        .map(|(m, w, p)| format!("{m} {w:?} {}k", p / POUND / 1000))
                        .collect::<Vec<_>>()
                );
            }
        }
    }
    for (own, name) in NAMES.iter().enumerate() {
        let of = || played.iter().filter(move |p| p.own == own);
        for (kind, won) in [("won", true), ("lost", false)] {
            let of = || of().filter(move |p| p.won == won);
            let lives = || of().flat_map(|p| &p.lives);
            if of().count() == 0 {
                continue;
            }
            let count = |what: Remedy| {
                lives()
                    .filter(|l| l.works.iter().any(|w| w.1 == what))
                    .count()
            };
            println!(
                "\n{name}, {kind} {} games, month {:.1}: lines at 12, 24, end: {:.2} {:.2} {:.2}",
                of().count(),
                mean(of().map(|p| p.month as f64)),
                mean(of().map(|p| p.lines[0] as f64)),
                mean(of().map(|p| p.lines[1] as f64)),
                mean(of().map(|p| p.lines[2] as f64))
            );
            println!(
                "  lines {}, other trains {}, loops {}, doubled {}, cut off {}, never touched {}",
                lives().count(),
                count(Remedy::Trains),
                count(Remedy::Loops),
                count(Remedy::Second),
                count(Remedy::CutOff),
                lives().filter(|l| l.works.is_empty()).count()
            );
            println!(
                "  share of a line's months it is full: {:.2}; full for a half or more: {} lines; waiting share {:.2}; places at the end {:.2} of what they sent",
                mean(
                    lives().map(|l| l.full.iter().filter(|f| **f).count() as f64
                        / l.full.len().max(1) as f64)
                ),
                lives()
                    .filter(|l| l.full.iter().filter(|f| **f).count() * 2 >= l.full.len())
                    .count(),
                mean(lives().flat_map(|l| l.waits.iter().copied())),
                mean(lives().map(|l| l.custom))
            );
            for what in Remedy::ALL {
                let works: Vec<(f64, f64, f64)> = lives()
                    .flat_map(|life| {
                        life.works
                            .iter()
                            .filter(|w| w.1 == what)
                            .filter_map(|(month, _, price)| {
                                // The months of a life are counted from the first month's end after its opening.
                                let at = (month.saturating_sub(life.opened)) as usize;
                                let net = |list: &[Money]| {
                                    list.iter().sum::<Money>() as f64 / list.len().max(1) as f64
                                };
                                let before = life
                                    .nets
                                    .get(at.saturating_sub(AROUND)..at)
                                    .filter(|l| !l.is_empty())?;
                                let after =
                                    life.nets.get(at + 5..).filter(|l| l.len() >= AROUND)?;
                                Some((
                                    *month as f64,
                                    *price as f64 / 1e5,
                                    (net(&after[..AROUND]) - net(before)) / 1e5,
                                ))
                            })
                            .collect::<Vec<_>>()
                    })
                    .collect();
                if !works.is_empty() {
                    println!(
                        "  {what:?} {} times: month {:.0}, £{:.0}k, brings £{:.1}k a month more, paid back within 30 months {}",
                        works.len(),
                        mean(works.iter().map(|w| w.0)),
                        mean(works.iter().map(|w| w.1)),
                        mean(works.iter().map(|w| w.2)),
                        works.iter().filter(|w| w.2 * 30.0 > w.1).count()
                    );
                }
            }
        }
    }
}
