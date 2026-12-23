//! Whole sessions, scripted: what the milestone promises, checked by playing it.

use glam::DVec2;
use railhead_sim::autoplay::{self, Manager};
use railhead_sim::cargo::{PerCargo, Wagon};
use railhead_sim::command::{Anchor, Command, StationSite};
use railhead_sim::places::{Site, SiteKind};
use railhead_sim::replay::{Record, Session};
use railhead_sim::scenario::{Outcome, Scenario};
use railhead_sim::survey::{POUND, Refusal};
use railhead_sim::terrain::Terrain;
use railhead_sim::track::{Spot, StationId};
use railhead_sim::train::{Doing, Stop};
use railhead_sim::world::{Event, MONTH, World};

const RICH: Scenario = Scenario {
    cash: 10_000_000 * POUND,
    target: i64::MAX,
    years: 1000,
};

fn site(kind: SiteKind, x: f64, y: f64) -> Site {
    Site {
        kind,
        name: format!("{kind:?}"),
        at: DVec2::new(x, y),
        facing: DVec2::X,
        people: 0,
        houses: Vec::new(),
        made: PerCargo::default(),
    }
}

/// A mine in the west and works in the east of the given land.
fn chain(land: Terrain) -> Session {
    let sites = vec![
        site(SiteKind::Mine, -1000.0, 90.0),
        site(SiteKind::Works, 1000.0, 90.0),
    ];
    Session::of(World::with(1, RICH, land, sites))
}

fn level() -> Terrain {
    Terrain::from_fn(-100.0, |_| 0.0)
}

fn station(session: &mut Session, x: f64, y: f64) -> StationId {
    let site = StationSite::Ground {
        at: DVec2::new(x, y),
        heading: 0.0,
    };
    session.apply(Command::BuildStation(site)).unwrap();
    *session.world.stations.last_key_value().unwrap().0
}

fn end(session: &World, station: StationId, end: usize) -> Anchor {
    Anchor::Node(session.network.segments[&session.stations[&station].segment].nodes[end])
}

fn stop(station: StationId) -> Stop {
    Stop {
        station,
        full_load: false,
    }
}

/// Stations at both sites and a straight line between them.
fn straight_line(session: &mut Session) -> [StationId; 2] {
    let west = station(session, -1000.0, 0.0);
    let east = station(session, 1000.0, 0.0);
    let (from, to) = (end(&session.world, west, 1), end(&session.world, east, 0));
    let middle = Anchor::Ground(DVec2::new(0.0, 0.0));
    session
        .apply(Command::LayTrack {
            from,
            to: middle,
            gradient: 0.03,
        })
        .unwrap();
    let laid = session
        .world
        .network
        .segments
        .last_key_value()
        .unwrap()
        .1
        .nodes[1];
    session
        .apply(Command::LayTrack {
            from: Anchor::Node(laid),
            to,
            gradient: 0.03,
        })
        .unwrap();
    [west, east]
}

fn earned(world: &World) -> i64 {
    world.trains.values().map(|train| train.total.earned).sum()
}

/// No two trains on one stretch, and none on track it does not hold.
fn check_blocks(world: &World) {
    let mut taken = std::collections::BTreeMap::new();
    for (id, train) in &world.trains {
        for leg in &train.trail {
            assert_eq!(world.network.segments[&leg.segment].holder, Some(*id));
            assert_eq!(
                taken.insert(leg.segment, *id),
                None,
                "two trains on {leg:?}"
            );
        }
        assert!(train.front <= train.trail_length(&world.network) + 1e-6);
        assert!(
            train.front - train.length() >= -1e-6,
            "{}",
            train.front - train.length()
        );
    }
}

#[test]
fn a_train_on_a_route_delivers_and_is_paid() {
    let mut session = chain(level());
    let [west, east] = straight_line(&mut session);
    let before = session.world.cash;
    autoplay::add_train(&mut session, &[Wagon::Hopper; 4], &[stop(west), stop(east)]).unwrap();
    let mut paid = Vec::new();
    for _ in 0..16 * MONTH {
        session.world.tick();
        check_blocks(&session.world);
        paid.extend(
            session
                .world
                .take_events()
                .into_iter()
                .filter_map(|event| match event {
                    Event::Paid {
                        station,
                        units,
                        money,
                        ..
                    } => Some((station, units, money)),
                    _ => None,
                }),
        );
    }
    assert!(paid.len() >= 2, "{paid:?}");
    assert!(
        paid.iter()
            .all(|(station, units, money)| *station == east && *units > 0 && *money > 0)
    );
    let world = &session.world;
    assert!(world.trains.values().next().unwrap().total.spent > 0);
    assert_eq!(
        world.cash - before,
        world.profit() - world.books.iter().map(|y| y.built).sum::<i64>() + (RICH.cash - before)
    );
    // The works made ironware of the ore, and it waits at their station.
    assert!(world.stations[&east].waiting[4] > 1.0);
}

#[test]
fn a_detour_and_a_steep_climb_earn_less() {
    let run = |land: Terrain, detour: bool| {
        let mut session = chain(land);
        let west = station(&mut session, -1000.0, 0.0);
        let east = station(&mut session, 1000.0, 0.0);
        let points: &[(f64, f64)] = if detour {
            &[
                (-700.0, -100.0),
                (-400.0, -430.0),
                (-220.0, -630.0),
                (0.0, -700.0),
                (220.0, -630.0),
                (400.0, -430.0),
                (700.0, -100.0),
            ]
        } else {
            &[(0.0, 0.0)]
        };
        let mut from = end(&session.world, west, 1);
        let to = end(&session.world, east, 0);
        for (x, y) in points {
            let next = Anchor::Ground(DVec2::new(*x, *y));
            session
                .apply(Command::LayTrack {
                    from,
                    to: next,
                    gradient: 0.04,
                })
                .unwrap();
            let laid = session.world.network.segments.last_key_value().unwrap().1;
            from = Anchor::Node(laid.nodes[1]);
        }
        session
            .apply(Command::LayTrack {
                from,
                to,
                gradient: 0.04,
            })
            .unwrap();
        autoplay::add_train(&mut session, &[Wagon::Hopper; 6], &[stop(west), stop(east)]).unwrap();
        for _ in 0..24 * MONTH {
            session.world.tick();
        }
        session.world.profit()
    };
    let ridge = Terrain::from_fn(-100.0, |at| (30.0 - at.x.abs() * 0.04).max(0.0));
    let (straight, winding, steep) = (run(level(), false), run(level(), true), run(ridge, false));
    assert!(straight > 0);
    assert!(winding < straight * 9 / 10, "{winding} against {straight}");
    assert!(steep < straight * 9 / 10, "{steep} against {straight}");
}

#[test]
fn two_trains_share_a_single_track_with_one_passing_place() {
    let mut session = chain(level());
    let [west, east] = straight_line(&mut session);
    let segment = session
        .world
        .network
        .nearest(DVec2::new(-300.0, 0.0), 5.0)
        .unwrap();
    session
        .apply(Command::BuildLoop {
            at: segment,
            left: true,
        })
        .unwrap();
    autoplay::add_train(&mut session, &[Wagon::Hopper; 4], &[stop(west), stop(east)]).unwrap();
    autoplay::add_train(&mut session, &[Wagon::Hopper; 4], &[stop(east), stop(west)]).unwrap();
    let mut arrivals = [0, 0];
    let mut standing = [true, true];
    for _ in 0..30 * MONTH {
        session.world.tick();
        check_blocks(&session.world);
        for (i, train) in session.world.trains.values().enumerate() {
            let now = matches!(train.doing, Doing::Standing { .. });
            arrivals[i] += u32::from(now && !standing[i]);
            standing[i] = now;
        }
    }
    assert!(arrivals.iter().all(|count| *count >= 8), "{arrivals:?}");
}

#[test]
fn a_third_train_does_not_lock_the_loop() {
    let mut session = chain(level());
    let [west, east] = straight_line(&mut session);
    let spot = session
        .world
        .network
        .nearest(DVec2::new(-300.0, 0.0), 5.0)
        .unwrap();
    session
        .apply(Command::BuildLoop {
            at: spot,
            left: false,
        })
        .unwrap();
    for stops in [[west, east], [east, west], [west, east]] {
        while autoplay::add_train(&mut session, &[Wagon::Hopper; 3], &stops.map(stop)).is_err() {
            session.world.tick();
        }
    }
    let mut last = Vec::new();
    for _ in 0..4 {
        for _ in 0..12 * MONTH {
            session.world.tick();
            check_blocks(&session.world);
        }
        let earned: Vec<_> = session
            .world
            .trains
            .values()
            .map(|t| t.total.earned)
            .collect();
        if !last.is_empty() {
            assert!(
                earned.iter().zip(&last).all(|(now, then)| now > then),
                "{last:?} {earned:?}"
            );
        }
        last = earned;
    }
}

#[test]
fn trains_that_cannot_pass_say_so() {
    let mut session = chain(level());
    let [west, east] = straight_line(&mut session);
    autoplay::add_train(&mut session, &[Wagon::Hopper; 4], &[stop(west), stop(east)]).unwrap();
    autoplay::add_train(&mut session, &[Wagon::Hopper; 4], &[stop(east), stop(west)]).unwrap();
    let mut stuck = 0;
    for _ in 0..4 * MONTH {
        session.world.tick();
        check_blocks(&session.world);
        let events = session.world.take_events();
        stuck += events
            .iter()
            .filter(|event| matches!(event, Event::Stuck { .. }))
            .count();
    }
    assert!(stuck > 0);
}

#[test]
fn illegal_track_is_refused_and_costs_nothing() {
    let mut session = chain(Terrain::from_fn(-100.0, |at| (at.x * 0.15).max(0.0)));
    let before = (session.world.cash, session.world.hash());
    let lay = |from: (f64, f64), to: (f64, f64)| Command::LayTrack {
        from: Anchor::Ground(from.into()),
        to: Anchor::Ground(to.into()),
        gradient: 0.04,
    };
    let refusal = session.apply(lay((-200.0, 0.0), (600.0, 0.0))).unwrap_err();
    assert!(matches!(refusal, Refusal::TooSteep { .. }), "{refusal}");
    assert!(
        refusal
            .to_string()
            .contains("Too steep: the ground climbs 15.0%"),
        "{refusal}"
    );
    assert_eq!(
        session
            .apply(lay((-1000.0, 0.0), (-1000.0, 300.0)))
            .unwrap_err(),
        Refusal::BuildingInTheWay("Mine".into())
    );
    assert_eq!(before, (session.world.cash, session.world.hash()));

    session.apply(lay((-800.0, 0.0), (-200.0, 0.0))).unwrap();
    assert_eq!(
        session
            .apply(lay((-500.0, -200.0), (-500.0, 200.0)))
            .unwrap_err(),
        Refusal::TrackInTheWay
    );
}

#[test]
fn a_junction_can_be_cut_under_a_running_train() {
    let mut session = chain(level());
    let [west, east] = straight_line(&mut session);
    autoplay::add_train(&mut session, &[Wagon::Hopper; 4], &[stop(west), stop(east)]).unwrap();
    for round in 0..6 {
        for _ in 0..MONTH * 3 / 2 {
            session.world.tick();
            check_blocks(&session.world);
        }
        let x = -700.0 + 220.0 * f64::from(round);
        let spot = session
            .world
            .network
            .nearest(DVec2::new(x, 0.0), 5.0)
            .unwrap();
        let to = Anchor::Ground(DVec2::new(x + 200.0, 90.0));
        let command = Command::LayTrack {
            from: Anchor::Track(spot),
            to,
            gradient: 0.03,
        };
        let _ = session.apply(command);
        check_blocks(&session.world);
    }
    assert!(session.world.network.segments.len() > 8);
    assert!(earned(&session.world) > 0);
}

#[test]
fn a_station_can_go_on_track_that_is_there() {
    let mut session = chain(level());
    let [west, east] = straight_line(&mut session);
    let spot: Spot = session
        .world
        .network
        .nearest(DVec2::new(-300.0, 0.0), 5.0)
        .unwrap();
    session
        .apply(Command::BuildStation(StationSite::Track(spot)))
        .unwrap();
    let halt = *session.world.stations.last_key_value().unwrap().0;
    let platform = &session.world.network.segments[&session.world.stations[&halt].segment];
    assert!((platform.length() - 150.0).abs() < 1e-6);
    let route = [stop(west), stop(halt), stop(east)];
    autoplay::add_train(&mut session, &[Wagon::Hopper; 2], &route).unwrap();
    for _ in 0..6 * MONTH {
        session.world.tick();
        check_blocks(&session.world);
    }
    assert!(earned(&session.world) > 0);
}

/// Plays the scenario on `seed` until it is decided.
fn play(seed: u64, mut manager: Option<Manager>) -> Session {
    let mut session = Session::new(seed, Scenario::FIRST_PAYING_LINE);
    while session.world.outcome == Outcome::Open {
        if let Some(manager) = &mut manager
            && session.world.tick.is_multiple_of(200)
        {
            manager.manage(&mut session);
        }
        session.world.tick();
    }
    session
}

#[test]
fn a_competent_player_reaches_the_target_and_an_idle_one_does_not() {
    let mut won = 0;
    for seed in 1..=8 {
        let session = play(seed, Some(Manager::default()));
        let world = &session.world;
        println!(
            "seed {seed}: {:?} in month {}, £{} in hand, £{} profit, {} trains",
            world.outcome,
            world.tick / MONTH,
            world.cash / POUND,
            world.profit() / POUND,
            world.trains.len(),
        );
        won += u32::from(world.outcome == Outcome::Won);
    }
    assert!(won >= 6, "won {won} of 8");
    let idle = play(1, None);
    assert_eq!(idle.world.outcome, Outcome::TooLate);
}

#[test]
fn a_company_that_overspends_goes_bankrupt() {
    let mut session = Session::new(3, Scenario::FIRST_PAYING_LINE);
    let town = session.world.find(SiteKind::Town).unwrap();
    let towards = session.world.sites[town].at + DVec2::X * 500.0;
    let station = autoplay::build_station(&mut session, town, towards).unwrap();
    // One train after another that never runs, until the money is gone.
    while let Ok(()) = session.apply(Command::BuyTrain {
        station,
        wagons: vec![Wagon::Coach; 8],
    }) {
        let train = *session.world.trains.last_key_value().unwrap().0;
        session.apply(Command::SellTrain(train)).unwrap();
    }
    while session.world.outcome == Outcome::Open {
        session.world.tick();
    }
    assert_eq!(session.world.outcome, Outcome::Bankrupt);
    assert_eq!(
        session.apply(Command::SellTrain(railhead_sim::track::TrainId(1))),
        Err(Refusal::GameOver)
    );
}

#[test]
fn the_same_seed_and_commands_give_the_same_state() {
    let session = play(2, Some(Manager::default()));
    let record = session.record();
    let text = serde_json::to_string(&record).unwrap();
    let read: Record = serde_json::from_str(&text).unwrap();
    assert_eq!(read, record);
    let again = Session::resume(read).unwrap();
    assert_eq!(again.world.hash(), session.world.hash());
    assert_eq!(again.record(), record);
}
