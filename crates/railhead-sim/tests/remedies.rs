//! What can be done about a line that trains run on already, and what becomes of them meanwhile.

mod common;

use common::*;
use glam::DVec2;
use railhead_sim::autoplay::{Hinge, MONTHS, Remedy, Style, add_train, double_line, signal_both};
use railhead_sim::cargo::Wagon;
use railhead_sim::command::{Command, StationSite};
use railhead_sim::places::{Building, Site, SiteKind};
use railhead_sim::replay::{Record, Session};
use railhead_sim::scenario::Scenario;
use railhead_sim::survey::{POUND, Refusal};
use railhead_sim::surveyor::{End, Proposal};
use railhead_sim::track::{Spot, StationId};
use railhead_sim::train::{Engine, Stop, Train};
use railhead_sim::world::{Event, MONTH, World};

fn spot(session: &Session, x: f64) -> Spot {
    let network = &session.world.network;
    let near = network.nearest(DVec2::new(x, 0.0), 3.0);
    near.expect("track there")
}

/// A line with a passing loop and so many trains on it.
fn busy_line(trains: usize) -> (Session, [StationId; 2]) {
    let mut session = chain(level());
    let ends = straight_line(&mut session);
    let at = spot(&session, -300.0);
    session
        .apply(Command::BuildLoop { at, left: true })
        .unwrap();
    let mut stops = ends.map(stop);
    for _ in 0..trains {
        while add_train(&mut session, Engine::Tank, &[Wagon::Hopper; 3], &stops).is_err() {
            session.world.tick();
        }
        stops.reverse();
    }
    (session, ends)
}

fn front(world: &World, train: &Train) -> DVec2 {
    let (leg, along) = train.locate(&world.network, train.front);
    world.network.segments[&leg.segment].path.at(along).0
}

/// Wherever the trains are, on the loop that makes way or on what becomes the wrong track, the
/// second track is laid soon, none is moved further than to the track beside, and all go on.
#[test]
fn trains_are_set_over_when_their_line_gets_a_second_track() {
    let (mut busy, _) = busy_line(3);
    let mut moved = 0;
    for _ in 0..40 {
        for _ in 0..150 {
            busy.world.tick();
        }
        let mut session = busy.clone();
        let second = Command::LaySecond {
            at: spot(&session, 300.0),
            left: true,
            reach: None,
            sign: Vec::new(),
        };
        session.apply(second).unwrap();
        for _ in 0..MONTH {
            if session.world.orders.is_empty() {
                break;
            }
            session.world.tick();
        }
        assert!(session.world.orders.is_empty(), "a train stays in the way");
        if session.record().commands.len() > busy.record().commands.len() {
            for (id, train) in &busy.world.trains {
                let off = front(&busy.world, train)
                    .distance(front(&session.world, &session.world.trains[id]));
                if session.world.tick == busy.world.tick {
                    assert!(off < 14.0, "set over by {off} m");
                    moved += usize::from(off > 5.0);
                }
            }
        }
        check_blocks(&session.world);
        let places = [-600.0, 300.0, 700.0].map(|x| DVec2::new(x, 0.0));
        assert!(signal_both(&mut session, &places));
        let loads: Vec<i64> = session
            .world
            .trains
            .values()
            .map(|t| t.total.earned)
            .collect();
        session.world.take_events();
        for _ in 0..9 * MONTH {
            session.world.tick();
            check_blocks(&session.world);
        }
        let events = session.world.take_events();
        let is_locked = |event: &Event| matches!(event, Event::Locked { .. });
        assert!(!events.iter().any(is_locked));
        for (train, before) in session.world.trains.values().zip(loads) {
            assert!(train.total.earned > before, "{} stands still", train.name);
        }
    }
    assert!(moved > 10, "only {moved} trains were set over");
}

#[test]
fn what_can_be_done_about_a_line_is_told_with_what_it_brings() {
    let (mut session, [west, east]) = busy_line(3);
    for _ in 0..10 * MONTH {
        session.world.tick();
    }
    let world = &session.world;
    let second = world.remedy(west, east, Remedy::Second).unwrap();
    let gain = second.gain.clone().unwrap();
    assert!(second.price > 0 && gain.monthly() > 0);
    assert!(gain.is_double && gain.then.trains >= gain.now.trains);
    let mut doubled = session.clone();
    second.lay(&mut doubled).unwrap();
    let mut segments = doubled.world.network.segments.values();
    assert!(segments.any(|segment| segment.running.is_some()));
    for remedy in [Remedy::Loops, Remedy::Second] {
        let again = doubled.world.remedy(west, east, remedy);
        assert_eq!(again.unwrap_err(), Refusal::Doubled);
    }

    // Level land has no climb worth a way round it, and a line nobody uses gets nothing.
    assert!(world.remedy(west, east, Remedy::CutOff).is_err());
    let (idle, [west, east]) = busy_line(0);
    for remedy in Remedy::ALL {
        let found = idle.world.remedy(west, east, remedy);
        assert_eq!(found.unwrap_err(), Refusal::NothingCarried);
    }
}

/// While a train stands between the new points and a platform the surveyor's second track is an order.
/// It is laid with its signals all the same, also in a game that was saved and loaded meanwhile.
#[test]
fn a_second_track_that_was_ordered_has_its_signals_after_loading() {
    let (mut busy, [west, east]) = busy_line(3);
    let mut ordered = 0;
    for _ in 0..60 {
        for _ in 0..100 {
            busy.world.tick();
        }
        let mut session = busy.clone();
        let second = session.world.remedy(west, east, Remedy::Second).unwrap();
        second.lay(&mut session).unwrap();
        if session.world.orders.is_empty() {
            assert!(session.world.network.signals().next().is_some());
            continue;
        }
        ordered += 1;
        if ordered > 3 {
            break;
        }
        let saved = serde_json::to_string(&session.record()).unwrap();
        assert_eq!(
            serde_json::from_str::<Record>(&saved).unwrap(),
            session.record()
        );
        let mut again = replayed(&session, chain(level()));
        for _ in 0..MONTH {
            session.world.tick();
            again.tick();
        }
        assert!(session.world.orders.is_empty(), "a train stays in the way");
        assert!(session.world.network.signals().count() > 4);
        assert_eq!(again.hash(), session.world.hash());
    }
    assert!(ordered > 0, "it was never an order");
}

#[test]
fn a_game_in_which_trains_are_set_over_replays() {
    let (mut session, _) = busy_line(3);
    for _ in 0..5 * MONTH {
        session.world.tick();
    }
    let at = spot(&session, 300.0);
    let second = Command::LaySecond {
        at,
        left: true,
        reach: None,
        sign: Vec::new(),
    };
    session.apply(second).unwrap();
    for _ in 0..3 * MONTH {
        session.world.tick();
    }
    let again = replayed(&session, chain(level()));
    assert_eq!(again.hash(), session.world.hash());
}

/// A game of an older version goes on unless it holds something that is done otherwise now.
#[test]
fn an_older_game_goes_on_unless_its_trains_would_do_otherwise() {
    let mut session = Session::new(1, Scenario::FIRST_PAYING_LINE);
    let sites = &session.world.sites;
    let ends = [SiteKind::Mine, SiteKind::Works]
        .map(|kind| sites.iter().position(|site| site.kind == kind).unwrap());
    let way = session
        .world
        .propose(End::Site(ends[0]), End::Site(ends[1]), &Style::OVER);
    way.unwrap().lay(&mut session).unwrap();
    let stops: Vec<_> = session.world.stations.keys().copied().map(stop).collect();
    add_train(&mut session, Engine::Tank, &[Wagon::Hopper; 3], &stops).unwrap();
    let double = |session: &mut Session| {
        let tracks = session.world.network.segments.values();
        let places: Vec<DVec2> = tracks
            .filter(|track| track.station.is_none())
            .map(|track| track.path.at(track.length() / 2.0).0)
            .collect();
        double_line(session, &places).unwrap();
    };
    let again = |session: &Session, version| {
        let mut record = session.record();
        record.version = version;
        Session::resume(record).map(|again| again.world.hash())
    };
    let run = |session: &mut Session, ticks| {
        for _ in 0..ticks {
            session.world.tick();
        }
    };

    // Its train stands at a platform when the second track is laid.
    let mut early = session.clone();
    double(&mut early);
    run(&mut early, MONTH);
    assert_eq!(again(&early, 8).unwrap(), early.world.hash());

    // Its train is on the way back, on what becomes the track for the other way.
    let home = stops[0].station;
    let is_back = |session: &Session| {
        let mut trains = session.world.trains.values();
        trains.all(|train| {
            let to = train.route[train.next].station;
            train.standing_at().is_none() && to == home
        })
    };
    while !is_back(&session) {
        run(&mut session, 1);
    }
    double(&mut session);
    run(&mut session, MONTH);
    assert_eq!(again(&session, 9).unwrap(), session.world.hash());
    let refused = again(&session, 8).unwrap_err();
    assert!(refused.contains("older version"), "{refused}");
}

/// Were the second track to end where the loops begin, signals would make one block of the rest.
#[test]
fn a_second_track_takes_the_place_of_loops_that_touch() {
    let (mut session, [west, east]) = busy_line(1);
    let at = spot(&session, 30.0);
    session
        .apply(Command::BuildLoop { at, left: true })
        .unwrap();
    let nodes = session.world.network.nodes.values();
    let is_shared = nodes.filter(|node| node.branches.len() == 4).count() == 1;
    assert!(is_shared, "the two loops do not touch");
    let second = session.world.remedy(west, east, Remedy::Second).unwrap();
    assert_eq!(second.gain.as_ref().unwrap().loops, 0);
    second.lay(&mut session).unwrap();
    let network = &session.world.network;
    for x in [-700.0, -300.0, 30.0, 700.0] {
        let track = &network.segments[&spot(&session, x).segment];
        assert!(track.running.is_some(), "single at {x}");
    }
}

/// A platform that is free may be the one that a train on the line needs to let the others by.
#[test]
fn a_train_that_would_lock_the_others_in_is_not_sold() {
    let (mut busy, ends) = busy_line(2);
    let (mut sold, mut refused) = (0, 0);
    for step in 0..80 {
        for _ in 0..97 {
            busy.world.tick();
        }
        let mut session = busy.clone();
        let mut stops = ends.map(stop);
        // As many as it takes, at both ends.
        for more in 0..6 {
            stops.rotate_left((step + more) % 2);
            match add_train(&mut session, Engine::Tank, &[Wagon::Hopper; 3], &stops) {
                Ok(_) => sold += 1,
                Err(Refusal::Closes) => refused += 1,
                Err(why) => assert_eq!(why, Refusal::StationBusy),
            }
            for _ in 0..150 {
                session.world.tick();
            }
        }
        for _ in 0..4 * MONTH {
            session.world.tick();
        }
        check_blocks(&session.world);
        let events = session.world.take_events();
        let is_locked = |event: &Event| matches!(event, Event::Locked { .. });
        let trains = session.world.trains.len();
        assert!(
            !events.iter().any(is_locked),
            "{trains} trains lock at step {step}"
        );
    }
    assert!(sold > 20 && refused > 20, "{sold} sold, {refused} refused");
}

/// Two trains never get past each other on a line without a loop, however much goes on beside it.
#[test]
fn a_line_without_a_loop_is_sold_one_train_also_where_a_busy_one_crosses_it() {
    let (mut session, ends) = busy_line(3);
    let second = session.world.remedy(ends[0], ends[1], Remedy::Second);
    second.unwrap().lay(&mut session).unwrap();
    for _ in 0..MONTH {
        session.world.tick();
    }
    assert!(session.world.orders.is_empty());
    // Somewhere between the signals there is room to cross.
    let across = (-60..60).step_by(4).find_map(|step| {
        let mut trial = session.clone();
        let mut ends = Vec::new();
        for y in [-500.0, 500.0] {
            let site = StationSite::Ground {
                at: DVec2::new(10.0 * f64::from(step), y),
                heading: std::f64::consts::FRAC_PI_2,
            };
            trial.apply(Command::BuildStation(site)).ok()?;
            ends.push(*trial.world.stations.last_key_value()?.0);
        }
        let (from, to) = (end(&trial.world, ends[0], 1), end(&trial.world, ends[1], 0));
        trial.apply(lay(from, to, 0.03)).ok()?;
        session = trial;
        Some(ends)
    });
    let across = across.expect("a place to cross");
    assert!(!session.world.network.diamonds.is_empty());
    let mut stops = [across[0], across[1]].map(stop);
    let mut buy = |session: &mut Session| {
        let bought = add_train(session, Engine::Tank, &[Wagon::Coach; 3], &stops);
        stops.reverse();
        bought
    };
    buy(&mut session).unwrap();
    assert_eq!(buy(&mut session), Err(Refusal::Closes));
}

/// What the surveyor says of a remedy is what then comes of it, give or take what the runs differ by.
#[test]
fn what_a_remedy_was_said_to_bring_is_what_it_brings() {
    let (mut session, [west, east]) = busy_line(3);
    for _ in 0..12 * MONTH {
        session.world.tick();
    }
    let profit_after = |mut session: Session, trains: usize, way: Option<&Proposal>| {
        let before = session.world.profit();
        let begun = session.world.tick;
        if let Some(way) = way {
            way.lay(&mut session).unwrap();
        }
        while session.world.tick < begun + MONTHS as u64 * MONTH {
            let is_time = session.world.tick.is_multiple_of(200);
            if is_time && session.world.orders.is_empty() && session.world.trains.len() < trains {
                let fleet = &way.unwrap().gain.as_ref().unwrap().then;
                let stops = [west, east].map(stop);
                let _ = add_train(&mut session, fleet.engine, &fleet.wagons, &stops);
            }
            session.world.tick();
        }
        (session.world.profit() - before) / MONTHS as i64
    };
    let left = profit_after(session.clone(), 0, None);
    let mut told = 0;
    for remedy in Remedy::ALL {
        let Ok(way) = session.world.remedy(west, east, remedy) else {
            continue;
        };
        told += 1;
        let gain = way.gain.as_ref().unwrap();
        let came = profit_after(session.clone(), gain.then.trains, Some(&way)) - left;
        let more = gain.more.as_ref().unwrap();
        let [least, most] = more.builds;
        assert!(least < more.least && most > more.most, "{more:?}");
        assert_eq!(more.hinge, Some(Hinge::Mill), "it carries ore");
        let leeway = (more.most - more.least).max(gain.monthly() / 4) + 300 * POUND;
        assert!(
            (came - gain.monthly()).abs() <= leeway,
            "{remedy:?}: said {}, came {came}, {:?}",
            gain.monthly(),
            more.trust()
        );
    }
    assert!(told > 0, "nothing was found for a busy line");
}

/// Another line to one of its towns takes people from a line, so a second track for it brings less. The
/// surveyor says so before that line is there.
#[test]
fn what_another_line_to_its_towns_would_take_is_said() {
    let town = |x: f64, y: f64| Site {
        people: 2_000,
        houses: vec![Building {
            at: DVec2::new(x, y),
            facing: DVec2::Y,
        }],
        ..site(SiteKind::Town, x, y)
    };
    let sites = vec![town(-1000.0, 90.0), town(1000.0, 90.0), town(1000.0, 900.0)];
    let mut session = Session::of(World::with(1, RICH, level(), sites));
    let ends = straight_line(&mut session);
    let at = spot(&session, -300.0);
    let build = Command::BuildLoop { at, left: true };
    session.apply(build).unwrap();
    let buy = |session: &mut Session, mut stops: [Stop; 2], trains: usize| {
        for _ in 0..trains {
            while add_train(session, Engine::Tank, &[Wagon::Coach; 4], &stops).is_err() {
                session.world.tick();
            }
            stops.reverse();
        }
    };
    buy(&mut session, ends.map(stop), 2);
    for _ in 0..12 * MONTH {
        session.world.tick();
    }
    let second = session.world.remedy(ends[0], ends[1], Remedy::Second);
    let second = second.unwrap();
    let gain = second.gain.as_ref().unwrap();
    let more = gain.more.as_ref().unwrap();
    assert_eq!(more.hinge, Some(Hinge::Towns));
    let spread = more.most - more.least;
    assert!(
        more.builds[0] < more.least - spread - 3_400 * POUND,
        "{more:?}"
    );
}
