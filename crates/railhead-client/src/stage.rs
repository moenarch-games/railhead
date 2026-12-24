//! Pictures and timings without a window: the scripted player builds a railway, the camera goes to
//! the places worth looking at.
use std::path::Path;
use std::time::Instant;

use glam::{DVec2, DVec3, Vec2};
use railhead_sim::autoplay::Manager;
use railhead_sim::command::{Anchor, Command};
use railhead_sim::crossing::Crossing;
use railhead_sim::geometry::turned;
use railhead_sim::places::SiteKind;
use railhead_sim::survey::{Refusal, Survey};
use railhead_sim::track::Spot;
use railhead_sim::train::Doing;
use railhead_sim::world::{MONTH, World};

use crate::app::scale_of;
use crate::camera::Camera;
use crate::controls::Controls;
use crate::game::{Chosen, Game, Page, Pointer, Tool};
use crate::gpu::Gpu;
use crate::hud;
use crate::store::Options;
use crate::ui::Ui;
use crate::view::{self, View};

struct Stage {
    gpu: Gpu,
    view: View,
    game: Game,
    options: Options,
    size: Vec2,
    pointer: Vec2,
}

impl Stage {
    /// The scripted player has run the company on `seed` for half a year.
    fn new(seed: u64, size: (u32, u32)) -> Result<Self, String> {
        let mut gpu = Gpu::offscreen(size)?;
        let mut game = Game::new(seed);
        let mut manager = Manager::default();
        for tick in 0..6 * MONTH {
            if tick % 200 == 0 {
                manager.manage(&mut game.session);
            }
            game.session.world.tick();
        }
        game.session.world.take_events();
        game.page = Page::Play;
        let view = View::new(&mut gpu.world, &game.session.world, &crate::kit::read()?)?;
        Ok(Self {
            gpu,
            view,
            game,
            options: Options::load(),
            size: Vec2::new(size.0 as f32, size.1 as f32),
            pointer: Vec2::ZERO,
        })
    }

    /// Lets `seconds` pass and brings what is drawn up to date.
    fn pass(&mut self, seconds: f64) {
        let passed = self.game.pass(seconds);
        let sim = &self.game.session.world;
        self.game.camera.settle(&sim.land, 10.0);
        let world = &mut self.gpu.world;
        let (ahead, eye) = (self.game.ahead(), self.game.camera.eye());
        self.view.update(world, sim, ahead, passed as f32, eye);
    }

    fn draw(&mut self) -> Result<(), String> {
        let scale = scale_of(self.size, self.size.y / 720.0);
        let mut ui = Ui::new(self.size, scale, self.pointer, false);
        let controls = Controls::default();
        hud::draw(&mut ui, &mut self.game, &controls, &mut self.options);
        self.view.mark(&mut self.gpu.world, &self.game.marks());
        let land = &self.game.session.world.land;
        self.view
            .plan(&mut self.gpu.world, self.game.planned(), land);
        let mut scene = view::scene(&self.game.camera, self.options.shadows());
        self.gpu.render(&mut scene, &ui.items)
    }

    fn look(&mut self, at: DVec2, distance: f64, yaw: f64, pitch: f64) {
        self.game.camera = Camera::over(at, distance);
        self.game.camera.yaw = yaw;
        self.game.camera.pitch = pitch;
        self.game.camera.settle(&self.game.session.world.land, 10.0);
    }

    /// Goes to the first place of a kind, seen from its front.
    fn visit(&mut self, kind: SiteKind, distance: f64) {
        let sites = &self.game.session.world.sites;
        if let Some(site) = sites.iter().find(|site| site.kind == kind) {
            let (at, front) = (site.at, site.facing);
            let yaw = (-front.x).atan2(front.y) + 0.5;
            self.look(at, distance, yaw, 0.6);
        }
    }

    /// Where `scripts/check-web.mjs` clicks, in a frame of 1280 by 720 as the game opens, to build
    /// one after the other: a piece of track, the second track beside it, a signal on it, and
    /// track over a bridge.
    fn clicks(&self) -> serde_json::Value {
        const FRAME: Vec2 = Vec2::new(1280.0, 720.0);
        let mut game = Game::new(self.game.session.world.seed);
        game.session = self.game.session.clone();
        game.page = Page::Play;
        game.camera.settle(&game.session.world.land, 10.0);
        fn point(game: &mut Game, at: Vec2, click: bool) {
            let pointer = Pointer {
                at,
                click,
                ..Pointer::default()
            };
            game.point(&pointer, FRAME, false);
        }
        // Clear of the panels.
        let places = |step: usize| {
            let columns = (0..640 / step).map(move |column| column * step);
            let rows = (0..440 / step).map(move |row| row * step);
            rows.flat_map(move |y| {
                let at = move |x| Vec2::new(360.0 + x as f32, 90.0 + y as f32);
                columns.clone().map(at)
            })
        };
        // Lays the first piece of track that is as wanted, with the pointer moved from its begin.
        let track = |game: &mut Game, moves: &[Vec2], wanted: fn(&Survey) -> bool| {
            let found = places(20).find_map(|from| {
                moves.iter().find_map(|by| {
                    let to = from + *by;
                    game.take_tool(Tool::Track);
                    point(game, from, true);
                    point(game, to, false);
                    let survey = game.planned()?.surveys.first()?;
                    let is_right = wanted(survey) && to.x < 1000.0 && to.y < 550.0;
                    is_right.then_some([from, to])
                })
            })?;
            point(game, found[1], true);
            Some(found.map(|at| at.to_array()))
        };
        // Builds with `tool` at the first place it can.
        let build = |game: &mut Game, tool: Tool| {
            game.take_tool(tool);
            let found = places(5).find(|at| {
                point(game, *at, false);
                game.planned().is_some_and(|plan| plan.price > 0)
            })?;
            point(game, found, true);
            Some(found.to_array())
        };
        let ways = [Vec2::X, Vec2::Y, Vec2::ONE.normalize()];
        let moves = [40.0, 60.0, 90.0, 130.0].map(|far| ways.map(|way| way * far));
        let bridge = track(&mut game, moves.as_flattened(), |survey| {
            survey.bridges.len() == 1
        });
        let track = track(&mut game, &[Vec2::X * 150.0], |survey| {
            survey.bridges.is_empty()
        });
        let second = build(&mut game, Tool::Second);
        let signal = build(&mut game, Tool::Signal);
        serde_json::json!({
            "bridge": bridge, "track": track, "second": second, "signal": signal,
        })
    }

    /// The first line of the railway as a busy main line: doubled and signalled with six trains on
    /// it, and another line over it. For the picture the money is given.
    fn main_line(&mut self) {
        let session = &mut self.game.session;
        session.world.cash += 1_000_000 * railhead_sim::survey::POUND;
        for _ in 0..100 {
            let segments = session.world.network.segments.values();
            let open = segments.filter(|segment| segment.station.is_none());
            let places: Vec<DVec2> = open
                .flat_map(|segment| {
                    [0.2, 0.5, 0.8].map(|share| segment.path.at(segment.length() * share).0)
                })
                .collect();
            match railhead_sim::autoplay::double_line(session, &places) {
                Err(Refusal::TrainInTheWay) => {}
                Err(refusal) => {
                    println!("the line is not doubled: {refusal}");
                    break;
                }
                Ok(()) => break,
            }
            for _ in 0..100 {
                session.world.tick();
            }
        }
        let trains: Vec<_> = session.world.trains.values().cloned().collect();
        for train in trains.iter().cycle().take(6) {
            if let Some(stop) = train.route.first() {
                let buy = Command::BuyTrain {
                    station: stop.station,
                    wagons: train.wagons.clone(),
                };
                if session.apply(buy).is_ok() {
                    let newest = session.world.trains.last_key_value();
                    let id = *newest.expect("a train was bought").0;
                    let stops = train.route.clone();
                    let _ = session.apply(Command::SetRoute { train: id, stops });
                }
            }
            for tick in 0..1_500 {
                // Who was on the wrong track of the two when they became two turns back.
                if tick % 200 == 0 {
                    let trains = session.world.trains.iter();
                    let locked = trains.filter(|(_, train)| train.locked).map(|(id, _)| *id);
                    for id in locked.collect::<Vec<_>>() {
                        let _ = session.apply(Command::TurnBack(id));
                    }
                }
                session.world.tick();
            }
        }
        self.game.session.world.take_events();
    }

    /// A line on the ground across the longest free stretch of the first line, over it or on its
    /// level, and where it crosses.
    fn cross(&mut self, crossing: Crossing) -> Option<(DVec2, DVec2)> {
        let world = &self.game.session.world;
        let mut segments: Vec<_> = world.network.segments.values().collect();
        segments.sort_by(|a, b| b.length().total_cmp(&a.length()));
        let line = segments.iter().find_map(|segment| {
            (1..12).find_map(|index| {
                let along = segment.length() * f64::from(index) / 12.0;
                let (at, way) = segment.path.at(along);
                [1.2, -1.2, 1.5].into_iter().find_map(|angle| {
                    let out = turned(way, angle) * 420.0;
                    let lay = Command::LayTrack {
                        from: Anchor::Ground(at - out),
                        to: Anchor::Ground(at + out),
                        gradient: 0.04,
                        crossing,
                        double: false,
                    };
                    world.plan(&lay).is_ok().then_some((lay, at, way))
                })
            })
        });
        let (lay, at, way) = line?;
        self.game.session.apply(lay).ok()?;
        Some((at, way))
    }

    fn save(&self, path: &Path) -> Result<(), String> {
        let pixels = self.gpu.read_frame()?;
        let file = std::fs::File::create(path).map_err(|error| error.to_string())?;
        let (width, height) = self.gpu.size();
        let mut encoder = png::Encoder::new(file, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .and_then(|mut writer| writer.write_image_data(&pixels))
            .map_err(|error| error.to_string())
    }

    /// Goes to where `name` shows.
    fn stage(&mut self, name: &str) {
        let world = &self.game.session.world;
        match name {
            "title" => {
                self.game.page = Page::Title;
                self.look(DVec2::ZERO, 1_900.0, 0.45, 0.8);
            }
            "overview" => self.look(DVec2::ZERO, 3_000.0, 0.45, 0.95),
            "colliery" => self.visit(SiteKind::Colliery, 210.0),
            "ironworks" => self.visit(SiteKind::Works, 210.0),
            "mine" => self.visit(SiteKind::Mine, 210.0),
            "sawmill" => self.visit(SiteKind::Sawmill, 210.0),
            "forest" => self.visit(SiteKind::Forest, 210.0),
            "town" => self.visit(SiteKind::Town, 380.0),
            "slope" => {
                // Where the line climbs most, a train on it if there is one.
                let steepest = world
                    .network
                    .segments
                    .values()
                    .max_by(|a, b| a.profile.steepest().total_cmp(&b.profile.steepest()));
                if let Some(segment) = steepest {
                    let length = segment.length();
                    let steep = |along: f64| segment.profile.gradient(along).abs();
                    let along = (0..40)
                        .map(|index| length * f64::from(index) / 40.0)
                        .max_by(|a, b| steep(*a).total_cmp(&steep(*b)))
                        .unwrap_or(0.0);
                    let (at, direction) = segment.path.at(along);
                    let yaw = direction.x.atan2(-direction.y) + 0.9;
                    self.look(at, 230.0, yaw, 0.5);
                }
            }
            "station" => {
                // Wait for a train to stand in one.
                for _ in 0..MONTH {
                    let standing = self
                        .game
                        .session
                        .world
                        .trains
                        .iter()
                        .find_map(|(id, train)| match train.doing {
                            Doing::Standing { station, .. } if train.fill().0 > 0 => {
                                Some((*id, station))
                            }
                            _ => None,
                        });
                    if let Some((train, station)) = standing {
                        let station = &self.game.session.world.stations[&station];
                        let (at, heading) = (station.at, station.heading);
                        let yaw = heading.x.atan2(-heading.y) - 0.8;
                        self.look(at, 250.0, yaw, 0.55);
                        self.game.chosen = Some(Chosen::Train(train));
                        break;
                    }
                    self.game.session.world.tick();
                }
            }
            "train" => {
                if let Some(train) = world.trains.values().find(|train| train.speed > 5.0) {
                    let (leg, along) = train.locate(&world.network, train.front - 40.0);
                    let segment = &world.network.segments[&leg.segment];
                    let (at, direction) = segment.path.at(along);
                    let yaw = direction.x.atan2(-direction.y) + 0.7;
                    self.look(at, 120.0, yaw, 0.45);
                }
            }
            "bridge" => {
                // Wait for a train on the longest bridge.
                let bridges = |world: &World| {
                    let all = world.network.segments.iter().flat_map(|(id, segment)| {
                        let spans = segment.bridges.iter();
                        spans.map(|bridge| (*id, bridge.clone()))
                    });
                    all.max_by(|a, b| a.1.length().total_cmp(&b.1.length()))
                };
                for _ in 0..3 * MONTH {
                    let world = &self.game.session.world;
                    let Some((id, bridge)) = bridges(world) else {
                        break;
                    };
                    let middle = (bridge.from + bridge.to) / 2.0;
                    let crossed = world.trains.values().any(|train| {
                        let (leg, along) = train.locate(&world.network, train.front - 45.0);
                        leg.segment == id && (along - middle).abs() < 6.0
                    });
                    let (at, direction) = world.network.segments[&id].path.at(middle);
                    let yaw = direction.x.atan2(-direction.y) + 0.9;
                    if crossed {
                        self.look(at, (bridge.length() * 1.3).max(220.0), yaw, 0.42);
                        break;
                    }
                    self.game.session.world.tick();
                }
            }
            "junction" | "signals" | "traffic" => {
                let network = &world.network;
                let at = |id| network.nodes[&id].at;
                // Where tracks cross on the level with the most signals round them, or else where
                // the most signals stand together.
                let near = |node: DVec2| {
                    let posts = network.signals();
                    posts
                        .filter(|(post, _)| at(post.node).distance(node) < 160.0)
                        .count()
                };
                let crossing = network.diamonds.iter().max_by_key(|cross| near(cross.at));
                let crossing = crossing.filter(|_| name == "junction");
                let most = match crossing {
                    Some(crossing) => network.nearest_node(crossing.at, 60.0),
                    None => {
                        let posts = network.signals().map(|(post, _)| post.node);
                        posts.max_by_key(|id| near(at(*id)))
                    }
                };
                if let Some(id) = most {
                    let (at, way) = (at(id), network.nodes[&id].direction);
                    let yaw = way.x.atan2(-way.y) + 0.6;
                    match name {
                        "junction" => self.look(at, 230.0, yaw, 0.5),
                        "signals" => {
                            self.look(at, 700.0, yaw, 0.7);
                            self.game.take_tool(Tool::Signal);
                        }
                        _ => {
                            self.look(at, 1_600.0, yaw, 0.8);
                            self.game.traffic = true;
                            self.game.chosen = None;
                        }
                    }
                }
            }
            "double" => {
                let doubled = world.stations.values().find(|s| s.platforms.len() > 1);
                if let Some(station) = doubled {
                    let yaw = station.heading.x.atan2(-station.heading.y) - 0.8;
                    self.look(station.at, 230.0, yaw, 0.55);
                }
            }
            "over" | "level" => {
                let crossing = match name {
                    "over" => Crossing::Over,
                    _ => Crossing::Level,
                };
                match self.cross(crossing) {
                    Some((at, way)) => {
                        let yaw = way.x.atan2(-way.y) + 0.7;
                        self.look(at, if name == "over" { 200.0 } else { 110.0 }, yaw, 0.42);
                    }
                    None => println!("nowhere to cross the line"),
                }
            }
            "build" => {
                // A branch planned from the open line: the first a line can take.
                self.game.take_tool(Tool::Track);
                let world = &self.game.session.world;
                let line = world
                    .network
                    .segments
                    .iter()
                    .flat_map(|(id, segment)| {
                        let along = segment.length() / 2.0;
                        let (at, direction) = segment.path.at(along);
                        let from = Anchor::Track(Spot {
                            segment: *id,
                            along,
                        });
                        [0.5, -0.5, 0.8, -0.8]
                            .map(|angle| (from, at, at + turned(direction, angle) * 330.0))
                    })
                    .find(|(from, _, to)| {
                        let lay = Command::LayTrack {
                            from: *from,
                            to: Anchor::Ground(*to),
                            gradient: 0.03,
                            crossing: Crossing::Over,
                            double: false,
                        };
                        world.plan(&lay).is_ok()
                    });
                if let Some((from, at, aim)) = line {
                    self.look(at.midpoint(aim), 800.0, 0.4, 0.9);
                    self.game.start = Some(from);
                    let world = &self.game.session.world;
                    let point = DVec3::new(aim.x, world.land.height(aim), aim.y);
                    if let Some(pixel) = self.game.camera.project(point, self.size) {
                        self.pointer = pixel;
                        let pointer = Pointer {
                            at: pixel,
                            ..Pointer::default()
                        };
                        self.game.point(&pointer, self.size, false);
                    }
                }
            }
            _ => {}
        }
    }
}

const PICTURES: [&str; 19] = [
    "overview",
    "town",
    "forest",
    "sawmill",
    "mine",
    "colliery",
    "ironworks",
    "slope",
    "station",
    "train",
    "bridge",
    "build",
    "title",
    // From here on the main line of `Stage::main_line`.
    "double",
    "junction",
    "signals",
    "traffic",
    "level",
    "over",
];
/// The first of the pictures that show the busy main line.
const MAIN_LINE: usize = 13;

/// Writes the pictures into `directory`, or only the one called `only`, and the game they show as the
/// client saves it.
///
/// # Errors
///
/// If there is no adapter or a file cannot be written.
pub fn pictures(
    directory: &Path,
    seed: u64,
    size: (u32, u32),
    only: Option<&str>,
) -> Result<(), String> {
    std::fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    let mut stage = Stage::new(seed, size)?;
    let record = serde_json::to_string(&stage.game.session.record());
    record.map_err(|error| error.to_string()).and_then(|text| {
        std::fs::write(directory.join("game.json"), text).map_err(|error| error.to_string())
    })?;
    std::fs::write(directory.join("clicks.json"), stage.clicks().to_string())
        .map_err(|error| error.to_string())?;
    let mut busy = false;
    for (index, name) in PICTURES.into_iter().enumerate() {
        if only.is_some_and(|only| only != name) {
            continue;
        }
        if index >= MAIN_LINE && !std::mem::replace(&mut busy, true) {
            stage.game.page = Page::Play;
            stage.main_line();
        }
        stage.stage(name);
        // Time for the smoke to rise.
        for _ in 0..30 {
            stage.pass(0.05);
        }
        stage.draw()?;
        let path = directory.join(format!("{name}.png"));
        stage.save(&path)?;
        println!("{}", path.display());
        stage.game.take_tool(Tool::Look);
        stage.game.traffic = false;
        stage.game.chosen = None;
        stage.pointer = Vec2::ZERO;
    }
    Ok(())
}

/// Times `count` frames over the middle of the map.
///
/// # Errors
///
/// If there is no adapter.
pub fn frames(count: u64, seed: u64, size: (u32, u32)) -> Result<(), String> {
    let begun = Instant::now();
    let mut stage = Stage::new(seed, size)?;
    println!("built in {:.2} s", begun.elapsed().as_secs_f64());
    stage.look(DVec2::ZERO, 1_200.0, 0.45, 0.86);
    stage.draw()?;
    let mut spent = [0.0; 2];
    for _ in 0..count.max(1) {
        let begun = Instant::now();
        stage.pass(1.0 / 60.0);
        spent[0] += begun.elapsed().as_secs_f64();
        stage.draw()?;
        spent[1] += begun.elapsed().as_secs_f64();
    }
    let [update, all] = spent.map(|seconds| seconds * 1000.0 / count.max(1) as f64);
    println!("{count} frames, {all:.1} ms each, {update:.2} ms of it the update");
    Ok(())
}
