//! What a company is founded to do: what counts for a charter and what does not, when it is met, and
//! which are offered on a map.
mod common;

use common::*;
use railhead_sim::autoplay::add_train;
use railhead_sim::cargo::{Cargo, Wagon};
use railhead_sim::charter::{Charter, DIVIDEND, Kind, OFFERED};
use railhead_sim::command::Command;
use railhead_sim::places::SiteKind;
use railhead_sim::replay::{OLDEST, Record, Session};
use railhead_sim::scenario::{Outcome, Scenario};
use railhead_sim::survey::POUND;
use railhead_sim::track::StationId;
use railhead_sim::train::Engine;
use railhead_sim::world::{Event, MONTH, World};

/// A company under `charter` with a level line between a town of `people` in the west and one in the
/// east, and a mine and works beside them.
fn company(charter: Charter, people: u32) -> (Session, [StationId; 2]) {
    let town = |x: f64| {
        let mut town = site(SiteKind::Town, x, 90.0);
        town.people = people;
        town
    };
    let sites = vec![
        town(-1000.0),
        town(1000.0),
        site(SiteKind::Mine, -1000.0, -90.0),
        site(SiteKind::Works, 1000.0, -90.0),
    ];
    let world = World::with(1, RICH.with(charter), level(), sites);
    let mut session = Session::of(world);
    let ends = straight_line(&mut session);
    (session, ends)
}

fn play(session: &mut Session, months: u64) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..months * MONTH {
        session.world.tick();
        events.extend(session.world.take_events());
    }
    events
}

#[test]
fn a_works_is_fed_by_what_reaches_it_and_nothing_else() {
    let charter = Charter::Feed {
        cargo: Cargo::Ore,
        place: 3,
        units: 100,
    };
    let (mut session, [west, east]) = company(charter, 1_500);
    let stops = [stop(west), stop(east)];
    let coaches = add_train(&mut session, Engine::Tank, &[Wagon::Coach; 3], &stops).unwrap();
    play(&mut session, 8);
    assert!(earned(&session.world) > 0);
    assert_eq!(session.world.standing().done, 0.0);
    session.apply(Command::SellTrain(coaches)).unwrap();

    add_train(&mut session, Engine::Goods, &[Wagon::Hopper; 6], &stops).unwrap();
    let mut events = Vec::new();
    while session.world.outcome == Outcome::Open {
        events.extend(play(&mut session, 1));
    }
    assert_eq!(session.world.outcome, Outcome::Won);
    let brought: u32 = events
        .iter()
        .filter_map(|event| match event {
            Event::Paid { load, counts, .. } => {
                assert_eq!(*counts, load.cargo == Cargo::Ore);
                counts.then_some(load.units)
            }
            _ => None,
        })
        .sum();
    assert_eq!(session.world.standing().done, f64::from(brought));
    assert!(brought >= 100);
}

#[test]
fn towns_are_joined_by_trains_that_are_fast_enough() {
    let done = |speed: u32| {
        let charter = Charter::Join {
            towns: [1, 0],
            people: 1_000_000,
            speed,
        };
        let (mut session, [west, east]) = company(charter, 1_500);
        let stops = [stop(west), stop(east)];
        add_train(&mut session, Engine::Express, &[Wagon::Coach; 2], &stops).unwrap();
        play(&mut session, 12);
        session.world.standing().done
    };
    assert!(done(40) > 0.0);
    assert_eq!(done(115), 0.0);
}

#[test]
fn a_company_in_debt_has_not_met_its_charter() {
    let charter = Charter::Dividend { profit: -POUND };
    let (mut session, _) = company(charter, 1_500);
    session.world.cash = -20_000 * POUND;
    session.world.books[0].earned[0] = 50_000 * POUND;
    play(&mut session, 2);
    assert_eq!(session.world.outcome, Outcome::Open);
    session.world.cash = 20_000 * POUND;
    play(&mut session, 1);
    assert_eq!(session.world.outcome, Outcome::Won);
}

#[test]
fn the_standing_tells_when_a_charter_is_met_at_this_pace() {
    let charter = Charter::Feed {
        cargo: Cargo::Ore,
        place: 3,
        units: 1_200,
    };
    let (mut session, [west, east]) = company(charter, 1_500);
    assert_eq!(session.world.standing().ahead, None);
    let stops = [stop(west), stop(east)];
    add_train(&mut session, Engine::Goods, &[Wagon::Hopper; 6], &stops).unwrap();
    play(&mut session, 14);
    let ahead = session.world.standing().ahead.expect("ore comes");
    let mut months = 0;
    while !session.world.standing().is_met() {
        play(&mut session, 1);
        months += 1;
    }
    assert!(
        (f64::from(months) - ahead).abs() < 0.35 * ahead + 3.0,
        "{months}, not {ahead}"
    );
}

#[test]
fn a_map_offers_different_charters_the_same_each_time() {
    let mut kinds = Vec::new();
    for seed in 1..=4 {
        let world = World::new(seed, Scenario::FIRST_PAYING_LINE);
        let charters = world.charters();
        assert!(
            (1..=OFFERED).contains(&charters.len()),
            "seed {seed}: {charters:?}"
        );
        assert_eq!(charters[0], Charter::Dividend { profit: DIVIDEND });
        for (index, charter) in charters.iter().enumerate() {
            let before = &charters[..index];
            assert!(before.iter().all(|other| other.name() != charter.name()));
            for place in charter.places() {
                assert!(place < world.sites.len());
            }
            kinds.push(charter.name());
        }
    }
    let world = World::new(4, Scenario::FIRST_PAYING_LINE);
    let drawn = [(); 2].map(|()| world.charter_of(Kind::Pit));
    assert_eq!(drawn[0], drawn[1]);
    kinds.sort_unstable();
    kinds.dedup();
    assert!(kinds.len() >= 3, "{kinds:?}");
}

#[test]
fn a_save_from_before_there_were_charters_goes_on_for_its_dividend() {
    let mut session = Session::new(2, Scenario::FIRST_PAYING_LINE);
    play(&mut session, 1);
    let mut written = serde_json::to_value(session.record()).unwrap();
    written["version"] = OLDEST.into();
    let cash = written["scenario"]["cash"].clone();
    written["scenario"] =
        serde_json::json!({ "cash": cash, "target": 400_000 * POUND, "years": 5 });
    let record: Record = serde_json::from_value(written).unwrap();
    let again = Session::resume(record).unwrap();
    let profit = 400_000 * POUND;
    assert_eq!(again.world.scenario.charter, Charter::Dividend { profit });
    assert_eq!(again.world.tick, MONTH);
    // Saved again it is one of this version.
    let kept: Record =
        serde_json::from_str(&serde_json::to_string(&again.record()).unwrap()).unwrap();
    assert_eq!(kept, again.record());
}
