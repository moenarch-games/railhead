//! Places that answer to their railway, what trains cost to run, and engines that differ.

mod common;

use common::*;
use glam::DVec2;
use railhead_sim::autoplay;
use railhead_sim::cargo::{Cargo, Wagon};
use railhead_sim::command::Command;
use railhead_sim::places::{Building, Site, SiteKind};
use railhead_sim::replay::Session;
use railhead_sim::survey::Refusal;
use railhead_sim::terrain::Terrain;
use railhead_sim::track::{StationId, TrainId};
use railhead_sim::train::{Engine, Trip};
use railhead_sim::world::{Event, MONTH, World};

/// A town of `people`, all of them near its middle.
fn town(x: f64, y: f64, people: u32) -> Site {
    let house = |aside: f64| Building {
        at: DVec2::new(x + aside, y),
        facing: DVec2::Y,
    };
    Site {
        people,
        houses: vec![house(-20.0), house(20.0)],
        ..site(SiteKind::Town, x, y)
    }
}

fn run(session: &mut Session, months: u64) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..months * MONTH {
        session.world.tick();
        events.extend(session.world.take_events());
    }
    events
}

/// The line from `west` to `east`, 2 km apart, with one train on it.
fn served(land: Terrain, sites: Vec<Site>, engine: Engine, wagons: &[Wagon]) -> (Session, TrainId) {
    let mut session = Session::of(World::with(1, RICH, land, sites));
    let stops = straight_line(&mut session).map(stop);
    let train = autoplay::add_train(&mut session, engine, wagons, &stops).unwrap();
    (session, train)
}

fn mine_and_works() -> Vec<Site> {
    vec![
        site(SiteKind::Mine, -1000.0, 90.0),
        site(SiteKind::Works, 1000.0, 90.0),
    ]
}

fn towns() -> Vec<Site> {
    vec![town(-1000.0, 90.0, 1200), town(1000.0, 90.0, 1200)]
}

#[test]
fn a_mine_that_is_fetched_from_sends_more_and_one_that_is_neglected_less() {
    let makes = |session: &Session| session.world.sites[0].makes().unwrap().1;
    let untouched = site(SiteKind::Mine, 0.0, 0.0).makes().unwrap().1;

    // A small mine, of which two trains can fetch most.
    let mut sites = mine_and_works();
    sites[0].service.custom = 0.6;
    let (mut well, _) = served(level(), sites, Engine::Tank, &[Wagon::Hopper; 8]);
    let stops = well.world.trains.values().next().unwrap().route.clone();
    let at = well
        .world
        .network
        .nearest(DVec2::new(-300.0, 0.0), 5.0)
        .unwrap();
    well.apply(Command::BuildLoop { at, left: true }).unwrap();
    let back = [stops[1], stops[0]];
    autoplay::add_train(&mut well, Engine::Tank, &[Wagon::Hopper; 8], &back).unwrap();
    run(&mut well, 48);
    assert!(makes(&well) > 0.75 * untouched, "{}", makes(&well));

    let (mut badly, _) = served(level(), mine_and_works(), Engine::Tank, &[Wagon::Hopper; 1]);
    let events = run(&mut badly, 24);
    assert!(makes(&badly) < 0.85 * untouched, "{}", makes(&badly));
    assert!(events.contains(&Event::Neglected { site: 0 }));

    // Nobody calls: nothing changes.
    let mut idle = chain(level());
    run(&mut idle, 24);
    assert!((makes(&idle) - untouched).abs() < 1e-9);
}

#[test]
fn small_towns_with_a_train_grow_and_the_player_hears_of_it() {
    let sites = vec![town(-1000.0, 90.0, 300), town(1000.0, 90.0, 300)];
    let (mut session, _) = served(level(), sites, Engine::Tank, &[Wagon::Coach; 3]);
    let events = run(&mut session, 48);
    assert!(events.contains(&Event::Grown { site: 0 }));
    assert!(session.world.sites[0].population() > 350.0);
}

#[test]
fn a_town_grows_with_the_goods_it_gets() {
    let mut sites = vec![
        site(SiteKind::Colliery, -1000.0, 90.0),
        town(1000.0, 90.0, 1200),
    ];
    let (mut session, _) = served(level(), sites.clone(), Engine::Tank, &[Wagon::Tub; 6]);
    run(&mut session, 24);
    let town = &session.world.sites[1];
    assert!(town.growth().goods[Cargo::Coal.index()] > 0.0);
    assert!(town.population() > 1300.0, "{}", town.population());
    // More people, more travellers.
    sites.remove(0);
    assert!(town.makes().unwrap().1 > sites[0].makes().unwrap().1 * 1.08);
}

fn last_trip(engine: Engine, land: Terrain, sites: Vec<Site>, wagons: &[Wagon]) -> Trip {
    let (mut session, train) = served(land, sites, engine, wagons);
    run(&mut session, 20);
    session.world.trains[&train].trip.expect("it delivered")
}

#[test]
fn people_pay_an_express_for_its_speed_and_ore_does_not() {
    let people = |engine| {
        let trip = last_trip(engine, level(), towns(), &[Wagon::Coach; 3]);
        trip.paid as f64 / f64::from(trip.units)
    };
    let (express, tank) = (people(Engine::Express), people(Engine::Tank));
    assert!(express > 1.1 * tank, "{express} {tank}");
    let ore = |engine| {
        let trip = last_trip(engine, level(), mine_and_works(), &[Wagon::Hopper; 3]);
        trip.paid as f64 / f64::from(trip.units)
    };
    assert!((ore(Engine::Express) - ore(Engine::Tank)).abs() < 1.0);
}

fn ridge() -> Terrain {
    Terrain::from_fn(-100.0, |at| (36.0 - at.x.abs() * 0.039).max(0.0))
}

#[test]
fn a_climb_costs_steam_and_only_a_goods_engine_takes_a_long_train_up() {
    let wagons = [Wagon::Hopper; 8];
    let trip = |engine, land| last_trip(engine, land, mine_and_works(), &wagons);
    let (level_trip, steep) = (trip(Engine::Goods, level()), trip(Engine::Goods, ridge()));
    assert!(
        steep.steam > level_trip.steam * 3 / 2,
        "{steep:?} {level_trip:?}"
    );
    let creeping = trip(Engine::Tank, ridge());
    assert!(
        creeping.seconds > 1.2 * steep.seconds,
        "{creeping:?} {steep:?}"
    );
}

#[test]
fn the_forecast_is_what_the_train_then_does() {
    for (engine, land) in [
        (Engine::Tank, level()),
        (Engine::Express, level()),
        (Engine::Goods, ridge()),
    ] {
        let wagons = [Wagon::Hopper; 5];
        let (mut session, train) = served(land, mine_and_works(), engine, &wagons);
        let stops: Vec<StationId> = session.world.trains[&train]
            .route
            .iter()
            .map(|stop| stop.station)
            .collect();
        session
            .apply(Command::SetRoute {
                train,
                stops: vec![
                    railhead_sim::train::Stop {
                        full_load: true,
                        ..stop(stops[0])
                    },
                    stop(stops[1]),
                ],
            })
            .unwrap();
        let journey = session.world.course(stops[0], stops[1]).unwrap().journey(
            engine,
            &wagons,
            Cargo::Ore,
            2000.0,
        );
        run(&mut session, 24);
        let trip = session.world.trains[&train].trip.unwrap();
        assert_eq!(trip.units, 100);
        let near = |told: f64, was: f64| (told / was - 1.0).abs() < 0.15;
        assert!(
            near(journey.there.seconds, trip.seconds),
            "{journey:?} {trip:?}"
        );
        let steam = (journey.there.steam + journey.back.steam) as f64;
        assert!(near(steam, trip.steam as f64), "{journey:?} {trip:?}");
        assert!(
            near(journey.paid as f64, trip.paid as f64),
            "{journey:?} {trip:?}"
        );
    }
}

#[test]
fn a_train_gets_other_wagons_and_another_engine_at_the_next_station() {
    let (mut session, train) = served(level(), mine_and_works(), Engine::Tank, &[Wagon::Hopper; 2]);
    while session.world.trains[&train].standing_at().is_some() {
        session.world.tick();
    }
    let refit = |engine, count| Command::Refit {
        train,
        engine,
        wagons: vec![Wagon::Hopper; count],
    };
    let before = session.world.cash;
    session.apply(refit(Engine::Goods, 8)).unwrap();
    let price = Engine::Goods.price() - Engine::Tank.price() * 2 / 5 + 6 * Wagon::Hopper.price();
    assert_eq!(before - session.world.cash, price);
    // It is paid for once, and runs on as it was until it stands.
    assert_eq!(
        session.world.plan(&refit(Engine::Goods, 8)).unwrap().price,
        0
    );
    assert_eq!(session.world.trains[&train].wagons.len(), 2);
    run(&mut session, 12);
    check_blocks(&session.world);
    let after = &session.world.trains[&train];
    assert_eq!((after.engine, after.wagons.len()), (Engine::Goods, 8));
    assert!(after.trip.unwrap().units > 40);
    assert_eq!(
        session.world.plan(&refit(Engine::Tank, 9)).unwrap_err(),
        Refusal::TooManyWagons { most: 8 }
    );
    let again = replayed(&session, chain(level()));
    assert_eq!(again.hash(), session.world.hash());
}
