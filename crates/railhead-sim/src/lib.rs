//! Railhead's simulation: what is true about the land, the railway and the company. It draws
//! nothing and reads no input.
//!
//! [`world::World`] is the whole state of a session. It changes in two ways only: a tick passes
//! ([`world::World::tick`]), or a player's [`command::Command`] is applied. The same seed and the
//! same commands at the same ticks give the same state, which is what saves, replays and tests
//! rest on ([`replay::Session`]).

pub mod autoplay;
pub mod bridge;
pub mod build;
pub mod cargo;
pub mod changeover;
pub mod charter;
pub mod command;
pub mod compare;
pub mod crossing;
pub mod dispatch;
pub mod double;
pub mod errand;
pub mod forecast;
pub mod foresee;
pub mod geometry;
pub mod hash;
pub mod hills;
pub mod places;
pub mod range;
pub mod replay;
mod river;
pub mod savings;
pub mod scenario;
pub mod service;
pub mod signal;
pub mod survey;
pub mod surveyor;
pub mod terrain;
pub mod track;
pub mod traffic;
pub mod train;
pub mod tunnel;
pub mod world;
