//! MEASURING (first version): which command makes a lock certain.
mod surveys;

use railhead_sim::autoplay::{Manager, Plan};
use railhead_sim::charter::Kind;
use railhead_sim::command::Command;
use railhead_sim::foresee::{Cure, Jam};
use railhead_sim::replay::Session;
use railhead_sim::scenario::Scenario;
use railhead_sim::track::TrainId;
use railhead_sim::world::{Event, MONTH, World};

fn done<T>(mut work: railhead_sim::errand::Errand<T>) -> T {
    loop {
        if let Some(found) = work.go_on() {
            return found;
        }
    }
}

fn foresee(world: &World) -> Option<Jam> {
    done(world.foreseeing())
}

/// Lets time pass with nothing done but `cure`, after `later` ticks: the ticks until one of `whose` locks.
fn left(
    world: &World,
    whose: &[TrainId],
    cure: Option<(Cure, u64)>,
    months: u64,
) -> (Option<u64>, Option<u64>) {
    let mut world = world.clone();
    world.scenario.years = 1000;
    world.take_events();
    let begun = world.tick;
    let mut cured = None;
    while world.tick < begun + months * MONTH {
        let gone = world.tick - begun;
        if let Some((cure, later)) = cure
            && cured.is_none()
            && gone >= later
            && gone.is_multiple_of(10)
            && world.apply(&cure.command()).is_ok()
        {
            cured = Some(gone);
        }
        if world.cash < 0 {
            world.cash = 10_000_000;
        }
        world.tick();
        for event in world.take_events() {
            if let Event::Locked { trains } = event
                && trains.iter().any(|id| whose.contains(id))
            {
                return (Some(world.tick - begun), cured);
            }
        }
    }
    (None, cured)
}

/// What a WARN is worth: what comes if nothing is done, and what the advice does at once and later.
fn judge(world: &World, jam: &Jam, out: &mut Vec<String>) {
    let months = |ticks: Option<u64>| {
        ticks.map_or("-".into(), |t| format!("{:.1}", t as f64 / MONTH as f64))
    };
    let idle = left(world, &jam.trains, None, 31).0;
    let begun = std::time::Instant::now();
    let cure = done(world.curing(jam));
    let took = begun.elapsed().as_secs_f64();
    let mut text = format!(
        "      IDLE {} CURE {cure:?} found in {took:.2}",
        months(idle)
    );
    if let Some(cure) = cure {
        for later in [0, 100, 400, 1200] {
            let (locks, at) = left(world, &jam.trains, Some((cure, later)), 30);
            text += &format!(" | {later}: done {} locks {}", months(at), months(locks));
        }
    }
    // The newest of them, sold.
    if let Some(newest) = jam.trains.iter().max() {
        let (locks, at) = left(world, &jam.trains, Some((Cure::Sell(*newest), 400)), 30);
        text += &format!(" | newest: done {} locks {}", months(at), months(locks));
    }
    out.push(text);
}

/// Everything a player might do to a running railway, once each on a copy: how often that makes a lock
/// certain that was not.
fn fiddle(world: &World, head: &str, out: &mut Vec<String>) {
    if world.trains.len() < 2 || foresee(world).is_some() {
        return;
    }
    let mut deeds: Vec<(&str, Vec<Command>)> = Vec::new();
    let some = |mut list: Vec<(&'static str, Vec<Command>)>, most: usize| {
        let step = (list.len() / most).max(1);
        let mut index = 0;
        list.retain(|_| {
            index += 1;
            (index - 1) % step == 0
        });
        list.truncate(most);
        list
    };
    let network = &world.network;
    let free: Vec<_> = network
        .segments
        .iter()
        .filter(|(_, s)| s.station.is_none())
        .map(|(id, _)| *id)
        .collect();
    // Loops, and one of two tracks: with the piece gone every route still has its way.
    let gone: Vec<_> = free
        .iter()
        .filter(|id| {
            let mut after = world.clone();
            after.apply(&Command::Remove(**id)).is_ok()
                && after.trains.values().all(|train| {
                    after
                        .survey(&Command::SetRoute {
                            train: *after
                                .trains
                                .iter()
                                .find(|(_, t)| t.name == train.name)
                                .unwrap()
                                .0,
                            stops: train.route.clone(),
                        })
                        .is_ok()
                })
        })
        .map(|id| ("Remove a loop or second track", vec![Command::Remove(*id)]))
        .collect();
    deeds.extend(some(gone, 8));
    let posts = network
        .signals()
        .map(|(post, _)| ("RemoveSignal", vec![Command::RemoveSignal(post)]))
        .collect();
    deeds.extend(some(posts, 6));
    use railhead_sim::signal::SignalKind;
    use railhead_sim::track::Spot;
    for (label, every, kind) in [
        ("PlaceSignal one", None, SignalKind::Block),
        ("PlaceSignal row", Some(300.0), SignalKind::Block),
        (
            "PlaceSignal row, junction",
            Some(300.0),
            SignalKind::Junction,
        ),
    ] {
        let list = free
            .iter()
            .filter(|id| network.segments[id].length() > 120.0)
            .enumerate()
            .map(|(index, id)| {
                let at = Spot {
                    segment: *id,
                    along: network.segments[id].length() / 2.0,
                };
                (
                    label,
                    vec![Command::PlaceSignal {
                        at,
                        forward: index % 2 == 0,
                        kind,
                        every,
                    }],
                )
            })
            .collect();
        deeds.extend(some(list, 5));
    }
    let middle = |id: &railhead_sim::track::SegmentId| Spot {
        segment: *id,
        along: network.segments[id].length() / 2.0,
    };
    for (index, label) in ["BuildLoop", "LaySecond", "LaySecond 600 m"]
        .into_iter()
        .enumerate()
    {
        let list = free
            .iter()
            .map(|id| {
                let (at, left) = (middle(id), id.0 % 2 == 0);
                (
                    label,
                    vec![match index {
                        0 => Command::BuildLoop { at, left },
                        1 => Command::LaySecond {
                            at,
                            left,
                            reach: None,
                            sign: Vec::new(),
                        },
                        _ => Command::LaySecond {
                            at,
                            left,
                            reach: Some(600.0),
                            sign: Vec::new(),
                        },
                    }],
                )
            })
            .filter(|(_, c)| world.survey(&c[0]).is_ok())
            .collect();
        deeds.extend(some(list, 5));
    }
    for (id, train) in &world.trains {
        let (engine, wagons) = train.make();
        let kind = wagons[0];
        if wagons.len() < 8 {
            deeds.push((
                "Refit longer",
                vec![Command::Refit {
                    train: *id,
                    engine,
                    wagons: vec![kind; 8],
                }],
            ));
        }
        deeds.push((
            "Refit shorter",
            vec![Command::Refit {
                train: *id,
                engine,
                wagons: vec![kind; 2],
            }],
        ));
        let mut stops = train.route.clone();
        stops.iter_mut().for_each(|stop| stop.full_load ^= true);
        deeds.push((
            "SetRoute full load changed",
            vec![Command::SetRoute { train: *id, stops }],
        ));
        for (_, other) in &world.trains {
            if other.route != train.route
                && other
                    .route
                    .iter()
                    .all(|a| train.route.iter().all(|b| a.station != b.station))
            {
                let deed = vec![Command::SetRoute {
                    train: *id,
                    stops: other.route.clone(),
                }];
                if world.survey(&deed[0]).is_ok() {
                    deeds.push(("SetRoute of another line", deed));
                    break;
                }
            }
        }
        deeds.push(("TurnBack", vec![Command::TurnBack(*id)]));
        deeds.push(("SellTrain", vec![Command::SellTrain(*id)]));
        deeds.push((
            "SetRunning off",
            vec![Command::SetRunning {
                train: *id,
                running: false,
            }],
        ));
        if let Some(first) = train.route.first() {
            deeds.push((
                "BuyTrain like it",
                vec![
                    Command::BuyTrain {
                        station: first.station,
                        engine,
                        wagons: wagons.to_vec(),
                    },
                    Command::SetRoute {
                        train: TrainId(0),
                        stops: train.route.clone(),
                    },
                ],
            ));
        }
    }
    let mut counts: std::collections::BTreeMap<&str, [usize; 3]> = Default::default();
    for (label, commands) in deeds {
        let mut after = world.clone();
        after.cash = 100_000_000_00;
        let mut is_done = true;
        for command in commands {
            let command = match command {
                Command::SetRoute {
                    train: TrainId(0),
                    stops,
                } => Command::SetRoute {
                    train: *after.trains.last_key_value().unwrap().0,
                    stops,
                },
                other => other,
            };
            is_done &= after.apply(&command).is_ok();
            if !is_done {
                break;
            }
        }
        let count = counts.entry(label).or_default();
        if !is_done {
            count[2] += 1;
            continue;
        }
        count[0] += 1;
        if let Some(jam) = foresee(&after) {
            count[1] += 1;
            out.push(format!(
                "{head} FIDDLED {label}: {} after {:.1}",
                jam.trains.len(),
                (jam.at - after.tick) as f64 / MONTH as f64
            ));
        }
    }
    for (label, [done, locks, refused]) in counts {
        out.push(format!(
            "{head} DEEDS {label}; done {done} locks {locks} refused {refused}"
        ));
    }
}

fn name(command: &Command) -> String {
    let text = format!("{command:?}");
    let end = text.find([' ', '(', '{']).unwrap_or(text.len());
    text[..end].to_string()
}

fn show(jam: &Option<Jam>) -> String {
    jam.as_ref().map_or("-".into(), |jam| {
        let ids: Vec<String> = jam.trains.iter().map(|id| id.0.to_string()).collect();
        let cure = match jam.cure {
            Some(Cure::TurnBack(id)) => format!("turn {}", id.0),
            Some(Cure::Sell(id)) => format!("sell {}", id.0),
            None => "no cure".into(),
        };
        format!(
            "[{}] at {:.2} {cure}",
            ids.join(","),
            jam.at as f64 / MONTH as f64
        )
    })
}

fn about(world: &World, id: TrainId) -> String {
    let Some(train) = world.trains.get(&id) else {
        return format!("{} gone", id.0);
    };
    let route: Vec<&str> = train
        .route
        .iter()
        .map(|s| {
            world
                .stations
                .get(&s.station)
                .map_or("?", |s| s.name.as_str())
        })
        .collect();
    format!(
        "{}:{:?}x{} {} {:?} {:?}",
        id.0,
        train.engine,
        train.wagons.len(),
        route.join("-"),
        train.standing_at().map(|s| s.0),
        train.hold.map(|h| h.why)
    )
}

fn play(seed: u64, own: usize, plan: Plan, fiddles: bool, out: &mut Vec<String>) {
    let mut session = Session::new(seed, Scenario::FIRST_PAYING_LINE);
    let mut charters = vec![session.world.scenario.charter];
    charters.extend(
        Kind::ALL
            .iter()
            .filter_map(|kind| session.world.charter_of(*kind)),
    );
    let Some(charter) = charters.get(own).copied() else {
        return;
    };
    session.world.take_charter(charter);
    let mut manager = Manager::with(plan);
    manager.ways = Some(surveys::ways(&session, &Plan::ALLROUND));
    let head = format!("{seed} {own} {}", plan.name);
    let mut known: Option<Jam> = None;
    let (mut groups, mut commands, mut spent, mut most) = (0, 0, 0.0, 0.0f64);
    let (mut count, mut looked) = (0, 0);
    while session.world.outcome.is_playing() && session.world.months_left() > 0 {
        if session.world.tick.is_multiple_of(200) {
            let before = session.clone();
            manager.manage(&mut session);
            let record = session.record().commands;
            if record.len() > count {
                let fresh = &record[count..];
                count = record.len();
                groups += 1;
                commands += fresh.len();
                let begun = std::time::Instant::now();
                let now = foresee(&session.world);
                looked = session.world.tick;
                let took = begun.elapsed().as_secs_f64();
                spent += took;
                most = most.max(took);
                let month = session.world.tick as f64 / MONTH as f64;
                let names: Vec<String> = fresh.iter().map(|(_, c)| name(c)).collect();
                match (&known, &now) {
                    (None, Some(jam)) => {
                        // Which of them did it.
                        let mut world = before.world.clone();
                        let mut cause = "?".to_string();
                        for (_, command) in fresh {
                            world.apply(command).expect("it was done");
                            if foresee(&world).is_some() {
                                cause = format!("{command:?}");
                                cause.truncate(160);
                                break;
                            }
                        }
                        out.push(format!(
                            "{head} WARN month {month:.1} {} by {} of {} | {cause}",
                            show(&now),
                            name_of(&cause),
                            names.join(",")
                        ));
                        for id in &jam.trains {
                            out.push(format!("      {}", about(&session.world, *id)));
                        }
                        out.push(format!("      {}", manager.describe()));
                        judge(&session.world, jam, out);
                    }
                    (Some(_), None) => out.push(format!(
                        "{head} GONE month {month:.1} by {}",
                        names.join(",")
                    )),
                    (Some(was), Some(jam)) if was.trains != jam.trains => {
                        out.push(format!(
                            "{head} OTHER month {month:.1} {} by {}",
                            show(&now),
                            names.join(",")
                        ));
                    }
                    _ => {}
                }
                known = now;
            }
        }
        if known.is_none() && session.world.tick >= looked + 20 * MONTH {
            known = foresee(&session.world);
            looked = session.world.tick;
            if let Some(jam) = &known {
                out.push(format!(
                    "{head} LATER month {:.1} {}",
                    session.world.tick as f64 / MONTH as f64,
                    show(&known)
                ));
                judge(&session.world, jam, out);
            }
        }
        if fiddles && session.world.tick == 36 * MONTH {
            fiddle(&session.world, &head, out);
        }
        session.world.tick();
        let month = session.world.tick as f64 / MONTH as f64;
        let mut has_locked = false;
        for event in session.world.take_events() {
            if let Event::Locked { trains } = event {
                has_locked = true;
                let is_told = known
                    .as_ref()
                    .is_some_and(|jam| trains.iter().any(|id| jam.trains.contains(id)));
                out.push(format!(
                    "{head} LOCKED month {month:.1} {:?} told {is_told}",
                    trains.iter().map(|id| id.0).collect::<Vec<_>>()
                ));
            }
        }
        if has_locked {
            let before = known.take();
            known = foresee(&session.world);
            looked = session.world.tick;
            if known.is_some()
                && known.as_ref().map(|jam| &jam.trains) != before.as_ref().map(|jam| &jam.trains)
            {
                out.push(format!("{head} NEXT month {month:.1} {}", show(&known)));
            }
        }
    }
    out.push(format!("{head} GAME {:?} month {} groups {groups} commands {commands} looks {spent:.1}s most {most:.2}s", session.world.outcome, session.world.tick / MONTH));
}

fn name_of(cause: &str) -> String {
    let end = cause.find([' ', '(', '{']).unwrap_or(cause.len());
    cause[..end].to_string()
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let number = |index: usize, missing: u64| {
        arguments
            .get(index)
            .map_or(missing, |t: &String| t.parse().expect("a number"))
    };
    let (first, last, threads) = (number(0, 1), number(1, 20), number(2, 4));
    let named = |plan: &Plan| arguments.iter().any(|word| word == plan.name);
    let plans: Vec<Plan> = Plan::ALL.into_iter().filter(named).collect();
    let plans = if plans.is_empty() {
        vec![Plan::ALLROUND]
    } else {
        plans
    };
    let fiddles = arguments.iter().any(|word| word == "fiddles");
    let games: Vec<(u64, usize, Plan)> = (first..=last)
        .flat_map(|seed| (0..3).map(move |own| (seed, own)))
        .flat_map(|(seed, own)| {
            plans
                .iter()
                .map(move |plan| (seed, own, *plan))
                .collect::<Vec<_>>()
        })
        .collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((seed, own, plan)) = games.get(index) else {
                        return;
                    };
                    let mut out = Vec::new();
                    play(*seed, *own, *plan, fiddles && *own == 0, &mut out);
                    println!("{}", out.join("\n"));
                }
            });
        }
    });
}
