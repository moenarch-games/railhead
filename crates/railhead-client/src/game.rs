//! The game as the player holds it: the session, the camera, the tool in hand and what is chosen.
//! It knows nothing of the window or the GPU, so tests can play it.
use glam::{DVec2, DVec3, Vec2};
use railhead_sim::cargo::Wagon;
use railhead_sim::command::{Anchor, Command, PLATFORM, Plan, StationSite};
use railhead_sim::geometry::{perp, turned};
use railhead_sim::replay::Session;
use railhead_sim::scenario::{Outcome, Scenario};
use railhead_sim::survey::{Money, POUND, Refusal, Survey};
use railhead_sim::track::{Spot, StationId, TrainId};
use railhead_sim::train::{ENGINE_LENGTH, Stop, TICKS_PER_SECOND, WAGON_LENGTH};
use railhead_sim::world::{Event, REACH};

use crate::camera::Camera;
use crate::controls::Controls;
use crate::store;
use crate::ui::{BRASS, GREEN, PAPER, RED};
use crate::view::Mark;

/// The speeds the game can run at; the first is the pause.
pub const SPEEDS: [u32; 4] = [0, 1, 3, 8];
/// The gradient limits the surveyor can be given.
pub const GRADIENTS: [f64; 4] = [0.01, 0.02, 0.03, 0.04];
/// Ticks one frame may catch up with; a slower machine runs a slower game.
const MOST_TICKS: u32 = 24;
/// Seconds between saves.
const SAVE_EVERY: f64 = 15.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Look,
    Track,
    Station,
    Loop,
    Remove,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chosen {
    Site(usize),
    Station(StationId),
    Train(TrainId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// The first page: which map to play.
    Title,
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
    /// The index into [`GRADIENTS`].
    pub gradient: usize,
    /// The direction of the next station, radians from east towards south.
    pub heading: f64,
    /// The train being put together.
    pub wagon: Wagon,
    pub wagons: usize,
    /// The stops of the chosen train while they are being changed.
    pub route: Option<(TrainId, Vec<Stop>)>,
    /// What a click on the map would do now.
    pub plan: Option<(Command, Result<Plan, Refusal>)>,
    pub notices: Vec<Notice>,
    pub floating: Vec<Floating>,
    pub sounds: Vec<&'static str>,
    /// The seed the title page offers.
    pub seed: u64,
    pub has_save: bool,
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
            session,
            camera,
            page: Page::Title,
            speed: 1,
            resume: 1,
            tool: Tool::Look,
            chosen: None,
            start: None,
            gradient: 2,
            heading: 0.0,
            wagon: Wagon::Hopper,
            wagons: 4,
            route: None,
            plan: None,
            notices: Vec::new(),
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
        let Some(record) = store::saved_game() else {
            return;
        };
        match Session::resume(record) {
            Ok(session) => {
                self.show_map(session.world.seed);
                self.acknowledged = session.world.outcome != Outcome::Open;
                self.session = session;
                self.page = Page::Play;
                self.speed = 0;
                self.tell("Your company as you left it. The game is paused.", PAPER);
            }
            Err(why) => {
                self.has_save = false;
                self.tell(&format!("The saved game cannot go on: {why}"), RED);
            }
        }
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
        match self.session.apply(command) {
            Ok(()) => {
                self.sounds.push("built");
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
                self.hear(&event);
            }
        }
        self.unsaved += seconds;
        if self.unsaved > SAVE_EVERY {
            self.save();
        }
        f64::from(ticks) / f64::from(TICKS_PER_SECOND)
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
                station,
                money,
                cargo,
                ..
            } => {
                if let Some(station) = world.stations.get(station) {
                    let at = DVec3::new(
                        station.at.x,
                        world.land.height(station.at) + 22.0,
                        station.at.y,
                    );
                    self.floating.push(Floating {
                        at,
                        text: format!("+{} {}", pounds(*money), cargo.name().to_lowercase()),
                        age: 0.0,
                    });
                }
                self.sounds.push("paid");
            }
            Event::Departed { .. } => self.sounds.push("depart"),
            Event::Stuck { train, hold } => {
                let name = world
                    .trains
                    .get(train)
                    .map_or("A train", |train| &train.name);
                let why = match hold {
                    railhead_sim::train::Hold::Line => {
                        "is waiting for the line ahead. A passing loop lets trains meet."
                    }
                    railhead_sim::train::Hold::NoWay => "finds no track to its next stop.",
                };
                let text = format!("{name} {why}");
                self.tell(&text, BRASS);
            }
            Event::InDebt { months_left } => {
                let text =
                    format!("The company is in debt: {months_left} months left to get out of it.");
                self.sounds.push("news");
                self.tell(&text, RED);
            }
            Event::NewYear { year, profit } => {
                let text = format!(
                    "{} brought {} of operating profit.",
                    year - 1,
                    pounds(*profit)
                );
                self.sounds.push("news");
                self.tell(&text, if *profit > 0 { GREEN } else { RED });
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
                Page::Title => Page::Title,
            };
        }
        if self.page != Page::Play {
            if controls.pressed("cancel") && self.page == Page::Help {
                self.page = Page::Play;
            }
            return;
        }
        for (action, tool) in [
            ("track", Tool::Track),
            ("station", Tool::Station),
            ("loop", Tool::Loop),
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
            self.gradient = (self.gradient + 1) % GRADIENTS.len();
        }
        if controls.pressed("rotate") {
            self.heading = (self.heading + 15f64.to_radians()) % std::f64::consts::PI;
        }
        if controls.pressed("cancel") {
            self.step_back();
        }
    }

    /// Drops what was begun: first the piece of track, then the tool, then what is chosen.
    fn step_back(&mut self) {
        if self.start.take().is_none() {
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
        let command = self.intent(at);
        self.plan = command.map(|command| {
            let plan = self.session.world.plan(&command);
            (command, plan)
        });
        if pointer.click {
            self.act(at);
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
        network
            .nearest(at, self.grasp() * 0.7)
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
            Tool::Look => None,
            Tool::Track => Some(Command::LayTrack {
                from: self.start?,
                to: self.anchor(at),
                gradient: GRADIENTS[self.gradient],
            }),
            Tool::Station => Some(Command::BuildStation(match self.spot(at) {
                Some(spot) => StationSite::Track(spot),
                None => StationSite::Ground {
                    at,
                    heading: self.heading,
                },
            })),
            Tool::Loop => {
                let spot = self.spot(at)?;
                let segment = self.session.world.network.segments.get(&spot.segment)?;
                let (on, direction) = segment.path.at(spot.along);
                Some(Command::BuildLoop {
                    at: spot,
                    left: (at - on).dot(perp(direction)) < 0.0,
                })
            }
            Tool::Remove => Some(Command::Remove(self.spot(at)?.segment)),
        }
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
            let off = at - station.at;
            let (along, aside) = (off.dot(station.heading), off.dot(perp(station.heading)));
            if along.abs() < PLATFORM / 2.0 && (-24.0 - reach / 2.0..8.0).contains(&aside) {
                return Some(Chosen::Station(*id));
            }
        }
        let site = world.sites.iter().position(|site| {
            site.at.distance(at) < 45.0
                || site.houses.iter().any(|house| house.at.distance(at) < 20.0)
        });
        site.map(Chosen::Site)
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
        self.chosen = chosen;
        self.route = None;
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
            let wagon = Wagon::ALL.into_iter().find(|wagon| wagon.carries(cargo));
            self.wagon = wagon.unwrap_or(self.wagon);
        }
    }

    /// Buys the train that was put together, at `station`, and begins its route there.
    pub fn buy(&mut self, station: StationId) {
        let command = Command::BuyTrain {
            station,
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

    /// The track a click would build now.
    #[must_use]
    pub fn planned(&self) -> Option<&Survey> {
        let (_, plan) = self.plan.as_ref()?;
        plan.as_ref().ok()?.survey.as_ref()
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
            }
        };
        if let Some(at) = self.start.and_then(|start| self.place(start)) {
            marks.push(ring(at, 9.0, 1.6, BRASS));
        }
        match &self.plan {
            Some((command, Ok(plan))) => {
                if let Some(survey) = &plan.survey {
                    let length = survey.path.length();
                    let count = (length / 8.0).ceil().max(1.0) as usize;
                    let points = (0..=count).map(|index| {
                        let along = length * index as f64 / count as f64;
                        let (at, direction) = survey.path.at(along);
                        let bed = survey.profile.height(along);
                        // Seen through a hill it cuts into.
                        let height = bed.max(world.land.height(at)) + 1.5;
                        (DVec3::new(at.x, height, at.y), direction)
                    });
                    marks.push(Mark {
                        points: points.collect(),
                        half: 4.0,
                        color: 0x9be07a,
                    });
                }
                match command {
                    Command::Remove(id) => marks.extend(self.segment_mark(*id, RED)),
                    Command::BuildStation(site) => {
                        let at = match site {
                            StationSite::Ground { at, .. } => Some(*at),
                            StationSite::Track(spot) => self.place(Anchor::Track(*spot)),
                        };
                        marks.extend(at.map(|at| ring(at, REACH, 2.5, 0x9be07a)));
                        if let StationSite::Track(spot) = site {
                            marks.extend(self.segment_mark(spot.segment, 0x9be07a));
                        }
                    }
                    _ => {}
                }
            }
            Some((command, Err(_))) => match command {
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
                    });
                }
                Command::BuildLoop { at, .. } | Command::BuildStation(StationSite::Track(at)) => {
                    marks.extend(self.segment_mark(at.segment, RED));
                }
                Command::Remove(id) => marks.extend(self.segment_mark(*id, RED)),
                _ => {}
            },
            None => {}
        }
        match self.chosen {
            Some(Chosen::Station(id)) => {
                if let Some(station) = world.stations.get(&id) {
                    marks.push(ring(station.at, REACH, 2.0, BRASS));
                }
            }
            Some(Chosen::Site(index)) if world.sites[index].houses.is_empty() => {
                marks.push(ring(world.sites[index].at, 52.0, 2.0, BRASS));
            }
            _ => {}
        }
        marks
    }

    fn segment_mark(&self, id: railhead_sim::track::SegmentId, color: u32) -> Option<Mark> {
        let segment = self.session.world.network.segments.get(&id)?;
        let count = (segment.length() / 8.0).ceil().max(1.0) as usize;
        let points = (0..=count).map(|index| {
            let along = segment.length() * index as f64 / count as f64;
            let (at, _) = segment.rails(along);
            (at + DVec3::Y * 1.6, segment.path.at(along).1)
        });
        Some(Mark {
            points: points.collect(),
            half: 3.6,
            color,
        })
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use railhead_sim::terrain::Terrain;
    use railhead_sim::world::World;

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
