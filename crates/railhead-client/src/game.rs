//! The game as the player holds it: the session, the camera, the tool in hand and what is chosen.
//! It knows nothing of the window or the GPU, so tests can play it.
use std::time::Duration;

use glam::{DVec2, DVec3, Vec2};
use railhead_sim::cargo::Wagon;
use railhead_sim::command::{Anchor, Command, Course, PLATFORM, Plan, StationSite};
use railhead_sim::compare::Comparison;
use railhead_sim::crossing::Crossing;
use railhead_sim::double::Crossover;
use railhead_sim::foresee::{Cure, Jam, Lookout};
use railhead_sim::geometry::{perp, turned};
use railhead_sim::places::SiteKind;
use railhead_sim::replay::{FOR_EVER, Record, Session};
use railhead_sim::savings::Savings;
use railhead_sim::scenario::{Outcome, Scenario};
use railhead_sim::signal::{Post, SignalKind};
use railhead_sim::survey::{MAX_EARTH, Money, POUND, Refusal};
use railhead_sim::surveyor::End;
use railhead_sim::track::{Network, Segment, SegmentId, Spot, StationId, TrainId};
use railhead_sim::traffic::Bore;
use railhead_sim::train::{
    ENGINE_LENGTH, Engine, Stop, TICKS_PER_SECOND, Train, WAGON_LENGTH, Why,
};
use railhead_sim::tunnel::Through;
use railhead_sim::world::{Event, MONTH, REACH, World};
use web_time::Instant;

use crate::camera::{Camera, FIELD};
use crate::charter;
use crate::controls::Controls;
use crate::store;
use crate::surveyor::Enquiry;
use crate::traffic;
use crate::tunnels::{course_of, course_planned};
use crate::ui::{BRASS, GREEN, PAPER, RED};
use crate::view::{Mark, signal_place};

/// The months on the calendar.
pub const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
/// The speeds the game can run at; the first is the pause.
pub const SPEEDS: [u32; 4] = [0, 1, 3, 8];
/// The gradient limits the surveyor can be given.
pub const GRADIENTS: [f64; 5] = [0.01, 0.02, 0.03, 0.04, 0.06];
/// Ticks one frame may catch up with; a slower machine runs a slower game.
const MOST_TICKS: u32 = 24;
/// How much of a line gets its second track where not all of it does, and how far apart signals
/// stand that are placed in a row.
pub const STRETCH: f64 = 600.0;
pub const EVERY: f64 = 300.0;
/// How much the end of a piece of track goes up or down at once.
pub const LIFT_STEP: f64 = 2.0;
/// What a plan that can be built is marked in, one there is no money for, and the way round a hill.
const DEAR: u32 = 0xe6a33e;
const ROUND: u32 = 0xd8d2c0;
/// The tunnels there are, while something is built.
const UNDER: u32 = 0xc9b58a;
const PLANNED: u32 = 0x9be07a;
/// How much of a frame goes into looking ahead whether trains will lock each other in.
const FORESEES: Duration = Duration::from_millis(4);
/// Seconds between saves.
const SAVE_EVERY: f64 = 15.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Look,
    /// Asks for the ways between two places.
    Survey,
    Track,
    Station,
    Loop,
    /// A second track beside one that is there.
    Second,
    Crossover,
    Signal,
    Remove,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chosen {
    Site(usize),
    Station(StationId),
    Train(TrainId),
    Tunnel(Bore),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// The first page: which map to play.
    Title,
    /// What the company is founded for, over the map.
    Charter,
    Play,
    Help,
}

/// What the pointer did since the last frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pointer {
    pub at: Vec2,
    /// Dragged with the left or middle button, and with the right one.
    pub drag: Vec2,
    pub swing: Vec2,
    /// Pressed and let go without dragging: the left button, the right one.
    pub click: bool,
    pub back: bool,
    pub wheel: f32,
}

/// Money or news shown over a place on the map for a moment.
#[derive(Clone, Debug)]
pub struct Floating {
    pub at: DVec3,
    pub text: String,
    pub age: f32,
}

#[derive(Clone, Debug)]
pub struct Notice {
    pub text: String,
    pub color: u32,
    pub age: f32,
}

/// How the tools build.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// The index into [`GRADIENTS`].
    pub gradient: usize,
    /// Whether new track is double, and how it gets past other track.
    pub double: bool,
    pub crossing: Crossing,
    /// How new track gets past hills, and how far above or below the ground it ends.
    pub course: Course,
    /// Whether a second track is laid all along the line.
    pub whole: bool,
    pub shape: Crossover,
    pub signal: SignalKind,
    /// Whether signals are placed in a row all along the line.
    pub row: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            gradient: 2,
            double: false,
            crossing: Crossing::Over,
            course: Course::default(),
            whole: true,
            shape: Crossover::Both,
            signal: SignalKind::Block,
            row: false,
        }
    }
}

pub struct Game {
    pub session: Session,
    pub camera: Camera,
    pub page: Page,
    /// The index into [`SPEEDS`], and the one to go back to after a pause.
    pub speed: usize,
    pub resume: usize,
    pub tool: Tool,
    pub chosen: Option<Chosen>,
    /// Where the next piece of track begins.
    pub start: Option<Anchor>,
    pub settings: Settings,
    /// The direction of the next station, radians from east towards south.
    pub heading: f64,
    /// Whether the blocks and the figures of the traffic are shown.
    pub traffic: bool,
    /// The train being put together.
    pub engine: Engine,
    pub wagon: Wagon,
    pub wagons: usize,
    /// The stops of the chosen train while they are being changed.
    pub route: Option<(TrainId, Vec<Stop>)>,
    /// The engine and the number of wagons looked at for the chosen train, instead of its own.
    pub refit: Option<(TrainId, Engine, usize)>,
    /// What a click on the map would do now.
    pub plan: Option<(Command, Result<Plan, Refusal>)>,
    /// A plan there is no money for yet, to be looked at all the same.
    pub dear: Option<Plan>,
    /// What the planned tunnel saves, once the pointer rests.
    pub compared: Option<Comparison>,
    /// What the planned track saves the trains there are, once the pointer rests.
    pub saves: Option<Savings>,
    /// Where the surveyor is to begin, and what it was asked.
    pub from: Option<End>,
    pub enquiry: Option<Enquiry>,
    /// The train the camera goes along with.
    pub follow: Option<TrainId>,
    pub notices: Vec<Notice>,
    /// Whether trains will lock each other in.
    pub lookout: Lookout,
    /// The trains it was last told of, so that the same news sounds once.
    warned: Vec<TrainId>,
    /// The trains that are to be sold when they next stand in a station.
    pub leaving: Vec<TrainId>,
    /// For how many ticks a second track has been ordered and not laid.
    ordered: u64,
    pub floating: Vec<Floating>,
    pub sounds: Vec<&'static str>,
    /// The seed the title page offers.
    pub seed: u64,
    pub has_save: bool,
    /// The charters offered on this map, and the one that is looked at.
    pub charters: charter::Offers,
    pub looked_at: Option<usize>,
    /// Whether the charter's panel is open.
    pub shows_charter: bool,
    /// The company's end has been seen and played past.
    pub acknowledged: bool,
    /// The map was exchanged since the view last asked.
    pub replaced: bool,
    /// The part of a tick already waited for.
    rest: f64,
    unsaved: f64,
}

impl Game {
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let session = Session::new(seed, Scenario::FIRST_PAYING_LINE);
        let camera = first_look(&session);
        Self {
            charters: charter::Offers::default(),
            looked_at: None,
            shows_charter: false,
            session,
            camera,
            page: Page::Title,
            speed: 1,
            resume: 1,
            tool: Tool::Look,
            chosen: None,
            start: None,
            settings: Settings::default(),
            heading: 0.0,
            traffic: false,
            engine: Engine::Tank,
            wagon: Wagon::Hopper,
            wagons: 4,
            route: None,
            refit: None,
            plan: None,
            dear: None,
            compared: None,
            saves: None,
            from: None,
            enquiry: None,
            follow: None,
            notices: Vec::new(),
            lookout: Lookout::default(),
            warned: Vec::new(),
            leaving: Vec::new(),
            ordered: 0,
            floating: Vec::new(),
            sounds: Vec::new(),
            seed,
            has_save: store::saved_game().is_some(),
            acknowledged: false,
            replaced: false,
            rest: 0.0,
            unsaved: 0.0,
        }
    }

    /// Shows the map of `seed`, a new game.
    pub fn show_map(&mut self, seed: u64) {
        *self = Self {
            replaced: true,
            has_save: self.has_save,
            ..Self::new(seed)
        };
    }

    /// Goes on with the saved game.
    pub fn go_on(&mut self) {
        if let Some(record) = store::saved_game() {
            self.go_on_with(record);
        }
    }

    fn go_on_with(&mut self, record: Record) {
        let is_older = record.version < FOR_EVER;
        match Session::resume(record) {
            Ok(session) => {
                self.show_map(session.world.seed);
                self.acknowledged = session.world.outcome != Outcome::Open;
                self.lookout.look(&session.world);
                self.session = session;
                self.page = Page::Play;
                self.speed = 0;
                self.tell("Your company as you left it. The game is paused.", PAPER);
                if is_older {
                    self.tell(
                        "New since you saved: a train waits where it would lock others in.",
                        PAPER,
                    );
                }
            }
            Err(why) => {
                self.has_save = false;
                self.tell(&format!("The saved game cannot go on: {why}"), RED);
            }
        }
    }

    /// Shows the charters, and the whole map under them.
    pub fn show_charters(&mut self) {
        self.page = Page::Charter;
        self.looked_at = None;
        self.charters.begin();
        self.camera = whole_look(&self.session);
    }

    /// Founds the company under the charter that was picked.
    pub fn found(&mut self, index: usize) {
        let charter = self.charters.drawn[index];
        self.session.world.take_charter(charter);
        self.camera = first_look(&self.session);
        self.looked_at = None;
        self.page = Page::Play;
        let asks = charter::asks(&self.session.world, &charter);
        let last = charter::last_month(&self.session.world);
        self.tell(&format!("{asks} by {last}."), GREEN);
    }

    pub fn tell(&mut self, text: &str, color: u32) {
        self.notices.retain(|notice| notice.text != text);
        self.notices.push(Notice {
            text: text.into(),
            color,
            age: 0.0,
        });
        if self.notices.len() > 5 {
            self.notices.remove(0);
        }
    }

    /// Gives a command; a refusal is told to the player.
    pub fn give(&mut self, command: Command) -> bool {
        let orders = self.session.world.orders.len();
        match self.session.apply(command) {
            Ok(()) => {
                self.sounds.push("built");
                self.lookout.look(&self.session.world);
                if self.session.world.orders.len() > orders {
                    self.tell("Ordered: laid once it is in no train's way.", BRASS);
                }
                self.unsaved += SAVE_EVERY / 4.0;
                true
            }
            Err(refusal) => {
                self.sounds.push("refused");
                self.tell(&refusal.to_string(), RED);
                false
            }
        }
    }

    pub fn take_tool(&mut self, tool: Tool) {
        self.tool = tool;
        self.start = None;
        self.from = None;
        self.enquiry = None;
        self.plan = None;
        if tool != Tool::Look {
            self.chosen = None;
            self.route = None;
        }
    }

    pub fn set_speed(&mut self, speed: usize) {
        if speed != 0 {
            self.resume = speed;
        }
        self.speed = speed;
    }

    /// Lets `seconds` pass, at the chosen speed. Returns the game seconds that did.
    pub fn pass(&mut self, seconds: f64) -> f64 {
        for notice in &mut self.notices {
            notice.age += seconds as f32;
        }
        self.notices.retain(|notice| notice.age < 9.0);
        for floating in &mut self.floating {
            floating.age += seconds as f32;
        }
        self.floating.retain(|floating| floating.age < 2.5);
        self.survey_on(seconds);
        self.foresee();
        if self.page == Page::Charter {
            self.charters.go_on(&self.session.world);
        }
        let ended = self.session.world.outcome != Outcome::Open && !self.acknowledged;
        if self.page != Page::Play || ended || self.speed == 0 {
            return 0.0;
        }
        self.rest += seconds * f64::from(SPEEDS[self.speed] * TICKS_PER_SECOND);
        let ticks = (self.rest as u32).min(MOST_TICKS);
        self.rest = (self.rest - f64::from(ticks)).min(1.0);
        for _ in 0..ticks {
            if !self.session.world.outcome.is_playing() {
                break;
            }
            self.session.world.tick();
            for event in self.session.world.take_events() {
                self.lookout.hear(&self.session.world, &event);
                self.hear(&event);
            }
            self.sell_leaving();
            self.mind_orders();
        }
        self.unsaved += seconds;
        if self.unsaved > SAVE_EVERY {
            self.save();
        }
        self.go_along();
        f64::from(ticks) / f64::from(TICKS_PER_SECOND)
    }

    /// Looks a bit further ahead whether trains will lock each other in.
    fn foresee(&mut self) {
        let begun = Instant::now();
        while self.lookout.go_on(&self.session.world) && begun.elapsed() < FORESEES {}
        let Some(jam) = self.lookout.jam() else {
            if !self.lookout.is_looking() {
                self.warned.clear();
            }
            return;
        };
        if !jam.trains.iter().any(|id| self.warned.contains(id)) {
            self.sounds.push("news");
        }
        self.warned.clone_from(&jam.trains);
    }

    /// Opens the panel of a train and goes there.
    pub fn show_train(&mut self, id: TrainId) {
        let Some(train) = self.session.world.trains.get(&id) else {
            return;
        };
        let (leg, along) = train.locate(&self.session.world.network, train.front);
        let segment = &self.session.world.network.segments[&leg.segment];
        let at = segment.path.at(along).0;
        self.camera.wanted = (at, self.camera.wanted.1.min(420.0));
        self.take_tool(Tool::Look);
        if self.follow.is_some() {
            self.set_follow(Some(id));
        }
        self.chosen = Some(Chosen::Train(id));
        self.route = None;
    }

    /// Says that a second track that was ordered is still not laid: after a month, and every six more.
    fn mind_orders(&mut self) {
        if self.session.world.orders.is_empty() {
            self.ordered = 0;
            return;
        }
        self.ordered += 1;
        if self.ordered % (6 * MONTH) == MONTH {
            self.sounds.push("news");
            self.tell(
                "The second track still waits: as the trains stand, it would be in their way.",
                BRASS,
            );
        }
    }

    /// Sells the trains that were to go once they stand in a station.
    fn sell_leaving(&mut self) {
        let trains = &self.session.world.trains;
        self.leaving.retain(|id| trains.contains_key(id));
        let stands = |id: &TrainId| trains[id].standing_at().is_some();
        if let Some(index) = self.leaving.iter().position(stands) {
            let id = self.leaving.remove(index);
            let name = trains[&id].name.clone();
            if self.give(Command::SellTrain(id)) {
                self.tell(&format!("{name} is sold."), GREEN);
            }
        }
    }

    /// Keeps the camera over the train it follows, through tunnels too.
    pub fn go_along(&mut self) {
        let Some(train) = self
            .follow
            .and_then(|id| self.session.world.trains.get(&id))
        else {
            self.follow = None;
            return;
        };
        let middle = (train.front - train.length() / 2.0).max(0.0);
        let (leg, along) = train.locate(&self.session.world.network, middle);
        let segment = &self.session.world.network.segments[&leg.segment];
        self.camera.wanted.0 = segment.path.at(along).0;
    }

    /// Follows the train or lets it go.
    pub fn set_follow(&mut self, train: Option<TrainId>) {
        self.follow = train;
        if train.is_some() {
            self.go_along();
            self.camera.wanted.1 = self.camera.wanted.1.min(320.0);
        }
    }

    /// How far into the next tick the game is, for drawing between two.
    #[must_use]
    pub fn ahead(&self) -> f64 {
        self.rest.clamp(0.0, 1.0)
    }

    pub fn save(&mut self) {
        self.unsaved = 0.0;
        if self.session.world.tick == 0 && self.session.world.network.segments.is_empty() {
            return;
        }
        match store::save_game(&self.session.record()) {
            Ok(()) => self.has_save = true,
            Err(why) => self.tell(&format!("The game could not be saved: {why}"), RED),
        }
    }

    fn hear(&mut self, event: &Event) {
        let world = &self.session.world;
        match event {
            Event::Paid {
                load,
                money,
                counts,
                ..
            } => {
                if let Some(station) = world.stations.get(&load.to) {
                    let at = DVec3::new(
                        station.at.x,
                        world.land.height(station.at) + 22.0,
                        station.at.y,
                    );
                    self.floating.push(Floating {
                        at,
                        text: format!(
                            "+{} {}{}",
                            pounds(*money),
                            load.cargo.name().to_lowercase(),
                            if *counts { ", for the charter" } else { "" }
                        ),
                        age: 0.0,
                    });
                }
                self.sounds.push("paid");
            }
            Event::Departed { .. } => self.sounds.push("depart"),
            Event::Stuck { train, hold } => {
                let name = |id: &TrainId| {
                    let train = world.trains.get(id);
                    train.map_or("another train", |train| &train.name)
                };
                let other = hold.by.as_ref().map_or("another train", name);
                let why = match hold.why {
                    Why::Held => format!("has waited long for {other}, which is ahead of it."),
                    Why::Oncoming => {
                        format!("waits for {other} to come by. A second track lets both run.")
                    }
                    Why::Closing => format!("waits so as not to close the way for {other}."),
                    Why::Shut => format!("would shut {other} in if it went on, and stays."),
                    Why::NoWay => "finds no track to its next stop.".into(),
                    Why::Barred => "finds its way closed: signals there face one way only.".into(),
                };
                let text = format!("{} {why}", name(train));
                self.tell(&text, BRASS);
            }
            // What is said of it stands over the tools until it is seen to.
            Event::Locked { .. } => self.sounds.push("news"),
            Event::InDebt { months_left } => {
                let text =
                    format!("The company is in debt: {months_left} months left to get out of it.");
                self.sounds.push("news");
                self.tell(&text, RED);
            }
            Event::Laid { .. } => {
                self.sounds.push("built");
                self.tell("The train has gone on: the second track is laid.", GREEN);
            }
            Event::NotLaid { why, .. } => {
                let text = format!("The second track that was ordered is not laid: {why}.");
                self.sounds.push("news");
                self.tell(&text, RED);
            }
            Event::Grown { site } => {
                let site = &world.sites[*site];
                let more = (site.service.custom - 1.0) * 100.0;
                let text = match site.kind {
                    SiteKind::Town => format!(
                        "{} grows: {:.0} people live there now, and more of them travel.",
                        site.name,
                        site.population()
                    ),
                    _ => format!("{} is well served and sends {more:.0}% more.", site.name),
                };
                self.tell(&text, GREEN);
            }
            Event::Neglected { site } => {
                let text = format!(
                    "{} loses custom: too little of what it sends is fetched.",
                    world.sites[*site].name
                );
                self.tell(&text, BRASS);
            }
            Event::NewYear { year, profit } => {
                let text = format!(
                    "{} brought {} of operating profit.",
                    year - 1,
                    pounds(*profit)
                );
                self.sounds.push("news");
                self.tell(&text, if *profit > 0 { GREEN } else { RED });
                if self.session.world.outcome == Outcome::Open {
                    let (text, color) = charter::course(&self.session.world);
                    self.tell(&format!("The charter, {text}."), color);
                }
            }
            Event::Ended(_) => {
                self.sounds.push("news");
                self.save();
            }
        }
    }

    /// The keys.
    pub fn keys(&mut self, controls: &Controls, seconds: f64) {
        let over = |less, more| controls.axis(less, more) * seconds;
        let pan = DVec2::new(over("west", "east"), over("south", "north"));
        if pan != DVec2::ZERO {
            self.follow = None;
        }
        self.camera.pan(pan * self.camera.distance * 0.9);
        self.camera.turn(over("turn_left", "turn_right") * 1.6, 0.0);
        let nearer = over("nearer", "farther");
        if nearer != 0.0 {
            self.camera.zoom((nearer * 1.6).exp(), None);
        }
        if controls.pressed("help") {
            self.page = match self.page {
                Page::Help => Page::Play,
                Page::Play => Page::Help,
                before => before,
            };
        }
        if self.page != Page::Play {
            if controls.pressed("cancel") {
                self.page = match self.page {
                    Page::Help => Page::Play,
                    Page::Charter => Page::Title,
                    before => before,
                };
            }
            return;
        }
        for (action, tool) in [
            ("survey", Tool::Survey),
            ("track", Tool::Track),
            ("station", Tool::Station),
            ("loop", Tool::Loop),
            ("second", Tool::Second),
            ("crossover", Tool::Crossover),
            ("signal", Tool::Signal),
            ("remove", Tool::Remove),
        ] {
            if controls.pressed(action) {
                self.take_tool(if self.tool == tool { Tool::Look } else { tool });
            }
        }
        for (speed, action) in [(1, "speed_1"), (2, "speed_2"), (3, "speed_3")] {
            if controls.pressed(action) {
                self.set_speed(speed);
            }
        }
        if controls.pressed("pause") {
            self.set_speed(if self.speed == 0 { self.resume } else { 0 });
        }
        if controls.pressed("gradient") {
            self.settings.gradient = (self.settings.gradient + 1) % GRADIENTS.len();
        }
        if controls.pressed("rotate") {
            self.change();
        }
        if controls.pressed("option") {
            match self.tool {
                Tool::Track => self.settings.double ^= true,
                Tool::Second => self.settings.whole ^= true,
                Tool::Signal => self.settings.row ^= true,
                _ => {}
            }
        }
        if self.tool == Tool::Track {
            if controls.pressed("hill") {
                self.settings.course.through = match self.settings.course.through {
                    Through::Auto => Through::Tunnel,
                    Through::Tunnel => Through::Open,
                    Through::Open => Through::Auto,
                };
            }
            for (action, by) in [("lower", -LIFT_STEP), ("raise", LIFT_STEP)] {
                if controls.pressed(action) {
                    let lift = &mut self.settings.course.lift;
                    let most = MAX_EARTH - 1.0;
                    *lift = Some((lift.unwrap_or(0.0) + by).clamp(-most, most));
                }
            }
        }
        if controls.pressed("follow")
            && let Some(Chosen::Train(id)) = self.chosen
        {
            self.set_follow((self.follow != Some(id)).then_some(id));
        }
        if controls.pressed("traffic") {
            self.traffic ^= true;
        }
        if controls.pressed("cancel") {
            self.step_back();
        }
    }

    /// Turns what is in hand, or takes the next kind of it.
    fn change(&mut self) {
        match self.tool {
            Tool::Station => {
                self.heading = (self.heading + 15f64.to_radians()) % std::f64::consts::PI;
            }
            Tool::Track => {
                self.settings.crossing = match self.settings.crossing {
                    Crossing::Level => Crossing::Over,
                    Crossing::Over => Crossing::Level,
                }
            }
            Tool::Crossover => {
                self.settings.shape = match self.settings.shape {
                    Crossover::Both => Crossover::Out,
                    Crossover::Out => Crossover::In,
                    Crossover::In => Crossover::Both,
                }
            }
            Tool::Signal => {
                self.settings.signal = match self.settings.signal {
                    SignalKind::Block => SignalKind::Junction,
                    SignalKind::Junction => SignalKind::Block,
                }
            }
            _ => {}
        }
    }

    /// Drops what was begun: first the piece of track, then the tool, then what is chosen.
    fn step_back(&mut self) {
        if self.start.take().is_none()
            && self.from.take().is_none()
            && self.enquiry.take().is_none()
        {
            if self.tool == Tool::Look {
                self.chosen = None;
                self.route = None;
            } else {
                self.take_tool(Tool::Look);
            }
        }
        self.plan = None;
    }

    /// The pointer over the map; `covered` if a panel is under it.
    pub fn point(&mut self, pointer: &Pointer, size: Vec2, covered: bool) {
        let ground = |game: &Self, pixel: Vec2| {
            let (origin, ray) = game.camera.ray(pixel, size);
            game.session.world.land.cast(origin, ray)
        };
        if pointer.drag != Vec2::ZERO
            && let (Some(from), Some(to)) = (
                ground(self, pointer.at - pointer.drag),
                ground(self, pointer.at),
            )
        {
            // The ground stays under the pointer. Near the horizon it would fly.
            self.follow = None;
            let by = (from - to).clamp_length_max(self.camera.distance * 0.3);
            self.camera.wanted.0 += by;
            self.camera.focus += by;
            self.camera.pan(DVec2::ZERO);
        }
        let swing = pointer.swing.as_dvec2() * 0.005;
        self.camera.turn(-swing.x, swing.y);
        if covered {
            self.plan = None;
            return;
        }
        let under = ground(self, pointer.at);
        if pointer.wheel != 0.0 {
            self.camera
                .zoom((-0.16 * f64::from(pointer.wheel)).exp(), under);
        }
        if self.page != Page::Play {
            return;
        }
        if pointer.back {
            self.step_back();
        }
        let Some(at) = under else {
            self.plan = None;
            return;
        };
        if self.tool == Tool::Look {
            if pointer.click {
                self.choose(self.find(at));
            }
            return;
        }
        if self.tool == Tool::Survey {
            if pointer.click {
                self.ask_surveyor(at);
            }
            return;
        }
        let command = self.intent(at);
        let before = self.plan.take().map(|(command, _)| command);
        self.plan = command.map(|command| {
            let plan = self.session.world.plan(&command);
            match (command, plan) {
                // The other track may lie on the side the pointer is not on.
                (Command::BuildCrossover { at, left, shape }, Err(Refusal::NoTrackBeside)) => {
                    let left = !left;
                    let command = Command::BuildCrossover { at, left, shape };
                    let plan = self.session.world.plan(&command);
                    (command, plan)
                }
                planned => planned,
            }
        });
        self.weigh(before.as_ref());
        if pointer.click {
            self.act(at);
        }
    }

    /// Works out what goes beyond the plan: how it looks if there is no money for it, and what a
    /// tunnel saves. That takes some surveys, so it waits until the command is the one `before`.
    fn weigh(&mut self, before: Option<&Command>) {
        let world = &self.session.world;
        let Some((command, plan)) = &self.plan else {
            self.dear = None;
            self.compared = None;
            self.saves = None;
            return;
        };
        let is_dear = matches!(plan, Err(Refusal::TooExpensive { .. }));
        self.dear = is_dear.then(|| world.survey(command).ok()).flatten();
        if before != Some(command) {
            self.compared = None;
            self.saves = None;
        } else if self.compared.is_none() && self.saves.is_none() {
            self.compared = world.compare(command);
            let is_track = matches!(command, Command::LayTrack { .. });
            let plan = plan.as_ref().ok().or(self.dear.as_ref());
            self.saves = plan
                .filter(|_| is_track)
                .and_then(|plan| world.savings(plan));
        }
    }

    /// How near on the ground the pointer has to be to something to mean it.
    fn grasp(&self) -> f64 {
        (self.camera.distance * 0.016).clamp(9.0, 34.0)
    }

    /// What `at` means for laying track: a track's end, a place along a track, or the ground.
    fn anchor(&self, at: DVec2) -> Anchor {
        let network = &self.session.world.network;
        if let Some(node) = network.nearest_node(at, self.grasp()) {
            return Anchor::Node(node);
        }
        // Track in a tunnel is none one could join; a line may cross over it.
        network
            .nearest(at, self.grasp() * 0.7)
            .filter(|spot| !network.segments[&spot.segment].is_tunnel(spot.along))
            .map_or(Anchor::Ground(at), Anchor::Track)
    }

    /// The place of an anchor.
    fn place(&self, anchor: Anchor) -> Option<DVec2> {
        let network = &self.session.world.network;
        match anchor {
            Anchor::Ground(at) => Some(at),
            Anchor::Node(id) => Some(network.nodes.get(&id)?.at),
            Anchor::Track(spot) => Some(network.segments.get(&spot.segment)?.path.at(spot.along).0),
        }
    }

    fn spot(&self, at: DVec2) -> Option<Spot> {
        self.session.world.network.nearest(at, self.grasp())
    }

    /// The command a click at `at` would give with the tool in hand.
    fn intent(&self, at: DVec2) -> Option<Command> {
        match self.tool {
            Tool::Look | Tool::Survey => None,
            Tool::Track => Some(Command::LayTrack {
                from: self.start?,
                to: self.anchor(at),
                gradient: GRADIENTS[self.settings.gradient],
                crossing: self.settings.crossing,
                double: self.settings.double,
                course: self.settings.course,
            }),
            Tool::Station => Some(Command::BuildStation(
                match self.spot(at).filter(|spot| {
                    let segment = self.segment(spot.segment);
                    segment.is_some_and(|segment| !segment.is_tunnel(spot.along))
                }) {
                    Some(spot) => StationSite::Track(spot),
                    None => StationSite::Ground {
                        at,
                        heading: self.heading,
                    },
                },
            )),
            Tool::Loop => {
                let (at, left) = self.beside(at)?;
                Some(Command::BuildLoop { at, left })
            }
            Tool::Second => {
                let (at, left) = self.beside(at)?;
                Some(Command::LaySecond {
                    at,
                    left,
                    reach: (!self.settings.whole).then_some(STRETCH),
                    sign: Vec::new(),
                })
            }
            Tool::Crossover => {
                let (at, left) = self.beside(at)?;
                let shape = self.settings.shape;
                Some(Command::BuildCrossover { at, left, shape })
            }
            Tool::Signal => self.signal_at(at),
            Tool::Remove => {
                let spot = self.spot(at);
                let off = spot.and_then(|spot| Some(self.place(Anchor::Track(spot))?.distance(at)));
                let post = self.post_near(at, |_| true);
                Some(match (post, off) {
                    // The pointer is on the signal, not on the track beside it.
                    (Some((post, far)), off) if off.is_none_or(|off| far < off) => {
                        Command::RemoveSignal(post)
                    }
                    _ => Command::Remove(spot?.segment),
                })
            }
        }
    }

    /// The track near `at`, and whether `at` is on its left.
    fn beside(&self, at: DVec2) -> Option<(Spot, bool)> {
        let spot = self.spot(at)?;
        let (on, way) = self.segment(spot.segment)?.path.at(spot.along);
        Some((spot, (at - on).dot(perp(way)) < 0.0))
    }

    fn segment(&self, id: SegmentId) -> Option<&Segment> {
        self.session.world.network.segments.get(&id)
    }

    /// The signal that stands nearest to `at`, of those that `counts`, and how far away it is.
    fn post_near(&self, at: DVec2, counts: impl Fn(DVec2) -> bool) -> Option<(Post, f64)> {
        let network = &self.session.world.network;
        network
            .signals()
            .filter(|(post, _)| counts(network.nodes[&post.node].out(post.ahead)))
            .map(|(post, _)| (post, post_at(network, post).distance(at)))
            .filter(|(_, far)| *far < self.grasp() * 0.7)
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Places a signal by the track near `at`: for the way trains run there, or, where they run
    /// both ways, for those that have the pointer on their left. One of the same kind that is
    /// there already is taken away.
    fn signal_at(&self, at: DVec2) -> Option<Command> {
        let (spot, left) = self.beside(at)?;
        let segment = self.segment(spot.segment)?;
        let forward = segment.running.unwrap_or(left);
        let kind = self.settings.signal;
        let every = self.settings.row.then_some(EVERY);
        let way = segment.path.at(spot.along).1 * if forward { 1.0 } else { -1.0 };
        let there = self.post_near(at, |out| out.dot(way) > 0.5);
        let network = &self.session.world.network;
        if let (Some((post, _)), None) = (there, every) {
            if network.signal(post)?.kind == kind {
                return Some(Command::RemoveSignal(post));
            }
            let node = &network.nodes[&post.node];
            let leg = node.branches.iter().find(|b| b.ahead == post.ahead)?.leg;
            let length = network.segments[&leg.segment].length();
            // Another kind in its place.
            return Some(Command::PlaceSignal {
                at: Spot {
                    segment: leg.segment,
                    along: if leg.forward { 0.0 } else { length },
                },
                forward: leg.forward,
                kind,
                every,
            });
        }
        Some(Command::PlaceSignal {
            at: spot,
            forward,
            kind,
            every,
        })
    }

    /// A click at `at` with a building tool.
    fn act(&mut self, at: DVec2) {
        let Some((command, _)) = self.plan.take() else {
            if self.tool == Tool::Track {
                self.start = Some(self.anchor(at));
                self.sounds.push("built");
            }
            return;
        };
        let end = match &command {
            Command::LayTrack { to, .. } => self.place(*to).map(|end| (*to, end)),
            _ => None,
        };
        if !self.give(command) {
            return;
        }
        if let Some((to, end)) = end {
            // The next piece goes on from the new end; a line that has reached another is done.
            self.start = match to {
                Anchor::Ground(_) => {
                    let node = self.session.world.network.nearest_node(end, 2.0);
                    node.map(Anchor::Node)
                }
                _ => None,
            };
        } else if self.tool == Tool::Station {
            let newest = self.session.world.stations.last_key_value();
            let newest = newest.map(|(id, _)| Chosen::Station(*id));
            self.take_tool(Tool::Look);
            self.choose(newest);
        }
    }

    /// The train, station or place at `at`.
    fn find(&self, at: DVec2) -> Option<Chosen> {
        let world = &self.session.world;
        let reach = self.grasp();
        for (id, train) in &world.trains {
            let vehicles = (0..=train.wagons.len()).map(|index| match index {
                0 => ENGINE_LENGTH / 2.0,
                _ => ENGINE_LENGTH + WAGON_LENGTH * (index as f64 - 0.5),
            });
            for behind in vehicles {
                let (leg, along) = train.locate(&world.network, train.front - behind);
                let place = world.network.segments[&leg.segment].path.at(along).0;
                if place.distance(at) < reach {
                    return Some(Chosen::Train(*id));
                }
            }
        }
        for (id, station) in &world.stations {
            let is_on = |platform: &railhead_sim::world::Platform| {
                let path = &world.network.segments[&platform.segment].path;
                let (on, way) = path.at(path.length() / 2.0);
                let off = at - on;
                let aside = off.dot(perp(way)) * if platform.left { -1.0 } else { 1.0 };
                off.dot(way).abs() < PLATFORM / 2.0 && (-8.0..24.0 + reach / 2.0).contains(&aside)
            };
            if station.platforms.iter().any(is_on) {
                return Some(Chosen::Station(*id));
            }
        }
        let site = world.sites.iter().position(|site| {
            site.at.distance(at) < 45.0
                || site.houses.iter().any(|house| house.at.distance(at) < 20.0)
        });
        if site.is_some() {
            return site.map(Chosen::Site);
        }
        let mut bores = world.bores();
        let under = bores.find(|(bore, tunnel)| {
            let (along, off) = world.network.segments[&bore.segment].path.nearest(at);
            off < reach && (tunnel.from - 6.0..tunnel.to + 6.0).contains(&along)
        });
        under.map(|(bore, _)| Chosen::Tunnel(bore))
    }

    /// Chooses something, or adds a station to the route being made.
    pub fn choose(&mut self, chosen: Option<Chosen>) {
        if let (Some((train, stops)), Some(Chosen::Station(station))) = (&mut self.route, chosen) {
            if stops.last().is_some_and(|stop| stop.station == station) {
                return;
            }
            stops.push(Stop {
                station,
                full_load: false,
            });
            let train = *train;
            self.set_route(train);
            return;
        }
        if self.chosen != chosen {
            self.follow = None;
        }
        self.chosen = chosen;
        self.route = None;
        self.refit = None;
        if let Some(Chosen::Station(id)) = chosen {
            self.fit_out(id);
        }
    }

    /// Offers the wagons that fit what the station's surroundings make.
    fn fit_out(&mut self, id: StationId) {
        let world = &self.session.world;
        let (makes, _) = world.trade(&world.stations[&id]);
        let most = railhead_sim::cargo::Cargo::ALL
            .into_iter()
            .max_by(|a, b| makes[a.index()].total_cmp(&makes[b.index()]));
        if let Some(cargo) = most.filter(|cargo| makes[cargo.index()] > 0.0) {
            self.wagon = cargo.wagon();
        }
    }

    /// Buys the train that was put together, at `station`, and begins its route there.
    pub fn buy(&mut self, station: StationId) {
        let command = Command::BuyTrain {
            station,
            engine: self.engine,
            wagons: vec![self.wagon; self.wagons],
        };
        if self.give(command) {
            let newest = self.session.world.trains.last_key_value();
            let id = *newest.expect("a train was bought").0;
            self.chosen = Some(Chosen::Train(id));
            let first = Stop {
                station,
                full_load: self.wagon != Wagon::Coach,
            };
            self.route = Some((id, vec![first]));
        }
    }

    /// Gives the train the route as it was changed, once that is one.
    pub fn set_route(&mut self, train: TrainId) {
        let Some((_, stops)) = &self.route else {
            return;
        };
        let mut stations: Vec<StationId> = stops.iter().map(|stop| stop.station).collect();
        stations.dedup();
        if stations.len() < 2 {
            return;
        }
        let stops = stops.clone();
        if !self.give(Command::SetRoute { train, stops }) {
            // Back to the route it has.
            let kept = self
                .session
                .world
                .trains
                .get(&train)
                .map(|train| &train.route);
            if let (Some((_, stops)), Some(kept)) = (&mut self.route, kept) {
                if kept.is_empty() {
                    stops.truncate(1);
                } else {
                    stops.clone_from(kept);
                }
            }
        }
    }

    /// What a click would build now.
    #[must_use]
    pub fn planned(&self) -> Option<&Plan> {
        self.plan.as_ref()?.1.as_ref().ok()
    }

    fn asked(&self) -> impl Iterator<Item = End> {
        self.enquiry.iter().flat_map(|enquiry| enquiry.ends)
    }

    /// Whether the blocks are shown on the track.
    #[must_use]
    pub fn shows_blocks(&self) -> bool {
        self.traffic || self.tool == Tool::Signal
    }

    /// What the tool in hand shows on the map.
    #[must_use]
    pub fn marks(&self) -> Vec<Mark> {
        let world = &self.session.world;
        let mut marks = Vec::new();
        let lifted = |at: DVec2, up: f64| DVec3::new(at.x, world.land.surface(at) + up, at.y);
        let ring = |at: DVec2, radius: f64, half: f32, color: u32| {
            let count = (radius * 0.5).clamp(16.0, 120.0) as usize;
            let points = (0..=count).map(|index| {
                let angle = std::f64::consts::TAU * index as f64 / count as f64;
                let out = turned(DVec2::X, angle);
                (lifted(at + out * radius, 2.0), perp(out))
            });
            Mark {
                points: points.collect(),
                half,
                color,
                dashed: false,
            }
        };
        if self.page == Page::Charter {
            let charter = self
                .looked_at
                .and_then(|index| self.charters.drawn.get(index));
            let places = charter.map_or(Vec::new(), |charter| charter::sites(world, charter));
            marks.extend(places.into_iter().map(|index| {
                let is_named = charter.is_some_and(|charter| charter.places().contains(&index));
                let color = if is_named { BRASS } else { PAPER };
                ring(world.sites[index].at, 150.0, 9.0, color)
            }));
        }
        if self.shows_blocks() {
            marks.extend(traffic::blocks(world, self.camera.distance));
        } else if self.tool != Tool::Look {
            // What lies under the ground is in the way of what is built, or can be crossed.
            for segment in world.network.segments.values() {
                let bands = course_of(&world.land, segment, 2.2, UNDER);
                marks.extend(bands.into_iter().filter(|mark| mark.dashed));
            }
        }
        if let Some(at) = self.start.and_then(|start| self.place(start)) {
            marks.push(ring(at, 9.0, 1.6, BRASS));
        }
        for end in self.from.into_iter().chain(self.asked()) {
            marks.extend(self.end_at(end).map(|at| ring(at, 60.0, 2.4, BRASS)));
        }
        if let Some(enquiry) = &self.enquiry {
            marks.extend(enquiry.marks(world));
        }
        match &self.plan {
            Some((command, Ok(plan))) => {
                for survey in &plan.surveys {
                    marks.extend(course_planned(&world.land, survey, 4.0, PLANNED));
                }
                if let Some(works) = &plan.works {
                    marks.extend(self.planned_places(&works.network, &works.posts, &ring));
                }
                match command {
                    Command::Remove(id) => marks.extend(self.segment_mark(*id, RED)),
                    Command::RemoveSignal(post) => {
                        marks.push(ring(post_at(&world.network, *post), 6.0, 1.4, RED));
                    }
                    Command::BuildStation(site) => {
                        let at = match site {
                            StationSite::Ground { at, .. } => Some(*at),
                            StationSite::Track(spot) => self.place(Anchor::Track(*spot)),
                        };
                        marks.extend(at.map(|at| ring(at, REACH, 2.5, PLANNED)));
                        if let StationSite::Track(spot) = site {
                            marks.extend(self.segment_mark(spot.segment, PLANNED));
                        }
                    }
                    _ => {}
                }
            }
            Some((command, Err(_))) => match command {
                Command::LayTrack { .. } if self.dear.is_some() => {
                    for survey in self.dear.iter().flat_map(|plan| &plan.surveys) {
                        marks.extend(course_planned(&world.land, survey, 4.0, DEAR));
                    }
                }
                Command::LayTrack { from, to, .. } => {
                    if let (Some(from), Some(to)) = (self.place(*from), self.place(*to)) {
                        let count = (from.distance(to) / 12.0).ceil().max(1.0) as usize;
                        let along = (to - from).normalize_or(DVec2::X);
                        let points = (0..=count).map(|index| {
                            let share = index as f64 / count as f64;
                            (lifted(from.lerp(to, share), 2.5), along)
                        });
                        marks.push(Mark {
                            points: points.collect(),
                            half: 2.5,
                            color: RED,
                            dashed: false,
                        });
                    }
                }
                Command::BuildStation(StationSite::Ground { at, heading }) => {
                    let along = turned(DVec2::X, *heading);
                    let half = along * PLATFORM / 2.0;
                    let ends = [*at - half, *at, *at + half];
                    marks.push(Mark {
                        points: ends.map(|at| (lifted(at, 3.0), along)).to_vec(),
                        half: 4.0,
                        color: RED,
                        dashed: false,
                    });
                }
                Command::PlaceSignal { at, .. } | Command::BuildCrossover { at, .. } => {
                    let at = self.place(Anchor::Track(*at));
                    marks.extend(at.map(|at| ring(at, 9.0, 1.6, RED)));
                }
                Command::BuildLoop { at, .. }
                | Command::LaySecond { at, .. }
                | Command::BuildStation(StationSite::Track(at)) => {
                    marks.extend(self.segment_mark(at.segment, RED));
                }
                Command::Remove(id) => marks.extend(self.segment_mark(*id, RED)),
                _ => {}
            },
            None => {}
        }
        let round = self.compared.iter().flat_map(|compared| &compared.round);
        for survey in round.flat_map(|(_, surveys)| surveys) {
            marks.extend(course_planned(&world.land, survey, 1.8, ROUND));
        }
        match self.chosen {
            Some(Chosen::Tunnel(bore)) => {
                let segment = world.network.segments.get(&bore.segment);
                if let (Some(segment), Some(tunnel)) = (segment, world.tunnel(bore)) {
                    let land = &world.land;
                    let bands = course_of(land, segment, 3.4, BRASS).into_iter();
                    let index = segment.tunnels.iter().position(|other| other == tunnel);
                    let dashed = bands.filter(|mark| mark.dashed);
                    marks.extend(dashed.skip(index.unwrap_or(0)).take(1));
                }
            }
            Some(Chosen::Station(id)) => {
                if let Some(station) = world.stations.get(&id) {
                    marks.push(ring(station.at, REACH, 2.0, BRASS));
                }
            }
            Some(Chosen::Train(id)) => {
                // The tunnels it goes through.
                for (bore, ..) in world.underground(id) {
                    let segment = &world.network.segments[&bore.segment];
                    let bands = course_of(&world.land, segment, 2.2, BRASS);
                    marks.extend(bands.into_iter().filter(|mark| mark.dashed));
                }
                // Where it waits, and for whom.
                let waits = world.trains.get(&id).filter(|train| train.waits());
                if let Some(hold) = waits.and_then(|train| train.hold) {
                    if let Some(post) = hold.post {
                        marks.push(ring(post_at(&world.network, post), 7.0, 1.6, RED));
                    }
                    if let Some(other) = hold.by.and_then(|by| world.trains.get(&by)) {
                        marks.push(ring(front(&world.network, other), 16.0, 2.0, BRASS));
                    }
                }
            }
            Some(Chosen::Site(index)) if world.sites[index].houses.is_empty() => {
                marks.push(ring(world.sites[index].at, 52.0, 2.0, BRASS));
            }
            _ => {}
        }
        marks
    }

    /// What a plan places on the railway as it would be: the block behind a new signal and the new
    /// crossings on the level.
    fn planned_places(
        &self,
        network: &Network,
        posts: &[Post],
        ring: &impl Fn(DVec2, f64, f32, u32) -> Mark,
    ) -> Vec<Mark> {
        let mut marks = Vec::new();
        if let [post] = posts {
            let node = &network.nodes[&post.node];
            if let Some(first) = node.branches.iter().find(|b| b.ahead == post.ahead) {
                let block = network.blocks.around(first.leg.segment);
                let ids = block.segments.iter();
                let land = &self.session.world.land;
                marks.extend(
                    ids.flat_map(|id| course_of(land, &network.segments[id], 5.2, PLANNED)),
                );
            }
        }
        let before = &self.session.world.network.diamonds;
        let is_new = |at: DVec2| before.iter().all(|old| old.at.distance(at) > 1.0);
        let new = network.diamonds.iter().filter(|diamond| is_new(diamond.at));
        marks.extend(new.map(|diamond| ring(diamond.at, 10.0, 1.6, BRASS)));
        marks
    }

    fn segment_mark(&self, id: SegmentId, color: u32) -> Vec<Mark> {
        let world = &self.session.world;
        let segment = world.network.segments.get(&id);
        segment.map_or(Vec::new(), |segment| {
            course_of(&world.land, segment, 3.6, color)
        })
    }
}

/// Where the signal at `post` stands.
#[must_use]
pub fn post_at(network: &Network, post: Post) -> DVec2 {
    let place = signal_place(network, post).w_axis;
    DVec2::new(f64::from(place.x), f64::from(place.z))
}

/// Where the front of `train` is.
#[must_use]
pub fn front(network: &Network, train: &Train) -> DVec2 {
    let (leg, along) = train.locate(network, train.front);
    network.segments[&leg.segment].path.at(along).0
}

/// The mine and the ironworks side by side: a first line between them pays.
fn first_look(session: &Session) -> Camera {
    use railhead_sim::places::SiteKind;
    let place = |kind| {
        let index = session.world.find(kind)?;
        Some(session.world.sites[index].at)
    };
    match (place(SiteKind::Mine), place(SiteKind::Works)) {
        (Some(mine), Some(works)) => {
            let (left, right) = if mine.x < works.x {
                (mine, works)
            } else {
                (works, mine)
            };
            let across = right - left;
            let distance = (across.length() * 1.05).clamp(900.0, 3_500.0);
            let mut camera = Camera::over(mine.midpoint(works), distance);
            camera.yaw = across.y.atan2(across.x);
            camera
        }
        _ => Camera::over(DVec2::ZERO, 1_700.0),
    }
}

/// Looks at every place at once, above the panel with the charters, from no farther than that takes.
fn whole_look(session: &Session) -> Camera {
    const SIZE: Vec2 = Vec2::new(1280.0, 720.0);
    let world = &session.world;
    let ground = |at: DVec2| DVec3::new(at.x, world.land.height(at), at.y);
    let sum: DVec2 = world.sites.iter().map(|site| site.at).sum();
    let middle = sum / world.sites.len().max(1) as f64;
    let mut camera = Camera::over(middle, 0.0);
    for distance in (15..90).map(|step| f64::from(step) * 100.0) {
        for turn in 0..16 {
            camera = Camera::over(middle, distance);
            camera.pitch = 1.15;
            camera.yaw = f64::from(turn) * std::f64::consts::PI / 8.0;
            camera.settle(&world.land, 10.0);
            let shown = |camera: &Camera| {
                let sites = world.sites.iter();
                let shown = sites.filter_map(|site| camera.project(ground(site.at), SIZE));
                shown.fold((SIZE, Vec2::ZERO), |(least, most), at| {
                    (least.min(at), most.max(at))
                })
            };
            // Moved so that they lie in the middle of what the panel leaves free.
            let (least, most) = shown(&camera);
            let metres = distance * f64::from((FIELD / 2.0).tan()) * 2.0 / f64::from(SIZE.y);
            let off = (least + most) / 2.0 - Vec2::new(SIZE.x / 2.0, 245.0);
            camera.pan(DVec2::new(f64::from(off.x), -f64::from(off.y)) * metres);
            camera.settle(&world.land, 10.0);
            let (least, most) = shown(&camera);
            let is_free = least.x > 70.0 && most.x < SIZE.x - 70.0;
            if is_free && least.y > 50.0 && most.y < 440.0 {
                return camera;
            }
        }
    }
    camera
}

/// `money` in whole pounds, as `£12,345`.
#[must_use]
pub fn pounds(money: Money) -> String {
    let whole = (money.abs() / POUND).to_string();
    let mut text = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    let sign = if money <= -POUND { "-" } else { "" };
    format!("{sign}£{text}")
}

fn names<'a>(world: &'a World, trains: &[TrainId]) -> Vec<&'a str> {
    let known = trains.iter().filter_map(|id| world.trains.get(id));
    known.map(|train| train.name.as_str()).collect()
}

/// Which trains will lock each other in and when, or have already, and what is to be done about it.
pub fn warning(game: &Game, jam: &Jam) -> [String; 2] {
    let world = &game.session.world;
    let (who, are_many) = match names(world, &jam.trains).as_slice() {
        [first @ .., last] if !first.is_empty() => {
            (format!("{} and {last}", first.join(", ")), true)
        }
        one => (one.join(""), false),
    };
    let is_locked = jam
        .trains
        .iter()
        .any(|id| world.trains.get(id).is_some_and(|t| t.locked));
    let when = match jam.at.saturating_sub(world.tick).div_ceil(MONTH) {
        0 | 1 => "within a month".into(),
        months => format!("within {months} months"),
    };
    let what = match (is_locked, are_many) {
        (true, true) => format!("{who} have locked each other in."),
        (true, false) => format!("{who} is locked in."),
        (false, true) => format!("{who} will lock each other in {when}."),
        (false, false) => format!("{who} will be locked in {when}."),
    };
    let train = jam.cure.as_ref().and_then(Cure::train);
    let train = train.and_then(|id| world.trains.get(&id));
    let cure = match (&jam.cure, train) {
        (Some(Cure::Unsign(posts)), _) if posts.len() == 1 => {
            "The new signal closes their way: take it away, or let another face it.".into()
        }
        (Some(Cure::Unsign(_)), _) => {
            "The new signals close their way: take them away, or let others face them.".into()
        }
        (Some(Cure::Reroute(..)), Some(train)) => {
            format!("Give {} the route back that it had.", train.name)
        }
        (Some(Cure::TurnBack(_)), Some(train)) => {
            format!("Turn {} back to let the others by.", train.name)
        }
        (Some(Cure::TurnBackThen(_)), Some(train)) => {
            format!("Once they stand, turn {} back: that is enough.", train.name)
        }
        (Some(Cure::SellThen(_)), Some(train)) if !train.locked => {
            format!("Once they stand, lift {} off: that is enough.", train.name)
        }
        (Some(Cure::SellFirst(_)), Some(train)) if train.locked => {
            format!("Lift {} off first: one alone is not enough.", train.name)
        }
        (Some(Cure::SellFirst(_)), Some(train)) => {
            format!("Sell {} first: one alone is not enough.", train.name)
        }
        (Some(Cure::Sell(_) | Cure::SellThen(_)), Some(train)) if train.locked => {
            format!("Lift {} off, or give the line more room.", train.name)
        }
        (Some(Cure::Sell(_)), Some(train)) if train.standing_at().is_some() => {
            format!("Sell {}, or give the line more room.", train.name)
        }
        (Some(Cure::Sell(_)), Some(train)) => {
            format!(
                "Sell {} at the next station, or give the line more room.",
                train.name
            )
        }
        _ if game.lookout.seeks_help() => "Looking for what helps ...".into(),
        _ => "Undo what was done last, sell some of them, or lay a loop.".into(),
    };
    [what, cure]
}

#[cfg(test)]
mod tests {
    use super::*;
    use railhead_sim::terrain::Terrain;

    const SIZE: Vec2 = Vec2::new(1280.0, 720.0);

    /// A game on flat empty land, seen from straight above enough to click anywhere near.
    fn flat() -> Game {
        let mut game = Game::new(1);
        let land = Terrain::from_fn(-50.0, |_| 10.0);
        let world = World::with(1, Scenario::FIRST_PAYING_LINE, land, Vec::new());
        game.session = Session::of(world);
        game.camera = Camera::over(DVec2::ZERO, 1_500.0);
        game.camera.settle(&game.session.world.land, 10.0);
        game.page = Page::Play;
        game
    }

    fn click(game: &mut Game, at: DVec2) {
        let point = DVec3::new(at.x, 10.0, at.y);
        let pointer = Pointer {
            at: game.camera.project(point, SIZE).expect("in view"),
            click: true,
            ..Pointer::default()
        };
        game.point(&pointer, SIZE, false);
    }

    #[test]
    fn a_line_is_built_and_run_by_clicks() {
        let mut game = flat();
        for x in [-300.0, 300.0] {
            game.take_tool(Tool::Station);
            click(&mut game, DVec2::new(x, 0.0));
        }
        assert_eq!(game.session.world.stations.len(), 2, "{:?}", game.notices);
        game.take_tool(Tool::Track);
        click(&mut game, DVec2::new(-225.0, 0.0));
        click(&mut game, DVec2::new(0.0, 30.0));
        assert!(game.start.is_some(), "the line goes on from its end");
        click(&mut game, DVec2::new(225.0, 0.0));
        assert!(game.start.is_none(), "{:?}", game.notices);
        assert_eq!(game.session.world.network.segments.len(), 4);

        let stations: Vec<StationId> = game.session.world.stations.keys().copied().collect();
        game.buy(stations[0]);
        assert_eq!(game.session.world.trains.len(), 1, "{:?}", game.notices);
        game.take_tool(Tool::Look);
        click(&mut game, DVec2::new(300.0, 0.0));
        let train = game.session.world.trains.values().next().expect("a train");
        assert_eq!(train.route.len(), 2, "{:?}", game.notices);
        assert!(train.running);
    }

    /// A game of an older version, in which three trains stand so that they will never get past each
    /// other. It is said as soon as the game is loaded, and no longer once it is seen to.
    #[test]
    fn an_old_game_says_which_trains_will_lock_each_other_in() {
        let saved = include_str!("../../railhead-sim/tests/saves/718-locks.json");
        let mut game = Game::new(1);
        game.go_on_with(serde_json::from_str(saved).expect("a save"));
        if game.page != Page::Play {
            // The land of some machines differs.
            return;
        }
        let is_new = |it: &Notice| it.text.contains("New since you saved");
        assert!(game.notices.iter().any(is_new));
        look(&mut game);
        let jam = game.lookout.jam().expect("it is known").clone();
        let [who, _] = warning(&game, &jam);
        assert!(who.contains("will lock each other in"), "{who}");
        // It stays for as long as nothing is done.
        for _ in 0..30 {
            game.pass(1.0);
        }
        assert_eq!(game.lookout.jam(), Some(&jam));
        let cure = jam.cure.expect("something helps");
        let train = cure.train().expect("one of them");
        game.show_train(train);
        assert_eq!(game.chosen, Some(Chosen::Train(train)));
        while !cure.is_due(&game.session.world) {
            game.session.world.tick();
        }
        assert!(game.give(cure.commands().remove(0)));
        look(&mut game);
        assert_eq!(game.lookout.jam(), None);
    }

    /// A game of an older version is told what is new, and a second track that the trains leave no time
    /// for does not wait in silence.
    #[test]
    fn a_second_track_that_waits_for_long_is_spoken_of() {
        let saved = include_str!("../../railhead-sim/tests/saves/1501-two-lines.json");
        let mut record: Record = serde_json::from_str(saved).expect("a save");
        record.ticks = 43_200;
        let mut game = Game::new(1);
        game.go_on_with(record);
        if game.page != Page::Play {
            // The land of some machines differs.
            return;
        }
        let says = |game: &Game, what: &str| game.notices.iter().any(|it| it.text.contains(what));
        assert!(!says(&game, "New since you saved"), "it is of today");
        assert_eq!(game.session.world.orders.len(), 1);
        game.set_speed(1);
        while game.session.world.tick < 43_200 + MONTH + 20 {
            assert!(!says(&game, "second track still waits") || game.ordered >= MONTH);
            game.pass(0.5);
        }
        assert!(
            says(&game, "second track still waits"),
            "{:?}",
            game.notices
        );
    }

    /// Lets the game look ahead to the end.
    fn look(game: &mut Game) {
        game.pass(0.0);
        while game.lookout.is_looking() {
            game.pass(0.0);
        }
    }

    #[test]
    fn a_line_is_doubled_joined_and_signalled_by_clicks() {
        let mut game = flat();
        game.take_tool(Tool::Track);
        click(&mut game, DVec2::new(-500.0, 0.0));
        click(&mut game, DVec2::new(500.0, 0.0));
        // The second track goes to the side the pointer is on.
        game.take_tool(Tool::Second);
        click(&mut game, DVec2::new(0.0, 8.0));
        let world = &game.session.world;
        let second = world.network.nearest(DVec2::new(0.0, 10.0), 1.0);
        assert!(second.is_some(), "{:?}", game.notices);
        // A crossover, though the pointer is not between the tracks.
        game.take_tool(Tool::Crossover);
        click(&mut game, DVec2::new(-300.0, -4.0));
        assert_eq!(game.session.world.network.diamonds.len(), 1);

        // Signals face the way trains run on each track.
        game.take_tool(Tool::Signal);
        click(&mut game, DVec2::new(100.0, -3.0));
        click(&mut game, DVec2::new(100.0, 13.0));
        let network = &game.session.world.network;
        let ways: Vec<f64> = network
            .signals()
            .map(|(post, _)| network.nodes[&post.node].out(post.ahead).x)
            .collect();
        assert_eq!(ways.len(), 2, "{:?}", game.notices);
        assert!(ways[0] * ways[1] < -0.9, "{ways:?}");
        // Another kind takes its place; the same kind again takes it away.
        game.settings.signal = SignalKind::Junction;
        let post = post_at(network, network.signals().next().unwrap().0);
        click(&mut game, post);
        let kinds = |game: &Game| -> Vec<SignalKind> {
            let signals = game.session.world.network.signals();
            signals.map(|(_, signal)| signal.kind).collect()
        };
        assert_eq!(kinds(&game), [SignalKind::Junction, SignalKind::Block]);
        click(&mut game, post);
        assert_eq!(kinds(&game), [SignalKind::Block]);
        assert!(!game.marks().is_empty());
        // The tool that takes track up takes signals too.
        let network = &game.session.world.network;
        let post = post_at(network, network.signals().next().unwrap().0);
        game.take_tool(Tool::Remove);
        click(&mut game, post);
        assert_eq!(kinds(&game), []);
    }

    #[test]
    fn a_refused_piece_says_why_and_costs_nothing() {
        let mut game = flat();
        game.take_tool(Tool::Track);
        click(&mut game, DVec2::ZERO);
        let cash = game.session.world.cash;
        click(&mut game, DVec2::new(3.0, 0.0));
        assert_eq!(game.session.world.cash, cash);
        assert!(game.notices[0].text.starts_with("Too short"));
    }

    #[test]
    fn frames_and_speeds_do_not_change_what_happens() {
        let play = |frame: f64, speed: usize| {
            let mut game = flat();
            game.set_speed(speed);
            while game.session.world.tick < 240 {
                game.pass(frame);
            }
            while game.session.world.tick < 1_200 {
                game.session.world.tick();
            }
            game.session.world.hash()
        };
        assert_eq!(play(0.05, 1), play(0.011, 3));
    }

    #[test]
    fn money_reads_in_thousands() {
        assert_eq!(pounds(1_234_567 * POUND), "£1,234,567");
        assert_eq!(pounds(-950 * POUND), "-£950");
        assert_eq!(pounds(20), "£0");
    }
}
