//! Double track, signals and crossings: what they promise, checked by playing them.

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::*;
use glam::DVec2;
use railhead_sim::autoplay::add_train;
use railhead_sim::cargo::Wagon;
use railhead_sim::command::{Anchor, Command, Course, StationSite};
use railhead_sim::crossing::Crossing;
use railhead_sim::double::{Crossover, SPACING};
use railhead_sim::geometry::Path;
use railhead_sim::places::SiteKind;
use railhead_sim::replay::Session;
use railhead_sim::signal::{Post, SignalKind};
use railhead_sim::survey::{Ends, POUND, Pin, Refusal, survey_across};
use railhead_sim::track::{SegmentId, Spot, StationId, TrainId};
use railhead_sim::train::{Engine, Why};
use railhead_sim::tunnel::Through;
use railhead_sim::world::{Event, MONTH, World};

fn spot(session: &Session, x: f64, y: f64) -> Spot {
    let network = &session.world.network;
    network.nearest(DVec2::new(x, y), 3.0).expect("track there")
}

/// Lays one piece over open ground and returns it.
fn piece(session: &mut Session, from: (f64, f64), to: (f64, f64)) -> SegmentId {
    let [from, to] = [from, to].map(|at| {
        let at = DVec2::from(at);
        let node = session.world.network.nearest_node(at, 1.0);
        node.map_or(Anchor::Ground(at), Anchor::Node)
    });
    session.apply(lay(from, to, 0.03)).unwrap();
    *session.world.network.segments.last_key_value().unwrap().0
}

fn across(from: (f64, f64), to: (f64, f64), crossing: Crossing) -> Command {
    Command::LayTrack {
        from: Anchor::Ground(from.into()),
        to: Anchor::Ground(to.into()),
        gradient: 0.03,
        crossing,
        double: false,
        course: Course::default(),
    }
}

/// A signal at (x, y) for trains that go east, or west unless `east`.
fn place(
    session: &mut Session,
    (x, y): (f64, f64),
    east: bool,
    kind: SignalKind,
    every: Option<f64>,
) -> Result<(), Refusal> {
    let at = spot(session, x, y);
    let way = session.world.network.segments[&at.segment]
        .path
        .at(at.along)
        .1;
    let forward = (way.x > 0.0) == east;
    session.apply(Command::PlaceSignal {
        at,
        forward,
        kind,
        every,
    })
}

/// Doubles the line through (x, 0) and signals both tracks the way trains run there.
fn double_and_signal(session: &mut Session, x: f64) {
    let at = spot(session, x, 0.0);
    session
        .apply(Command::LaySecond {
            at,
            left: false,
            reach: None,
            sign: Vec::new(),
        })
        .unwrap();
    for y in [0.0, SPACING] {
        let at = spot(session, x, y);
        let forward = session.world.network.segments[&at.segment].running.unwrap();
        session
            .apply(Command::PlaceSignal {
                at,
                forward,
                kind: SignalKind::Block,
                every: Some(300.0),
            })
            .unwrap();
    }
}

/// What must hold wherever there are signals: a block has one train, and so has a crossing.
fn check_signalled(world: &World) {
    check_blocks(world);
    let holder = |id: &SegmentId| world.network.segments[id].holder;
    for block in &world.network.blocks.list {
        if block.signalled {
            let mut trains: Vec<TrainId> = block.segments.iter().filter_map(holder).collect();
            trains.sort();
            trains.dedup();
            assert!(trains.len() < 2, "{trains:?} share {:?}", block.segments);
        }
    }
    for diamond in &world.network.diamonds {
        let [a, b] = [0, 1].map(|i| holder(&diamond.segments[i]));
        assert!(a.is_none() || b.is_none() || a == b, "{a:?} meets {b:?}");
    }
}

fn run(session: &mut Session, ticks: u64) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..ticks {
        session.world.tick();
        check_signalled(&session.world);
        events.extend(session.world.take_events());
    }
    events
}

// -- blocks ----------------------------------------------------------------------------------

#[test]
fn signals_divide_plain_line_into_blocks() {
    let mut session = chain(level());
    let [west, east] = straight_line(&mut session);
    // Without signals: a platform, the line, a platform.
    assert_eq!(session.world.network.blocks.list.len(), 3);
    assert!(
        session
            .world
            .network
            .blocks
            .list
            .iter()
            .all(|b| !b.signalled)
    );
    place(&mut session, (-300.0, 0.0), true, SignalKind::Block, None).unwrap();
    let blocks = &session.world.network.blocks;
    assert_eq!(blocks.list.len(), 4);
    let of = |x: f64| blocks.of(spot(&session, x, 0.0).segment);
    assert_ne!(of(-500.0), of(0.0));
    // The joint without a signal divides nothing.
    assert_eq!(of(-100.0), of(100.0));
    assert!(blocks.list[of(-500.0)].signalled && blocks.list[of(0.0)].signalled);
    for id in [west, east] {
        let platform = session.world.stations[&id].platforms[0].segment;
        assert_eq!(blocks.around(platform).segments, [platform]);
        assert!(!blocks.around(platform).signalled);
    }
    // A second one at the same place is refused, another kind takes its place, and it goes.
    let again = place(&mut session, (-300.0, 0.0), true, SignalKind::Block, None);
    assert_eq!(again.unwrap_err(), Refusal::SignalHere);
    place(
        &mut session,
        (-300.0, 0.0),
        true,
        SignalKind::Junction,
        None,
    )
    .unwrap();
    let (post, signal) = session.world.network.signals().next().unwrap();
    assert_eq!((signal.number, signal.kind), (1, SignalKind::Junction));
    session.apply(Command::RemoveSignal(post)).unwrap();
    assert_eq!(session.world.network.blocks.list.len(), 3);
    assert_eq!(
        session.apply(Command::RemoveSignal(post)).unwrap_err(),
        Refusal::NoSignalHere
    );
}

#[test]
fn a_junction_and_a_crossing_belong_to_one_block() {
    let mut session = chain(level());
    straight_line(&mut session);
    let at = spot(&session, -400.0, 0.0);
    let branch = lay(
        Anchor::Track(at),
        Anchor::Ground(DVec2::new(-100.0, -90.0)),
        0.03,
    );
    session.apply(branch).unwrap();
    let branch = *session.world.network.segments.last_key_value().unwrap().0;
    let near = place(&mut session, (-390.0, 0.0), false, SignalKind::Block, None);
    assert!(
        matches!(near, Err(Refusal::SignalTooNear { .. })),
        "{near:?}"
    );
    for x in [-600.0, -200.0, 400.0, 600.0] {
        place(&mut session, (x, 0.0), true, SignalKind::Junction, None).unwrap();
    }
    session
        .apply(across((500.0, -200.0), (500.0, 200.0), Crossing::Level))
        .unwrap();
    let network = &session.world.network;
    let of = |x, y| network.blocks.of(spot(&session, x, y).segment);
    assert_eq!(of(-500.0, 0.0), of(-300.0, 0.0));
    assert_eq!(of(-500.0, 0.0), network.blocks.of(branch));
    assert_ne!(of(-500.0, 0.0), of(0.0, 0.0));
    assert_eq!(network.diamonds.len(), 1);
    assert_ne!(of(500.0, 0.0), of(300.0, 0.0));
    // The other line has no signals yet, and keeps its own rule.
    assert_ne!(of(500.0, 0.0), of(500.0, 50.0));
    let at = spot(&session, 500.0, 120.0);
    let (kind, every) = (SignalKind::Junction, None);
    let forward = true;
    session
        .apply(Command::PlaceSignal {
            at,
            forward,
            kind,
            every,
        })
        .unwrap();
    let network = &session.world.network;
    let of = |x, y| network.blocks.of(spot(&session, x, y).segment);
    assert_eq!(of(500.0, 0.0), of(500.0, 50.0));
    assert_ne!(of(500.0, 0.0), of(500.0, 150.0));
    let near = place(&mut session, (510.0, 0.0), true, SignalKind::Block, None);
    assert!(matches!(near, Err(Refusal::SignalTooNear { .. })));
}

#[test]
fn signals_that_face_one_way_close_the_track_for_the_other() {
    let mut session = chain(level());
    let [west, east] = straight_line(&mut session);
    place(&mut session, (0.0, 0.0), true, SignalKind::Block, None).unwrap();
    // There is a way there but none back, so the route is refused.
    assert!(
        add_train(
            &mut session,
            Engine::Tank,
            &[Wagon::Hopper; 3],
            &[stop(west), stop(east)]
        )
        .is_err()
    );
    let train = *session.world.trains.keys().next().unwrap();
    place(&mut session, (0.0, 0.0), false, SignalKind::Block, None).unwrap();
    let stops = vec![stop(west), stop(east)];
    session.apply(Command::SetRoute { train, stops }).unwrap();
    run(&mut session, 8 * MONTH);
    assert!(earned(&session.world) > 0);
    // Closing it later stops the train, which says why.
    let post = session.world.network.signals().next().unwrap().0;
    session.apply(Command::RemoveSignal(post)).unwrap();
    run(&mut session, 6 * MONTH);
    let hold = session.world.trains.values().next().unwrap().hold;
    assert_eq!(hold.map(|hold| hold.why), Some(Why::Barred));
}

// -- what trains do at signals -----------------------------------------------------------------

#[test]
fn trains_follow_each_other_from_signal_to_signal() {
    let mut session = chain(level());
    let [west, east] = straight_line(&mut session);
    double_and_signal(&mut session, 0.0);
    let route = [stop(west), stop(east)];
    let mut seen = 0;
    let mut waited = false;
    let mut visited = BTreeMap::new();
    for _ in 0..12 * MONTH {
        if session.world.trains.len() < 5 {
            let _ = add_train(&mut session, Engine::Tank, &[Wagon::Hopper; 3], &route);
        }
        session.world.tick();
        check_signalled(&session.world);
        for (id, train) in &session.world.trains {
            let stations: &mut BTreeSet<StationId> = visited.entry(*id).or_default();
            stations.extend(train.standing_at());
        }
        // How many are on the line in the same direction at once.
        let mut ways = [0, 0];
        for train in session.world.trains.values() {
            let (leg, along) = train.locate(&session.world.network, train.front);
            let track = &session.world.network.segments[&leg.segment];
            if track.station.is_none() {
                let way = track.path.at(along).1.x * if leg.forward { 1.0 } else { -1.0 };
                ways[usize::from(way > 0.0)] += 1;
            }
            if let Some(hold) = train.hold
                && let Some(post) = hold.post
            {
                assert!(session.world.network.signal(post).is_some());
                waited |= hold.by.is_some();
            }
        }
        seen = seen.max(ways[0].max(ways[1]));
    }
    assert_eq!(session.world.trains.len(), 5);
    assert!(seen >= 2, "never two on the line one way");
    assert!(
        waited,
        "nobody ever waited at a signal for a train it could name"
    );
    // Every one of them has been to both ends.
    assert!(visited.values().all(|stations| stations.len() == 2));
}

/// A line west to east with a junction at x = -100, from which a branch goes to a second station.
/// The signal before the junction is of `kind`, the line behind it is held up.
fn fork(kind: SignalKind) -> (Session, [StationId; 3], Post) {
    let sites = vec![
        site(SiteKind::Mine, -1000.0, 90.0),
        site(SiteKind::Works, 1000.0, 90.0),
        site(SiteKind::Works, 1000.0, -490.0),
    ];
    let mut session = Session::of(World::with(1, RICH, level(), sites));
    let [west, east] = line_joined_at(&mut session, 300.0);
    let south = station(&mut session, 1000.0, -400.0);
    let at = spot(&session, -100.0, 0.0);
    let to = end(&session.world, south, 0);
    session.apply(lay(Anchor::Track(at), to, 0.03)).unwrap();
    // A train out of the station stands at the second signal, clear of the block it starts into.
    place(&mut session, (-600.0, 0.0), true, SignalKind::Block, None).unwrap();
    place(&mut session, (-300.0, 0.0), true, kind, None).unwrap();
    let post = {
        let mut signals = session.world.network.signals();
        signals.find(|(_, signal)| signal.number == 2).unwrap().0
    };
    // The next signal stands close behind the junction: no train fits between.
    place(&mut session, (-30.0, 0.0), true, SignalKind::Block, None).unwrap();
    for x in [-600.0, -300.0, -30.0] {
        place(&mut session, (x, 0.0), false, SignalKind::Junction, None).unwrap();
    }
    (session, [west, east, south], post)
}

/// Whether the second train entered the junction although the first stands behind it, and whether
/// a third could go through to the branch meanwhile.
fn enters_closed_junction(kind: SignalKind) -> bool {
    let (mut session, [west, east, _], post) = fork(kind);
    let first = add_train(
        &mut session,
        Engine::Tank,
        &[Wagon::Hopper; 5],
        &[stop(west), stop(east)],
    )
    .unwrap();
    let on = |session: &Session, id: TrainId, x: f64| {
        let train = &session.world.trains[&id];
        let network = &session.world.network;
        let (leg, along) = train.locate(network, train.front - train.length());
        network.segments[&leg.segment].path.at(along).0.x > x
    };
    while !on(&session, first, 80.0) {
        run(&mut session, 1);
    }
    session
        .apply(Command::SetRunning {
            train: first,
            running: false,
        })
        .unwrap();
    let second = add_train(
        &mut session,
        Engine::Tank,
        &[Wagon::Hopper; 5],
        &[stop(west), stop(east)],
    )
    .unwrap();
    // It goes only as far as it may; the first holds the line to the east.
    run(&mut session, 2 * MONTH);
    let network = &session.world.network;
    let junction = network.segments[&spot(&session, -200.0, 0.0).segment].holder;
    let train = &session.world.trains[&second];
    if junction.is_none() {
        let hold = train.hold.expect("it waits");
        assert_eq!((hold.post, hold.by), (Some(post), Some(first)));
    }
    junction == Some(second)
}

#[test]
fn a_junction_signal_keeps_out_a_train_that_could_not_leave() {
    assert!(enters_closed_junction(SignalKind::Block));
    assert!(!enters_closed_junction(SignalKind::Junction));
}

// -- deadlock ----------------------------------------------------------------------------------

#[test]
fn a_deadlock_is_found_said_and_undone() {
    let mut session = chain(level());
    let [west, east] = straight_line(&mut session);
    // Signals for both ways on single line without a loop: two trains meet in the middle.
    for x in [-500.0, 0.0, 500.0] {
        for east in [true, false] {
            place(&mut session, (x, 0.0), east, SignalKind::Block, None).unwrap();
        }
    }
    let a = add_train(
        &mut session,
        Engine::Tank,
        &[Wagon::Hopper; 3],
        &[stop(west), stop(east)],
    )
    .unwrap();
    let b = add_train(
        &mut session,
        Engine::Tank,
        &[Wagon::Hopper; 3],
        &[stop(east), stop(west)],
    )
    .unwrap();
    let events = run(&mut session, 3 * MONTH);
    let locked = events.iter().find_map(|event| match event {
        Event::Locked { trains } => Some(trains.clone()),
        _ => None,
    });
    assert_eq!(locked, Some(vec![a, b]));
    assert!(session.world.trains.values().all(|train| train.locked));
    // One goes back to where it came from and lets the other by.
    let (out, home) = [(a, west), (b, east)]
        .into_iter()
        .find(|(id, _)| session.world.plan(&Command::TurnBack(*id)).is_ok())
        .expect("one of them stands on the line");
    session.apply(Command::TurnBack(out)).unwrap();
    assert_eq!(session.world.trains[&out].refuge, Some(home));
    run(&mut session, MONTH);
    assert!(session.world.trains.values().all(|train| !train.locked));
    // Or one is lifted off the line.
    let mut lifted = false;
    for _ in 0..6 * MONTH {
        run(&mut session, 1);
        let stuck = session.world.trains.iter().find(|(_, train)| train.locked);
        if let Some((id, _)) = stuck {
            let id = *id;
            session.apply(Command::SellTrain(id)).unwrap();
            lifted = true;
            break;
        }
    }
    let before = earned(&session.world);
    run(&mut session, 6 * MONTH);
    if lifted {
        assert_eq!(session.world.trains.len(), 1);
    }
    assert!(earned(&session.world) > before);
}

/// A line with a loop and signals around it, and three trains. Two that go the same way fill the loop if
/// nobody thinks of the one they meet there.
#[test]
fn signals_do_not_let_trains_fill_the_loop_the_oncoming_one_needs() {
    let locks = |mut session: Session| {
        let [west, east] = straight_line(&mut session);
        let at = spot(&session, 0.0, 0.0);
        session
            .apply(Command::BuildLoop { at, left: true })
            .unwrap();
        for x in [-400.0, 400.0] {
            for east in [true, false] {
                place(&mut session, (x, 0.0), east, SignalKind::Block, None).unwrap();
            }
        }
        let mut events = Vec::new();
        for stops in [[west, east], [east, west], [west, east]] {
            let stops = stops.map(stop);
            let bought = (0..3 * MONTH).find(|_| {
                let train = add_train(&mut session, Engine::Tank, &[Wagon::Hopper; 3], &stops);
                events.extend(run(&mut session, 1));
                train.is_ok()
            });
            assert!(bought.is_some(), "no room for a train");
        }
        events.extend(run(&mut session, 24 * MONTH));
        let is_lock = |event: &Event| matches!(event, Event::Locked { .. });
        let trains = session.world.trains.values();
        let least = trains.map(|train| train.total.earned).min();
        (events.iter().any(is_lock), least.unwrap_or(0) > 0)
    };
    assert_eq!(locks(chain(level())), (false, true));
}

// -- capacity ----------------------------------------------------------------------------------

/// Stations 4 km apart; how many trips a month `trains` trains make, over five years after settling.
fn trips(double: bool, trains: usize) -> (f64, f64) {
    let sites = vec![
        site(SiteKind::Mine, -2000.0, 90.0),
        site(SiteKind::Works, 2000.0, 90.0),
    ];
    let mut session = Session::of(World::with(1, RICH, level(), sites));
    let west = station(&mut session, -1800.0, 0.0);
    let east = station(&mut session, 1800.0, 0.0);
    let mut from = end(&session.world, west, 1);
    for x in [-1200.0, -600.0, 0.0, 600.0, 1200.0] {
        session
            .apply(lay(from, Anchor::Ground(DVec2::new(x, 0.0)), 0.03))
            .unwrap();
        let laid = session.world.network.segments.last_key_value().unwrap().1;
        from = Anchor::Node(laid.nodes[1]);
    }
    let to = end(&session.world, east, 0);
    session.apply(lay(from, to, 0.03)).unwrap();
    if double {
        double_and_signal(&mut session, 100.0);
    } else {
        for x in [-900.0, 0.0, 900.0] {
            let at = spot(&session, x, 0.0);
            session
                .apply(Command::BuildLoop { at, left: true })
                .unwrap();
        }
    }
    let arrivals = |session: &mut Session, ticks: u64| {
        let mut count = 0;
        let mut standing: BTreeMap<TrainId, bool> = BTreeMap::new();
        for _ in 0..ticks {
            if session.world.trains.len() < trains {
                let turn = session.world.trains.len() % 2;
                let mut stops = [stop(west), stop(east)];
                stops.rotate_left(turn);
                let _ = add_train(session, Engine::Tank, &[Wagon::Hopper; 5], &stops);
            }
            session.world.tick();
            check_signalled(&session.world);
            for (id, train) in &session.world.trains {
                let now = train.standing_at().is_some();
                count += u32::from(standing.insert(*id, now) == Some(false) && now);
            }
        }
        count
    };
    arrivals(&mut session, 6 * MONTH);
    // Single line may not even take them all.
    assert!(!double || session.world.trains.len() == trains);
    let count = arrivals(&mut session, 60 * MONTH);
    let (all, _) = railhead_sim::traffic::sum(&session.world.months, 12);
    (f64::from(count) / 60.0, all.waiting())
}

#[test]
fn double_track_with_signals_carries_clearly_more_than_single_with_loops() {
    let runs: Vec<_> = std::thread::scope(|scope| {
        let start = |double, trains| scope.spawn(move || (double, trains, trips(double, trains)));
        let all: Vec<_> = [2, 4, 6, 8]
            .into_iter()
            .flat_map(|trains| [start(false, trains), start(true, trains)])
            .collect();
        all.into_iter().map(|run| run.join().unwrap()).collect()
    });
    let best = |double: bool| {
        let of = runs.iter().filter(|run| run.0 == double);
        of.map(|run| run.2.0).fold(0.0, f64::max)
    };
    for (double, trains, (trips, waiting)) in &runs {
        println!(
            "{} with {trains} trains: {trips:.1} arrivals a month, {:.0} % of the time waiting",
            if *double { "double" } else { "single" },
            waiting * 100.0
        );
    }
    assert!(
        best(true) > 1.6 * best(false),
        "{:.1} against {:.1}",
        best(true),
        best(false)
    );
}

// -- double track ------------------------------------------------------------------------------

#[test]
fn a_second_track_takes_the_stations_along_and_trains_keep_left() {
    let mut session = chain(level());
    let [west, east] = straight_line(&mut session);
    double_and_signal(&mut session, 0.0);
    for id in [west, east] {
        assert_eq!(session.world.stations[&id].platforms.len(), 2);
    }
    // Eastbound on the left, which is north.
    let network = &session.world.network;
    let runs_east = |y: f64| {
        let at = spot(&session, 0.0, y);
        let segment = &network.segments[&at.segment];
        (segment.path.at(at.along).1.x > 0.0) == segment.running.unwrap()
    };
    assert!(runs_east(0.0) && !runs_east(SPACING));
    let at = spot(&session, 0.0, 0.0);
    let again = Command::LaySecond {
        at,
        left: true,
        reach: None,
        sign: Vec::new(),
    };
    assert_eq!(session.world.plan(&again).unwrap_err(), Refusal::Doubled);
    // Trains use both: each its own.
    for stops in [[west, east], [east, west]] {
        add_train(
            &mut session,
            Engine::Tank,
            &[Wagon::Hopper; 3],
            &stops.map(stop),
        )
        .unwrap();
    }
    let mut used = [0, 0];
    for _ in 0..8 * MONTH {
        run(&mut session, 1);
        for train in session.world.trains.values() {
            let network = &session.world.network;
            let (leg, along) = train.locate(network, train.front);
            let (at, way) = network.segments[&leg.segment].path.at(along);
            let east = (way.x > 0.0) == leg.forward;
            if at.x.abs() < 500.0 {
                assert_eq!(east, at.y < SPACING / 2.0, "on the wrong track at {at}");
                used[usize::from(east)] += 1;
            }
        }
    }
    assert!(used.iter().all(|ticks| *ticks > 0));
}

/// A train that has left the points stands clear of them, so the way in is free for the next.
#[test]
fn signals_along_a_second_track_stand_on_both_sides_of_its_points() {
    let mut session = chain(level());
    straight_line(&mut session);
    let at = spot(&session, 300.0, 0.0);
    let reach = Some(1000.0);
    let left = false;
    session
        .apply(Command::LaySecond {
            at,
            left,
            reach,
            sign: Vec::new(),
        })
        .unwrap();
    for y in [0.0, SPACING] {
        let at = spot(&session, 300.0, y);
        let forward = session.world.network.segments[&at.segment].running.unwrap();
        let (kind, every) = (SignalKind::Block, Some(300.0));
        let signals = Command::PlaceSignal {
            at,
            forward,
            kind,
            every,
        };
        session.apply(signals).unwrap();
    }
    let network = &session.world.network;
    let points = network.nodes.values().filter(|n| n.branches.len() == 3);
    let mut count = 0;
    for node in points {
        let posts = network
            .signals()
            .map(|(post, _)| network.nodes[&post.node].at);
        assert_eq!(posts.filter(|at| at.distance(node.at) < 60.0).count(), 2);
        count += 1;
    }
    assert_eq!(count, 2);
}

#[test]
fn a_second_track_from_a_station_in_a_curve_is_joined_where_there_is_room() {
    let mut session = chain(level());
    let [west, east] = [(-1000.0, 0.0), (1000.0, 300.0)].map(|(x, y)| station(&mut session, x, y));
    let mut at = end(&session.world, west, 1);
    // A curve too tight for a crossover right behind the platform.
    for (x, y) in [(-820.0, 45.0), (0.0, 300.0)] {
        session
            .apply(lay(at, Anchor::Ground(DVec2::new(x, y)), 0.03))
            .unwrap();
        let laid = session.world.network.segments.last_key_value().unwrap().1;
        at = Anchor::Node(laid.nodes[1]);
    }
    let last = end(&session.world, east, 0);
    session.apply(lay(at, last, 0.03)).unwrap();
    let middle = spot(&session, 0.0, 300.0);
    let second = Command::LaySecond {
        at: middle,
        left: false,
        reach: None,
        sign: Vec::new(),
    };
    session.apply(second).unwrap();
    let joined = |station| {
        let at = session.world.stations[&station].at;
        let diamonds = session.world.network.diamonds.iter();
        diamonds
            .map(|diamond| diamond.at.distance(at))
            .fold(f64::INFINITY, f64::min)
    };
    assert!((140.0..400.0).contains(&joined(west)), "{}", joined(west));
    assert!(joined(east) < 150.0, "{}", joined(east));
    for stops in [[west, east], [east, west]] {
        add_train(
            &mut session,
            Engine::Tank,
            &[Wagon::Hopper; 3],
            &stops.map(stop),
        )
        .unwrap();
    }
    let mut left = BTreeSet::new();
    for event in run(&mut session, 6 * MONTH) {
        match event {
            Event::Departed { train, station } => {
                left.insert((train, station));
            }
            Event::Locked { trains } => panic!("{trains:?} are locked"),
            _ => {}
        }
    }
    assert_eq!(left.len(), 4, "both trains left both stations");
}

#[test]
fn a_second_track_follows_curves_and_takes_a_bridge_of_its_own() {
    let mut session = chain(river());
    let west = station(&mut session, -1000.0, 0.0);
    let from = end(&session.world, west, 1);
    let mut at = from;
    for (x, y) in [
        (-600.0, 0.0),
        (-250.0, 60.0),
        (300.0, 180.0),
        (700.0, 180.0),
    ] {
        session
            .apply(lay(at, Anchor::Ground(DVec2::new(x, y)), 0.03))
            .unwrap();
        let laid = session.world.network.segments.last_key_value().unwrap().1;
        at = Anchor::Node(laid.nodes[1]);
    }
    let bridged = |session: &Session| {
        let all = session.world.network.segments.values();
        all.filter(|s| !s.bridges.is_empty())
            .map(|s| s.price)
            .collect::<Vec<_>>()
    };
    let first = bridged(&session);
    let at = spot(&session, -400.0, 19.0);
    let plan = Command::LaySecond {
        at,
        left: true,
        reach: None,
        sign: Vec::new(),
    };
    let price = session.world.plan(&plan).unwrap().price;
    session.apply(plan).unwrap();
    let both = bridged(&session);
    assert_eq!((first.len(), both.len()), (1, 2));
    assert!(
        price > first[0] / 2,
        "{price} for a line with a {} bridge",
        first[0]
    );
    // Always beside the first, at its height.
    let network = &session.world.network;
    let mut compared = 0;
    for segment in network
        .segments
        .values()
        .filter(|s| s.running == Some(true))
    {
        for step in 1..60 {
            let (at, _) = segment.path.at(segment.length() * f64::from(step) / 60.0);
            let others = network
                .segments
                .values()
                .filter(|s| s.running == Some(false));
            let gap = others
                .map(|other| (other.path.nearest(at), other))
                .min_by(|a, b| a.0.1.total_cmp(&b.0.1));
            let ((along, off), other) = gap.unwrap();
            if at.x > -800.0 && at.x < 680.0 {
                assert!((off - SPACING).abs() < 0.3, "{off} apart at {at}");
                let here = segment.path.nearest(at).0;
                let gap = segment.profile.height(here) - other.profile.height(along);
                assert!(gap.abs() < 0.5, "{gap} higher at {at}");
                compared += 1;
            }
        }
    }
    assert!(compared > 10);
}

#[test]
fn double_track_is_laid_at_once_from_the_start_and_crossovers_join_it() {
    let mut session = chain(level());
    let laid = |from: Anchor, to: (f64, f64)| Command::LayTrack {
        from,
        to: Anchor::Ground(to.into()),
        gradient: 0.03,
        crossing: Crossing::Level,
        double: true,
        course: Course::default(),
    };
    let single = {
        let from = Anchor::Ground(DVec2::new(-800.0, 0.0));
        let one = lay(from, Anchor::Ground(DVec2::new(-400.0, 0.0)), 0.03);
        session.world.plan(&one).unwrap().price
    };
    let first = laid(Anchor::Ground(DVec2::new(-800.0, 0.0)), (-400.0, 0.0));
    let price = session.world.plan(&first).unwrap().price;
    assert!(price > single * 3 / 2 && price <= single * 2 + 2, "{price}");
    session.apply(first).unwrap();
    let node = session
        .world
        .network
        .nearest_node(DVec2::new(-400.0, 0.0), 1.0);
    session
        .apply(laid(Anchor::Node(node.unwrap()), (0.0, 120.0)))
        .unwrap();
    assert_eq!(session.world.network.segments.len(), 4);
    // The two second tracks hang together: every end but four is joined.
    let ends = session.world.network.nodes.values();
    assert_eq!(ends.filter(|node| node.branches.len() == 1).count(), 4);

    let at = spot(&session, -600.0, 0.0);
    let left = session
        .world
        .network
        .nearest(DVec2::new(-600.0, SPACING), 1.0);
    let left = left.is_none();
    session
        .apply(Command::BuildCrossover {
            at,
            left,
            shape: Crossover::Both,
        })
        .unwrap();
    assert_eq!(session.world.network.diamonds.len(), 1);
    let refusal = session.apply(Command::BuildCrossover {
        at: spot(&session, -600.0, 0.0),
        left: !left,
        shape: Crossover::Out,
    });
    assert_eq!(refusal.unwrap_err(), Refusal::NoTrackBeside);
}

// -- crossings ---------------------------------------------------------------------------------

/// The chain's line from west to east, and a north-south line with trains of its own.
fn crossed(crossing: Crossing) -> Session {
    let sites = vec![
        site(SiteKind::Mine, -1000.0, 90.0),
        site(SiteKind::Works, 1000.0, 90.0),
        site(SiteKind::Colliery, 90.0, -1000.0),
        site(SiteKind::Works, 90.0, 1000.0),
    ];
    let mut session = Session::of(World::with(1, RICH, level(), sites));
    line_joined_at(&mut session, 300.0);
    let mut ends = Vec::new();
    for y in [-1000.0, 1000.0] {
        let site = StationSite::Ground {
            at: DVec2::new(0.0, y),
            heading: std::f64::consts::FRAC_PI_2,
        };
        session.apply(Command::BuildStation(site)).unwrap();
        ends.push(*session.world.stations.last_key_value().unwrap().0);
    }
    let (from, to) = (
        end(&session.world, ends[0], 1),
        end(&session.world, ends[1], 0),
    );
    let middle = Anchor::Ground(DVec2::new(0.0, 500.0));
    let mut lay = |from, to| {
        let gradient = 0.03;
        session
            .apply(Command::LayTrack {
                from,
                to,
                gradient,
                crossing,
                double: false,
                course: Course::default(),
            })
            .unwrap();
        session
            .world
            .network
            .segments
            .last_key_value()
            .unwrap()
            .1
            .nodes[1]
    };
    let joint = lay(from, middle);
    lay(Anchor::Node(joint), to);
    session
}

fn run_crossed(crossing: Crossing) -> Session {
    let mut session = crossed(crossing);
    let ids: Vec<StationId> = session.world.stations.keys().copied().collect();
    add_train(
        &mut session,
        Engine::Tank,
        &[Wagon::Hopper; 4],
        &[stop(ids[0]), stop(ids[1])],
    )
    .unwrap();
    add_train(
        &mut session,
        Engine::Tank,
        &[Wagon::Tub; 4],
        &[stop(ids[2]), stop(ids[3])],
    )
    .unwrap();
    run(&mut session, 12 * MONTH);
    assert!(session.world.trains.values().all(|t| t.total.earned > 0));
    assert_eq!(
        replayed(&session, crossed_empty()).hash(),
        session.world.hash()
    );
    session
}

fn crossed_empty() -> Session {
    let sites = vec![
        site(SiteKind::Mine, -1000.0, 90.0),
        site(SiteKind::Works, 1000.0, 90.0),
        site(SiteKind::Colliery, 90.0, -1000.0),
        site(SiteKind::Works, 90.0, 1000.0),
    ];
    Session::of(World::with(1, RICH, level(), sites))
}

#[test]
fn lines_cross_on_the_level() {
    let session = run_crossed(Crossing::Level);
    let network = &session.world.network;
    assert_eq!(network.diamonds.len(), 1);
    assert!(network.segments.values().all(|s| s.bridges.is_empty()));
}

/// Else its loops would be of no use: a train in one would keep the next out of all of it.
#[test]
fn a_line_without_signals_keeps_its_rule_where_it_crosses_one_with_them() {
    let mut session = crossed(Crossing::Level);
    session
        .apply(Command::PlaceSignal {
            at: spot(&session, -500.0, 0.0),
            forward: true,
            kind: SignalKind::Junction,
            every: None,
        })
        .unwrap();
    let network = &session.world.network;
    let around = |x, y| {
        let at = network.nearest(DVec2::new(x, y), 1.0).unwrap();
        network.blocks.around(at.segment).signalled
    };
    assert!(around(-450.0, 0.0));
    assert!(!around(0.0, 300.0));
}

#[test]
fn one_line_crosses_over_another() {
    let session = run_crossed(Crossing::Over);
    let network = &session.world.network;
    assert!(network.diamonds.is_empty());
    let over = network
        .segments
        .values()
        .find(|segment| !segment.bridges.is_empty())
        .unwrap();
    let along = over.path.nearest(DVec2::ZERO).0;
    assert!(over.is_bridge(along));
    let under = spot(&session, 0.0, 0.0);
    let gap = over.profile.height(along) - network.height(under);
    assert!(gap.abs() >= railhead_sim::crossing::OVER - 1e-6, "{gap}");
    assert!(over.profile.steepest() <= 0.03 + 1e-6);
}

#[test]
fn crossings_that_cannot_be_are_refused_with_the_reason() {
    let mut session = chain(level());
    straight_line(&mut session);
    let world = &session.world;
    let plan = |from, to, crossing| world.plan(&across(from, to, crossing));
    let flat = plan((-600.0, -40.0), (-200.0, 40.0), Crossing::Level).unwrap_err();
    assert!(matches!(flat, Refusal::CrossesTooFlat { .. }), "{flat}");
    let platform = plan((-1000.0, -60.0), (-1000.0, 60.0), Crossing::Level).unwrap_err();
    println!("{flat}\n{platform}");
    let level = plan((-400.0, -500.0), (-400.0, 500.0), Crossing::Level).unwrap();
    let over = plan((-400.0, -500.0), (-400.0, 500.0), Crossing::Over).unwrap();
    assert!(over.price > level.price + 1_000 * POUND);
    assert_eq!(over.surveys[0].bridges.len(), 1);
    // Between ends at the height of the line there is no room to climb over it.
    piece(&mut session, (200.0, -300.0), (200.0, -90.0));
    piece(&mut session, (200.0, 90.0), (200.0, 300.0));
    let node = |y| {
        let network = &session.world.network;
        Anchor::Node(network.nearest_node(DVec2::new(200.0, y), 1.0).unwrap())
    };
    let short = session.world.plan(&Command::LayTrack {
        from: node(-90.0),
        to: node(90.0),
        gradient: 0.04,
        crossing: Crossing::Over,
        double: false,
        course: Course::default(),
    });
    let short = short.unwrap_err();
    println!("{short}");
    assert!(
        matches!(
            short,
            Refusal::TooSteep { .. } | Refusal::LowOverTrack { .. }
        ),
        "{short}"
    );
    // Points do not fit into a crossing.
    piece(&mut session, (-400.0, -500.0), (-400.0, 500.0));
    let at = spot(&session, -392.0, 0.0);
    let branch = lay(
        Anchor::Track(at),
        Anchor::Ground(DVec2::new(0.0, 150.0)),
        0.03,
    );
    let near = session.world.plan(&branch).unwrap_err();
    assert!(
        matches!(near, Refusal::CrossingHere | Refusal::NoRoom { .. }),
        "{near}"
    );
}

#[test]
fn a_double_line_with_signals_and_crossings_replays() {
    let mut session = chain(level());
    let [west, east] = straight_line(&mut session);
    double_and_signal(&mut session, 0.0);
    session
        .apply(across((-250.0, -400.0), (-250.0, 400.0), Crossing::Level))
        .unwrap();
    session
        .apply(across((350.0, -500.0), (350.0, 500.0), Crossing::Over))
        .unwrap();
    assert_eq!(
        session.world.network.diamonds.len(),
        2 + 2,
        "one for each track, and those of the crossovers"
    );
    for _ in 0..3 {
        let _ = add_train(
            &mut session,
            Engine::Tank,
            &[Wagon::Hopper; 3],
            &[stop(west), stop(east)],
        );
        run(&mut session, MONTH);
    }
    assert_eq!(
        replayed(&session, chain(level())).hash(),
        session.world.hash()
    );
}

/// The two tracks of a doubled line are a few millimetres apart in height on uneven ground.
#[test]
fn a_doubled_line_is_crossed_on_the_level_though_its_tracks_differ_a_little() {
    let network = |heights: [f64; 2]| {
        let path = Path::straight(DVec2::new(0.0, -200.0), DVec2::new(0.0, 200.0)).unwrap();
        let pins = [(197.75, heights[0]), (202.25, heights[1])]
            .map(|(along, height)| Pin::Level { along, height });
        survey_across(&level(), path, 0.03, Ends::default(), &pins, Through::Auto)
    };
    let ground = level().height(DVec2::ZERO);
    let survey = network([ground, ground + 0.1]).expect("a little apart");
    assert!(survey.profile.steepest() <= 0.03 + 1e-6);
    assert!(matches!(
        network([ground, ground + 1.0]),
        Err(Refusal::TooSteep { .. })
    ));
}
