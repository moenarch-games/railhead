//! The dispatcher sends no train into a lock, in games in which it once did: a scripted company's, as far
//! as its trains locked each other in under version 11.

use railhead_sim::replay::{Record, Session};
use railhead_sim::track::TrainId;
use railhead_sim::world::{Event, World};

const SECOND_TRACK: &str = include_str!("saves/1403-second-track.json");
const SIX_TRAINS: &str = include_str!("saves/1270-six-trains.json");
const TWO_LINES: &str = include_str!("saves/1501-two-lines.json");

fn read(saved: &str) -> Record {
    serde_json::from_str(saved).expect("a save")
}

/// Gives the commands of `record` again, from the first day by the rule of its version or by that of today,
/// and tells of what happened; `None` where the land of this machine differs.
fn play(record: &Record, by_today: bool) -> Option<(World, Vec<Event>)> {
    let new = Record {
        version: railhead_sim::replay::VERSION,
        once_until: if by_today { 0 } else { u64::MAX },
        ticks: 0,
        commands: Vec::new(),
        ..record.clone()
    };
    let mut world = match Session::resume(new) {
        Ok(session) => session.world,
        Err(why) => {
            assert!(why.contains("machine"), "{why}");
            return None;
        }
    };
    let mut events = Vec::new();
    let mut commands = record.commands.iter().peekable();
    while world.tick < record.ticks {
        while let Some((_, command)) = commands.next_if(|(tick, _)| *tick == world.tick) {
            world.apply(command).expect("as it was given");
        }
        assert!(world.outcome.is_playing(), "at tick {}", world.tick);
        world.tick();
        events.extend(world.take_events());
    }
    Some((world, events))
}

fn locked(events: &[Event]) -> Vec<&Vec<TrainId>> {
    let locked = events.iter().filter_map(|event| match event {
        Event::Locked { trains } => Some(trains),
        _ => None,
    });
    locked.collect()
}

/// Six trains on a single line with three loops. Each could go on once more when the one went that closed
/// the line for all.
#[test]
fn trains_go_on_only_where_all_can_for_ever() {
    let record = read(SIX_TRAINS);
    let Some((before, events)) = play(&record, false) else {
        return;
    };
    assert_eq!(locked(&events).len(), 1);
    let (now, events) = play(&record, true).expect("the same land");
    assert_eq!(locked(&events), Vec::<&Vec<TrainId>>::new());
    let earned = |world: &World| -> i64 {
        let trains = world.trains.values();
        trains.map(|train| train.total.earned).sum()
    };
    assert!(earned(&now) > earned(&before));
}

/// Three trains on a line and four on another that it crosses on the level: the seven together can stand in
/// more ways than the dispatcher looks at, those of one line cannot.
#[test]
fn a_line_that_is_crossed_by_another_is_seen_through() {
    let Some((_, events)) = play(&read(TWO_LINES), true) else {
        return;
    };
    assert_eq!(locked(&events), Vec::<&Vec<TrainId>>::new());
}

/// A second track that is laid while a train has passed the points of a station sets it before the
/// platform that another has yet to leave. It is laid once that is over.
#[test]
fn a_second_track_waits_until_it_shuts_no_train_in() {
    let record = read(SECOND_TRACK);
    let Some((_, events)) = play(&record, false) else {
        return;
    };
    assert!(!locked(&events).is_empty());
    let is_laid = |event: &Event| matches!(event, Event::Laid { .. });
    assert!(!events.iter().any(is_laid), "it was laid at once");
    let (now, events) = play(&record, true).expect("the same land");
    assert_eq!(locked(&events), Vec::<&Vec<TrainId>>::new());
    assert!(events.iter().any(is_laid), "it was ordered, and laid");
    assert!(now.orders.is_empty());
}

/// A game of version 11 is the same when it is loaded, and goes on by today's rule from there.
#[test]
fn an_older_game_is_as_it_was_left_and_goes_on_without_a_lock() {
    let record = read(SIX_TRAINS);
    let Some((world, _)) = play(&record, false) else {
        return;
    };
    let session = Session::resume(record.clone()).expect("the same land");
    assert_eq!(session.world.hash(), world.hash());
    // It is saved as a game of today, with the tick up to which it was played otherwise.
    let saved = session.record();
    assert_eq!(saved.once_until, record.ticks);
    let again = Session::resume(saved).expect("it was just saved");
    assert_eq!(again.world.hash(), world.hash());
}

/// What the dispatcher remembers of its searches saves time and decides nothing: a copy, which begins
/// without it, goes on the same.
#[test]
fn a_copy_goes_on_as_the_game_it_was_made_of() {
    let Some((mut world, _)) = play(&read(SIX_TRAINS), true) else {
        return;
    };
    let end = world.tick + 2_400;
    while world.tick < end {
        let mut copy = world.clone();
        for _ in 0..300 {
            world.tick();
            copy.tick();
        }
        assert_eq!(copy.hash(), world.hash(), "at tick {}", world.tick);
    }
}
