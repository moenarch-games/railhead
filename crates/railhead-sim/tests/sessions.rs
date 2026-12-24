//! Whole sessions, scripted: what the milestone promises, checked by playing it.

use glam::DVec2;
use railhead_sim::autoplay::{self, Manager};
use railhead_sim::cargo::{Cargo, PerCargo, Wagon};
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
        stock: PerCargo::default(),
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

/// Level ground cut by a river 120 m wide in the middle, too long a way round.
fn river() -> Terrain {
    Terrain::from_fn(0.0, |at| if at.x.abs() < 60.0 { -5.0 } else { 6.0 })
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

/// Stations at both sites and a straight line between them, joined in the middle.
fn straight_line(session: &mut Session) -> [StationId; 2] {
    line_joined_at(session, 0.0)
}

fn line_joined_at(session: &mut Session, joint: f64) -> [StationId; 2] {
    let west = station(session, -1000.0, 0.0);
    let east = station(session, 1000.0, 0.0);
    let (from, to) = (end(&session.world, west, 1), end(&session.world, east, 0));
    let middle = Anchor::Ground(DVec2::new(joint, 0.0));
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

/// Stations in the west and the east at `y` and a line between them on level ground.
fn line_at(session: &mut Session, y: f64) -> [StationId; 2] {
    let west = station(session, -1000.0, y);
    let east = station(session, 1000.0, y);
    let (from, to) = (end(&session.world, west, 1), end(&session.world, east, 0));
    let middle = DVec2::new(0.0, y);
    for (from, to) in [(from, Anchor::Ground(middle)), (to, Anchor::Ground(middle))] {
        let to = session
            .world
            .network
            .nearest_node(middle, 1.0)
            .map_or(to, Anchor::Node);
        let gradient = 0.03;
        session
            .apply(Command::LayTrack { from, to, gradient })
            .unwrap();
    }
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
fn a_bridge_is_planned_built_crossed_and_replayed() {
    let mut session = chain(river());
    let [west, east] = line_joined_at(&mut session, 200.0);
    let world = &session.world;
    let (id, bridged) = world
        .network
        .segments
        .iter()
        .find(|(_, segment)| !segment.bridges.is_empty())
        .unwrap();
    let bridge = bridged.bridges[0].clone();
    assert!(bridge.length() >= 120.0 && bridge.height >= 4.0);
    let id = *id;

    // Nothing is cut on it, and what stands beside it is refused with the reason.
    let spot = world.network.nearest(DVec2::ZERO, 5.0).unwrap();
    assert!(world.network.segments[&id].is_bridge(spot.along));
    let branch = Command::LayTrack {
        from: Anchor::Track(spot),
        to: Anchor::Ground(DVec2::new(300.0, 100.0)),
        gradient: 0.04,
    };
    assert_eq!(world.plan(&branch).unwrap_err(), Refusal::OnABridge);
    let halt = Command::BuildStation(StationSite::Track(spot));
    assert_eq!(world.plan(&halt).unwrap_err(), Refusal::OnABridge);
    let afloat = Command::BuildStation(StationSite::Ground {
        at: DVec2::new(0.0, 200.0),
        heading: 1.5,
    });
    assert_eq!(world.plan(&afloat).unwrap_err(), Refusal::Water);
    let short = Command::LayTrack {
        from: Anchor::Ground(DVec2::new(-300.0, 300.0)),
        to: Anchor::Ground(DVec2::new(0.0, 300.0)),
        gradient: 0.04,
    };
    assert_eq!(world.plan(&short).unwrap_err(), Refusal::EndsInWater);

    autoplay::add_train(&mut session, &[Wagon::Hopper; 4], &[stop(west), stop(east)]).unwrap();
    let mut crossed = 0;
    for _ in 0..12 * MONTH {
        session.world.tick();
        check_blocks(&session.world);
        let train = session.world.trains.values().next().unwrap();
        let (leg, along) = train.locate(&session.world.network, train.front);
        crossed += u32::from(leg.segment == id && bridge.holds(along));
    }
    assert!(crossed > 0 && earned(&session.world) > 0);

    // The same commands on the same land bring it back.
    let record = session.record();
    let mut again = chain(river());
    for (tick, command) in record.commands {
        while again.world.tick < tick {
            again.world.tick();
        }
        again.apply(command).unwrap();
    }
    while again.world.tick < record.ticks {
        again.world.tick();
    }
    assert_eq!(again.world.hash(), session.world.hash());
    assert_eq!(again.world.network.segments[&id].bridges, [bridge]);
}

#[test]
fn a_locked_line_does_not_stop_another() {
    let sites = [-1.0, 1.0]
        .into_iter()
        .flat_map(|side| {
            [
                site(SiteKind::Mine, -1000.0, 700.0 * side + 90.0),
                site(SiteKind::Works, 1000.0, 700.0 * side + 90.0),
            ]
        })
        .collect();
    let mut session = Session::of(World::with(1, RICH, level(), sites));
    // Two trains against each other without a loop, and one train on a line of its own.
    for (y, trains) in [(-700.0, 2), (700.0, 1)] {
        let [west, east] = line_at(&mut session, y);
        for stops in [[west, east], [east, west]].iter().take(trains) {
            autoplay::add_train(&mut session, &[Wagon::Hopper; 3], &stops.map(stop)).unwrap();
        }
    }
    for _ in 0..12 * MONTH {
        session.world.tick();
        check_blocks(&session.world);
    }
    let earned: Vec<i64> = session
        .world
        .trains
        .values()
        .map(|train| train.total.earned)
        .collect();
    assert!(earned[2] > 0, "{earned:?}");
}

/// Ore and coal lines that end at one ironworks, after half a year, with or without coal trains.
fn ironworks(coal: bool) -> World {
    let sites = vec![
        site(SiteKind::Mine, -1000.0, -90.0),
        site(SiteKind::Works, 1000.0, 125.0),
        site(SiteKind::Colliery, -1000.0, 340.0),
    ];
    let mut session = Session::of(World::with(1, RICH, level(), sites));
    let ore = line_at(&mut session, 0.0).map(stop);
    autoplay::add_train(&mut session, &[Wagon::Hopper; 5], &ore).unwrap();
    let line = line_at(&mut session, 250.0).map(stop);
    if coal {
        // Ore does not go into coal wagons, and there is no ore to fetch.
        autoplay::add_train(&mut session, &[Wagon::Tub; 5], &line).unwrap();
    }
    for _ in 0..6 * MONTH {
        session.world.tick();
        check_blocks(&session.world);
    }
    session.world
}

#[test]
fn coal_is_carried_and_paid_and_raises_what_the_ironworks_make() {
    let iron = |world: &World| {
        let waiting = world.stations.values().map(|station| station.waiting);
        let all = waiting.chain(world.sites.iter().map(|site| site.made));
        all.map(|amounts| amounts[Cargo::Iron.index()]).sum::<f64>()
    };
    let (without, with) = (ironworks(false), ironworks(true));
    assert_eq!(without.books[0].earned[Cargo::Coal.index()], 0);
    assert!(with.books[0].earned[Cargo::Coal.index()] > 0);
    let ore = |world: &World| world.books[0].earned[Cargo::Ore.index()];
    assert_eq!(ore(&with), ore(&without));
    assert!(
        iron(&with) > 1.4 * iron(&without) && iron(&without) > 0.0,
        "{:.0} instead of {:.0}",
        iron(&with),
        iron(&without)
    );
}

#[test]
fn goods_come_to_the_station_a_train_fetches_them_from() {
    let mut session = chain(level());
    let [west, east] = straight_line(&mut session);
    let other = station(&mut session, -1000.0, 250.0);
    let ore = |session: &Session, id| {
        let (makes, _) = session.world.trade(&session.world.stations[&id]);
        makes[Cargo::Ore.index()]
    };
    assert!((ore(&session, west) - ore(&session, other)).abs() < 1e-9);
    autoplay::add_train(&mut session, &[Wagon::Hopper; 2], &[stop(west), stop(east)]).unwrap();
    assert!(ore(&session, west) > 90.0 && ore(&session, other) == 0.0);
}

#[test]
fn a_loop_beside_the_line_gets_its_own_bridge() {
    let mut session = chain(river());
    line_joined_at(&mut session, 400.0);
    let at = session.world.network.nearest(DVec2::ZERO, 5.0).unwrap();
    session
        .apply(Command::BuildLoop { at, left: true })
        .unwrap();
    let bridged = session.world.network.segments.values();
    assert_eq!(bridged.filter(|s| !s.bridges.is_empty()).count(), 2);
}

#[test]
fn a_save_of_another_version_is_refused() {
    let mut record = Session::new(2, Scenario::FIRST_PAYING_LINE).record();
    record.version -= 1;
    let refused = Session::resume(record).unwrap_err();
    assert!(refused.contains("another version"), "{refused}");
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
