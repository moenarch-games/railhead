//! A session as its seed and the commands given, which is what a save is.

use serde::{Deserialize, Serialize};

use crate::changeover;
use crate::command::Command;
use crate::scenario::Scenario;
use crate::survey::Refusal;
use crate::world::World;

/// Raised whenever the same commands no longer give the same session.
pub const VERSION: u32 = 12;
/// The oldest version whose commands still give the same session. Its companies had no charter but a
/// profit to make.
pub const OLDEST: u32 = 7;
/// The first version in which trains are set over when their line gets a second track. A session of an
/// older one goes on as long as none of its commands does anything else now.
const SETS_OVER: u32 = 9;
/// The first version in which the dispatcher thinks of the trains that can meet alone. A session of an
/// older one was played by the old rule up to where it was saved, and goes on by the new one.
const CIRCLES: u32 = 11;
/// The first version in which the dispatcher sees to it that all trains can go on for ever, not only
/// once. An older session goes on by that from where it was saved, too.
pub const FOR_EVER: u32 = 12;

/// Everything needed to play a session again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub version: u32,
    pub seed: u64,
    /// The hash of the land the session was played on. Two builds' land may differ for the same
    /// seed (worldgen#298), and the commands only make sense on their own.
    pub land: u64,
    pub scenario: Scenario,
    /// The ticks played.
    pub ticks: u64,
    /// The tick up to which it was played by the dispatcher's older rule.
    #[serde(default, skip_serializing_if = "is_never")]
    pub older_until: u64,
    /// The tick up to which the dispatcher looked only whether each train can go on once.
    #[serde(default, skip_serializing_if = "is_never")]
    pub once_until: u64,
    /// Every command that was accepted and the tick it was given at.
    pub commands: Vec<(u64, Command)>,
}

fn is_never(tick: &u64) -> bool {
    *tick == 0
}

/// A world and the record of how it came about.
#[derive(Clone, Debug)]
pub struct Session {
    pub world: World,
    commands: Vec<(u64, Command)>,
}

impl Session {
    #[must_use]
    pub fn new(seed: u64, scenario: Scenario) -> Self {
        Self::of(World::new(seed, scenario))
    }

    /// A session that begins with `world`. Its record can be played again only if the world is
    /// the one [`World::new`] makes.
    #[must_use]
    pub fn of(world: World) -> Self {
        Self {
            world,
            commands: Vec::new(),
        }
    }

    /// Applies `command` and records it.
    ///
    /// # Errors
    ///
    /// Why it is refused.
    pub fn apply(&mut self, command: Command) -> Result<(), Refusal> {
        self.world.apply(&command)?;
        self.commands.push((self.world.tick, command));
        Ok(())
    }

    #[must_use]
    pub fn record(&self) -> Record {
        Record {
            version: VERSION,
            seed: self.world.seed,
            land: self.world.land.hash(),
            scenario: self.world.scenario,
            ticks: self.world.tick,
            older_until: self.world.older_until,
            once_until: self.world.once_until,
            commands: self.commands.clone(),
        }
    }

    /// Plays `record` again up to where it was taken.
    ///
    /// # Errors
    ///
    /// Why the record does not belong to this version of the game.
    pub fn resume(record: Record) -> Result<Self, String> {
        if !(OLDEST..=VERSION).contains(&record.version) {
            return Err("the save is from another version of the game".into());
        }
        let mut session = Self::new(record.seed, record.scenario);
        if session.world.land.hash() != record.land {
            return Err(
                "the save was made on a different kind of machine, whose land differs".into(),
            );
        }
        session.world.older_until = if record.version < CIRCLES {
            record.ticks
        } else {
            record.older_until
        };
        session.world.once_until = if record.version < FOR_EVER {
            record.ticks
        } else {
            record.once_until
        };
        let is_older = record.version < SETS_OVER;
        for (tick, command) in record.commands {
            while session.world.tick < tick {
                session.step()?;
            }
            if is_older && changeover::is_other_now(&session.world, &command) {
                return Err("the save is from an older version of the game, in which its trains did otherwise on double track".into());
            }
            session
                .apply(command)
                .map_err(|refusal| format!("the save is damaged: {refusal}"))?;
        }
        while session.world.tick < record.ticks {
            session.step()?;
        }
        session.world.take_events();
        Ok(session)
    }

    fn step(&mut self) -> Result<(), String> {
        if !self.world.outcome.is_playing() {
            return Err("the save goes on after the game's end".into());
        }
        self.world.tick();
        Ok(())
    }
}
