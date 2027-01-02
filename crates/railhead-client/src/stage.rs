//! Pictures and timings without a window: the scripted player builds a railway, the camera goes to
//! the places worth looking at.
use std::path::Path;
use std::time::Instant;

use glam::{DVec2, DVec3, Vec2};
use railhead_sim::autoplay::Manager;
use railhead_sim::cargo::Wagon;
use railhead_sim::charter::{Kind, Tally};
use railhead_sim::command::{Anchor, Command, Course, StationSite};
use railhead_sim::crossing::Crossing;
use railhead_sim::foresee::Lookout;
use railhead_sim::geometry::turned;
use railhead_sim::places::SiteKind;
use railhead_sim::replay::Session;
use railhead_sim::scenario::Scenario;
use railhead_sim::signal::SignalKind;
use railhead_sim::survey::{POUND, Refusal, Survey};
use railhead_sim::track::{Spot, StationId};
use railhead_sim::traffic::Bore;
use railhead_sim::train::{Doing, Engine, Stop};
use railhead_sim::tunnel::Through;
use railhead_sim::world::{MONTH, World};

use crate::app::scale_of;
use crate::camera::Camera;
use crate::controls::Controls;
use crate::farmland::{Crop, Farmland, Field};
use crate::game::{Chosen, Game, Page, Pointer, Tool};
use crate::gpu::Gpu;
use crate::hud;
use crate::smoke::Smoke;
use crate::store::Options;
use crate::ui::Ui;
use crate::view::{self, View};

struct Stage {
    gpu: Gpu,
    view: View,
    smoke: Smoke,
    game: Game,
    options: Options,
    size: Vec2,
    pointer: Vec2,
    /// Where the line through a hill runs.
    hill: Option<Hill>,
}

/// A straight track worth a look: its middle, the way it runs and its ends.
#[derive(Clone, Copy)]
struct Hill {
    at: DVec2,
    way: DVec2,
    ends: [DVec2; 2],
}

fn lay([from, to]: [Anchor; 2], course: Course) -> Command {
    Command::LayTrack {
        from,
        to,
        gradient: 0.03,
        crossing: Crossing::Over,
        double: false,
        course,
    }
}

/// Where `scripts/check-web.mjs` clicks, in a frame of 1280 by 720 as the game opens, to build
/// one after the other: a tunnel, asked for, a line over another, a bridge, a piece of track, the
/// second track beside it and a signal on it, and the two places the surveyor is asked about. With them the game as it is once the bridge stands,
/// where the second half of the check begins.
fn clicks(session: &Session) -> (serde_json::Value, Session) {
    const FRAME: Vec2 = Vec2::new(1280.0, 720.0);
    let mut game = Game::new(session.world.seed);
    game.session = session.clone();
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
    let track = |game: &mut Game, moves: &[Vec2], wanted: fn(&World, &Survey) -> bool| {
        let found = places(20).find_map(|from| {
            moves.iter().find_map(|by| {
                let to = from + *by;
                game.take_tool(Tool::Track);
                point(game, from, true);
                point(game, to, false);
                let survey = game.planned()?.surveys.first()?;
                let is_right = wanted(&game.session.world, survey) && to.x < 1000.0 && to.y < 550.0;
                is_right.then_some([from, to])
            })
        })?;
        point(game, found[1], true);
        Some(found.map(|at| at.to_array()))
    };
    // Builds with `tool` at the nearest place it can: far away a pixel is many metres.
    let build = |game: &mut Game, tool: Tool| {
        game.take_tool(tool);
        let mut near: Vec<Vec2> = places(5).collect();
        near.reverse();
        let found = near.into_iter().find(|at| {
            point(game, *at, false);
            game.planned().is_some_and(|plan| plan.price > 0)
        })?;
        point(game, found, true);
        Some(found.to_array())
    };
    let survey = {
        let world = &game.session.world;
        let seen: Vec<Vec2> = world
            .sites
            .iter()
            .filter_map(|site| {
                let ground = DVec3::new(site.at.x, world.land.height(site.at), site.at.y);
                game.camera.project(ground, FRAME)
            })
            .filter(|at| (340.0..980.0).contains(&at.x) && (90.0..560.0).contains(&at.y))
            .collect();
        let mut pairs = (0..seen.len()).flat_map(|to| (0..to).map(move |from| [from, to]));
        // Two places the surveyor finds a line between.
        let found = pairs.find_map(|pair| {
            let clicks = pair.map(|index| seen[index]);
            game.take_tool(Tool::Survey);
            clicks.iter().for_each(|at| point(&mut game, *at, true));
            let enquiry = game.enquiry.take()?;
            let finds = enquiry.finds_a_way();
            finds.then(|| clicks.map(|at| at.to_array()))
        });
        game.take_tool(Tool::Look);
        found
    };
    let ways = [Vec2::X, Vec2::Y, Vec2::ONE.normalize()];
    let moves = [40.0, 60.0, 90.0, 130.0].map(|far| ways.map(|way| way * far));
    let far = [100.0, 150.0, 200.0, 260.0].map(|far| ways.map(|way| way * far));
    game.settings.course.through = Through::Tunnel;
    let tunnel = track(&mut game, far.as_flattened(), |_, survey| {
        survey.tunnels.len() == 1 && survey.bridges.is_empty()
    });
    game.settings.course.through = Through::Auto;
    let over = track(&mut game, moves.as_flattened(), |world, survey| {
        let is_open = survey.bridges.len() == 1 && survey.tunnels.is_empty();
        is_open && world.network.hits(&survey.path, &[]).len() == 1
    });
    let bridge = track(&mut game, moves.as_flattened(), |world, survey| {
        survey.bridges.len() == 1 && world.network.hits(&survey.path, &[]).is_empty()
    });
    let half = game.session.clone();
    let track = track(&mut game, &[Vec2::X * 150.0], |_, survey| {
        survey.bridges.is_empty()
    });
    // The check asks for a part of the line, not for all of it.
    game.settings.whole = false;
    let second = build(&mut game, Tool::Second);
    let signal = build(&mut game, Tool::Signal);
    let places = serde_json::json!({
        "tunnel": tunnel, "over": over, "bridge": bridge, "track": track, "second": second, "signal": signal,
        "survey": survey,
    });
    (places, half)
}

/// Lets time pass until every second track that was ordered is laid.
fn wait_for_orders(session: &mut Session) {
    while !session.world.orders.is_empty() && session.world.outcome.is_playing() {
        session.world.tick();
    }
}

/// Lets the scripted player run the company for so many months.
fn run(session: &mut Session, months: u64) {
    let mut manager = Manager::default();
    for tick in 0..months * MONTH {
        if tick % 200 == 0 {
            manager.manage(session);
        }
        session.world.tick();
    }
}

/// Lays a line along `hill` between two new stations.
fn lay_hill(session: &mut Session, hill: &Hill) -> Result<Vec<StationId>, Refusal> {
    let heading = hill.way.y.atan2(hill.way.x);
    let mut stations = Vec::new();
    for (end, side) in hill.ends.iter().zip([-75.0, 75.0]) {
        let at = *end + hill.way * side;
        session.apply(Command::BuildStation(StationSite::Ground { at, heading }))?;
        stations.push(*session.world.stations.last_key_value().expect("built").0);
    }
    let network = &session.world.network;
    let ends = hill.ends.map(|end| {
        let node = network.nearest_node(end, 5.0).expect("the station's end");
        Anchor::Node(node)
    });
    session.apply(lay(ends, Course::default()))?;
    Ok(stations)
}

/// Whether a tunnel is worth its price here: it is of a middling length and well under the hill,
/// and the way round is longer.
fn is_worth_boring(world: &World, lay: &Command, survey: &Survey) -> bool {
    let is_good = survey.bridges.is_empty()
        && survey.tunnels.len() == 1
        && (160.0..460.0).contains(&survey.tunnels[0].length())
        && survey.tunnels[0].depth > 20.0;
    is_good
        && world.compare(lay).is_some_and(|compared| {
            let round = compared.round.as_ref();
            round.is_some_and(|(way, _)| way.length > compared.tunnel.length + 40.0)
        })
}

/// Whether the track runs in a deep cutting and nothing else.
fn is_cutting(_: &World, _: &Command, survey: &Survey) -> bool {
    survey.bridges.is_empty() && survey.tunnels.is_empty() && survey.deepest > 9.0
}

impl Stage {
    /// The scripted player has run the company on `seed` for so many months.
    fn new(seed: u64, scenario: Scenario, size: (u32, u32), months: u64) -> Result<Self, String> {
        let mut gpu = Gpu::offscreen(size)?;
        let mut game = Game::new(seed);
        game.session = Session::new(seed, scenario);
        run(&mut game.session, months);
        game.session.world.take_events();
        game.page = Page::Play;
        let view = View::new(
            &mut gpu.world,
            &game.session.world,
            &crate::kit::Archives::read()?,
            false,
        )?;
        let smoke = Smoke::new(&mut gpu);
        Ok(Self {
            gpu,
            view,
            smoke,
            game,
            options: Options::load(),
            size: Vec2::new(size.0 as f32, size.1 as f32),
            pointer: Vec2::ZERO,
            hill: None,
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
        let breaths = self.view.breaths();
        self.smoke.blow(&mut self.gpu, breaths, passed as f32);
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

    /// The first line of the railway as a busy main line: doubled and signalled with six trains on
    /// it, and another line over it. For the picture the money is given.
    fn main_line(&mut self) {
        let session = &mut self.game.session;
        session.world.cash += 1_000_000 * POUND;
        let segments = session.world.network.segments.values();
        let open = segments.filter(|segment| segment.station.is_none());
        let places: Vec<DVec2> = open
            .flat_map(|segment| {
                [0.2, 0.5, 0.8].map(|share| segment.path.at(segment.length() * share).0)
            })
            .collect();
        match railhead_sim::autoplay::double_line(session, &places) {
            Ok(()) => wait_for_orders(session),
            Err(refusal) => println!("the line is not doubled: {refusal}"),
        }
        let trains: Vec<_> = session.world.trains.values().cloned().collect();
        for train in trains.iter().cycle().take(6) {
            if let Some(stop) = train.route.first() {
                let buy = Command::BuyTrain {
                    station: stop.station,
                    engine: train.engine,
                    wagons: train.wagons.clone(),
                };
                if session.apply(buy).is_ok() {
                    let newest = session.world.trains.last_key_value();
                    let id = *newest.expect("a train was bought").0;
                    let stops = train.route.clone();
                    let _ = session.apply(Command::SetRoute { train: id, stops });
                }
            }
            for _ in 0..1_500 {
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
                        course: Course::default(),
                    };
                    world.plan(&lay).is_ok().then_some((lay, at, way))
                })
            })
        });
        let (lay, at, way) = line?;
        self.game.session.apply(lay).ok()?;
        Some((at, way))
    }

    /// The first straight track over open ground, through a hill or in a deep cutting, that `wanted`
    /// likes and that has room for a station at both ends.
    fn find_hill(&self, reach: f64, wanted: fn(&World, &Command, &Survey) -> bool) -> Option<Hill> {
        const SIDE: i32 = 22;
        let world = &self.game.session.world;
        let land = &world.land;
        for cell in 0..SIDE * SIDE {
            let place = DVec2::new(f64::from(cell % SIDE), f64::from(cell / SIDE));
            let at = (place - DVec2::splat(f64::from(SIDE - 1) / 2.0)) * 140.0;
            for turn in 0..6 {
                let way = turned(DVec2::X, f64::from(turn) * std::f64::consts::PI / 6.0);
                let ends = [at - way * reach, at + way * reach];
                let ridge = land.height(at) - land.height(ends[0]).max(land.height(ends[1]));
                if ridge < 8.0 {
                    continue;
                }
                let lay = lay(ends.map(Anchor::Ground), Course::default());
                let Ok(plan) = world.survey(&lay) else {
                    continue;
                };
                let heading = way.y.atan2(way.x);
                let has_room = [ends[0] - way * 75.0, ends[1] + way * 75.0]
                    .iter()
                    .all(|at| {
                        let site = StationSite::Ground { at: *at, heading };
                        world.survey(&Command::BuildStation(site)).is_ok()
                    });
                let hill = Hill { at, way, ends };
                if has_room && wanted(world, &lay, &plan.surveys[0]) && self.takes_line(&hill) {
                    return Some(hill);
                }
            }
        }
        None
    }

    /// Whether a line with its stations can be laid there; the stations fix its ends' heights.
    fn takes_line(&self, hill: &Hill) -> bool {
        lay_hill(&mut self.game.session.clone(), hill).is_ok()
    }

    /// Lays a line along `hill` with a station at each end and a train.
    fn hill_line(&mut self, hill: &Hill) -> Result<(), Refusal> {
        let session = &mut self.game.session;
        let stations = lay_hill(session, hill)?;
        session.apply(Command::BuyTrain {
            station: stations[0],
            engine: Engine::Tank,
            wagons: vec![Wagon::Coach; 4],
        })?;
        let train = *session.world.trains.last_key_value().expect("bought").0;
        let stops = stations.iter().map(|station| Stop {
            station: *station,
            full_load: false,
        });
        let stops = stops.collect();
        session.apply(Command::SetRoute { train, stops })?;
        Ok(())
    }

    /// Lays a second track along the line through `hill`, once no train is in the way.
    fn double_hill(&mut self, hill: &Hill) {
        let session = &mut self.game.session;
        let near = session
            .world
            .network
            .nearest(hill.at + hill.way * 396.0, 2.0);
        let second = |left| Command::LaySecond {
            at: near.expect("the line lies along the hill"),
            left,
            reach: None,
            sign: Vec::new(),
        };
        let done = session.apply(second(true));
        match done.or_else(|_| session.apply(second(false))) {
            Err(refusal) => println!("the tunnel is not doubled: {refusal}"),
            Ok(()) => wait_for_orders(session),
        }
    }

    /// Does the first thing to the line that makes its trains lock each other in, and shows the train
    /// that is told to go.
    fn lock_in(&mut self) {
        let world = &self.game.session.world;
        let open = world.network.segments.iter();
        let open = open.filter(|(_, track)| track.station.is_none());
        let deeds = open.flat_map(|(id, track)| {
            let signal = |forward| Command::PlaceSignal {
                at: Spot {
                    segment: *id,
                    along: track.length() / 2.0,
                },
                forward,
                kind: SignalKind::Block,
                every: None,
            };
            [Command::Remove(*id), signal(true), signal(false)]
        });
        let found = deeds.into_iter().find_map(|deed| {
            let mut after = world.clone();
            after.apply(&deed).ok()?;
            let mut lookout = Lookout::default();
            lookout.look(&after);
            while lookout.go_on(&after) {}
            let jam = lookout.jam()?;
            let is_told = jam.trains.len() > 1 && jam.at > after.tick + MONTH / 2;
            let train = jam.cure.as_ref()?.train()?;
            is_told.then_some((deed, train, lookout))
        });
        let Some((deed, train, lookout)) = found else {
            println!("nothing locks the trains in");
            return;
        };
        self.game.give(deed);
        self.game.lookout = lookout;
        self.game.show_train(train);
        self.game.camera.wanted.1 = 900.0;
    }

    /// The tunnel nearest to `at`.
    fn bore_near(&self, at: DVec2) -> Option<Bore> {
        let world = &self.game.session.world;
        let far = |bore: &Bore| {
            let segment = &world.network.segments[&bore.segment];
            let tunnel = &segment.tunnels[bore.index];
            let middle = (tunnel.from + tunnel.to) / 2.0;
            segment.path.at(middle).0.distance(at)
        };
        let bores = world.bores().map(|(bore, _)| bore);
        bores.min_by(|a, b| far(a).total_cmp(&far(b)))
    }

    /// Waits until a train is as far into the tunnel as `wanted` says, from none to all of it, and
    /// goes before the mouth it came in by, or to the middle of the tunnel.
    fn see_tunnel(&mut self, at: DVec2, wanted: std::ops::Range<f64>, distance: f64) {
        let Some(bore) = self.bore_near(at) else {
            println!("there is no tunnel");
            return;
        };
        // The mouth that fewer trees hide, for a train on its way in.
        let is_open_at_start = {
            let world = &self.game.session.world;
            let tunnel = world.tunnel(bore).expect("it stands");
            let path = &world.network.segments[&bore.segment].path;
            let woods = |along: f64, sign: f64| {
                let (at, way) = path.at(along);
                let before = |far: f64| world.land.woods(at + way * sign * far);
                before(20.0) + before(50.0)
            };
            woods(tunnel.from, -1.0) <= woods(tunnel.to, 1.0)
        };
        for _ in 0..8 * MONTH {
            let world = &self.game.session.world;
            let tunnel = world.tunnel(bore).expect("it stands");
            let segment = &world.network.segments[&bore.segment];
            let share = tunnel.length() * 0.5;
            let inside = world.trains.iter().find_map(|(id, train)| {
                let (leg, along) = train.locate(&world.network, train.front);
                let deep = if leg.forward {
                    along - tunnel.from
                } else {
                    tunnel.to - along
                };
                let is_there = leg.segment == bore.segment
                    && wanted.contains(&(deep / share))
                    && (wanted.end > 0.9 || leg.forward == is_open_at_start);
                is_there.then_some((*id, leg.forward))
            });
            if let Some((id, forward)) = inside {
                if wanted.end > 0.9 {
                    let (at, way) = segment.path.at(tunnel.from + share);
                    self.look(at, distance, way.x.atan2(-way.y) + 1.1, 0.75);
                    self.game.chosen = Some(Chosen::Train(id));
                } else {
                    let (along, sign) = if forward {
                        (tunnel.from, -1.0)
                    } else {
                        (tunnel.to, 1.0)
                    };
                    let (at, way) = segment.path.at(along);
                    let out = way * sign;
                    let yaw = (-out.x).atan2(out.y) + 0.45;
                    self.look(at + out * 18.0, distance, yaw, 0.32);
                }
                return;
            }
            self.game.session.world.tick();
        }
        println!("no train came through the tunnel");
    }

    /// Waits until a train passes within `reach` of `at`.
    fn wait_near(&mut self, at: DVec2, reach: f64) {
        for _ in 0..8 * MONTH {
            let world = &self.game.session.world;
            let is_near = world.trains.values().any(|train| {
                let (leg, along) = train.locate(&world.network, train.front);
                let path = &world.network.segments[&leg.segment].path;
                path.at(along).0.distance(at) < reach
            });
            if is_near {
                return;
            }
            self.game.session.world.tick();
        }
        println!("no train came by");
    }

    /// Points at where the piece of track along `hill` ends, begun at its other end.
    fn plan_along(&mut self, hill: &Hill) {
        self.game.take_tool(Tool::Track);
        self.look(hill.at, 1_300.0, hill.way.x.atan2(-hill.way.y) - 1.7, 0.85);
        self.game.start = Some(Anchor::Ground(hill.ends[0]));
        let aim = hill.ends[1];
        let world = &self.game.session.world;
        let point = DVec3::new(aim.x, world.land.height(aim), aim.y);
        if let Some(pixel) = self.game.camera.project(point, self.size) {
            self.pointer = pixel;
            let pointer = Pointer {
                at: pixel,
                ..Pointer::default()
            };
            // It is weighed against other ways once the pointer rests.
            for _ in 0..3 {
                self.game.point(&pointer, self.size, false);
            }
        }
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
            "charters" => {
                self.game.show_charters();
                self.game.charters.finish(&self.game.session.world);
                self.game.looked_at = Some(1);
            }
            "charter" => {
                // As if the company had been founded for the pit.
                if let Some(charter) = world.charter_of(Kind::Pit) {
                    let world = &mut self.game.session.world;
                    world.scenario.charter = charter;
                    world.tally = Tally::of(charter);
                }
                self.game.shows_charter = true;
                self.look(DVec2::ZERO, 1_700.0, 0.45, 0.9);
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
            "platform" => {
                // Where the most people wait.
                let waiting = |station: &&railhead_sim::world::Station| station.waiting[0] as i64;
                if let Some(station) = world.stations.values().max_by_key(waiting) {
                    let (at, heading) = (station.at, station.heading);
                    self.look(at, 92.0, heading.x.atan2(-heading.y) - 0.7, 0.5);
                }
            }
            "boarding" => {
                // Wait for coaches to stop where people wait.
                for _ in 0..3 * MONTH {
                    let world = &self.game.session.world;
                    let stops = |train: &&railhead_sim::train::Train| {
                        train.wagons.contains(&railhead_sim::cargo::Wagon::Coach)
                            && matches!(train.doing, Doing::Standing { station, since }
                                if since == world.tick && world.stations[&station].waiting[0] > 24.0)
                    };
                    if let Some(train) = world.trains.values().find(stops) {
                        let (leg, along) = train.locate(&world.network, train.front - 50.0);
                        let segment = &world.network.segments[&leg.segment];
                        let (at, heading) = segment.path.at(along);
                        let left = world.stations.values().flat_map(|s| &s.platforms);
                        let left = left.clone().any(|p| p.segment == leg.segment && p.left);
                        let side = if left {
                            0.75
                        } else {
                            0.75 + std::f64::consts::PI
                        };
                        self.look(at, 95.0, heading.x.atan2(-heading.y) + side, 0.55);
                        return;
                    }
                    self.game.session.world.tick();
                }
                println!("nobody boards a train");
            }
            "pasture" => {
                let near = |at: DVec2| {
                    let segments = world.network.segments.values();
                    let off = segments.map(|segment| segment.path.nearest(at).1);
                    off.fold(f64::MAX, f64::min)
                };
                let herds = self.view.herds();
                let herd = herds.min_by(|a, b| near(*a).total_cmp(&near(*b)));
                if let Some(at) = herd {
                    self.look(at, 105.0, 0.6, 0.55);
                }
            }
            "field" => {
                // Where a track runs deepest through what is sown.
                let farmland = Farmland::new(&world.land, &world.sites);
                let sown = farmland.fields.iter().filter(|f| f.crop != Crop::Pasture);
                let deep =
                    |field: &Field, at: DVec2| (field.half - field.local(at).abs()).min_element();
                let crossed = world.network.segments.values().flat_map(|segment| {
                    let steps = (segment.path.length() / 10.0) as usize;
                    (0..=steps).map(|step| segment.path.at(step as f64 * 10.0))
                });
                let places = sown.flat_map(|field| {
                    let place = move |(at, way)| (deep(field, at), at, way);
                    crossed.clone().map(place)
                });
                let place = places.max_by(|a, b| a.0.total_cmp(&b.0));
                match place.filter(|place| place.0 > 0.0) {
                    Some((_, at, way)) => self.look(at, 170.0, way.x.atan2(-way.y) + 0.8, 0.62),
                    None => println!("no track runs through a field"),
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
                            course: Course::default(),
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
            "survey" => {
                // The ways from the mine beyond the range to the works.
                let at = |kind| world.sites.iter().position(|site| site.kind == kind);
                let ends = [at(SiteKind::Colliery), at(SiteKind::Works)];
                if let [Some(from), Some(to)] = ends {
                    let [a, b] = [from, to].map(|index| world.sites[index].at);
                    let way = b - a;
                    self.look(
                        a.midpoint(b),
                        way.length() * 1.5,
                        way.y.atan2(way.x) + 1.6,
                        1.0,
                    );
                    self.game.take_tool(Tool::Survey);
                    self.game.ask_surveyor(a);
                    self.game.ask_surveyor(b);
                    if let Some(enquiry) = &mut self.game.enquiry {
                        enquiry.finish();
                    }
                }
            }
            "remedy" => {
                // What can be done about the line the first train runs on.
                let train = world.trains.values().next();
                let stops = train.map(|train| train.route.iter().map(|stop| stop.station));
                let ends: Vec<DVec2> = stops
                    .into_iter()
                    .flatten()
                    .map(|id| world.stations[&id].at)
                    .collect();
                if let [a, b] = ends[..] {
                    let way = b - a;
                    self.look(
                        a.midpoint(b),
                        way.length() * 1.6,
                        way.y.atan2(way.x) + 1.6,
                        1.0,
                    );
                    self.game.take_tool(Tool::Survey);
                    self.game.ask_surveyor(a);
                    self.game.ask_surveyor(b);
                    if let Some(enquiry) = &mut self.game.enquiry {
                        enquiry.finish();
                    }
                }
            }
            "locks" => self.lock_in(),
            "compare" => match self.hill {
                Some(hill) => self.plan_along(&hill),
                None => println!("no hill worth a tunnel"),
            },
            "tunnel" | "course" | "tunnel-double" => {
                let Some(hill) = self.hill else {
                    return;
                };
                if self.bore_near(hill.at).is_none()
                    && let Err(refusal) = self.hill_line(&hill)
                {
                    println!("no line through the hill: {refusal}");
                }
                if name == "tunnel-double" {
                    self.double_hill(&hill);
                }
                match name {
                    "course" => self.see_tunnel(hill.at, 0.8..1.4, 620.0),
                    "tunnel" => self.see_tunnel(hill.at, 0.1..0.3, 95.0),
                    _ => self.see_tunnel(hill.at, 0.1..0.2, 105.0),
                }
            }
            "cutting" => match self.find_hill(260.0, is_cutting) {
                Some(hill) => {
                    if let Err(refusal) = self.hill_line(&hill) {
                        println!("no line through the cutting: {refusal}");
                    }
                    self.wait_near(hill.at, 45.0);
                    let yaw = hill.way.x.atan2(-hill.way.y) + 0.35;
                    self.look(hill.at, 130.0, yaw, 0.36);
                }
                None => println!("no hill for a cutting"),
            },
            _ => {}
        }
    }
}

const PICTURES: [&str; 33] = [
    "overview",
    "town",
    "forest",
    "sawmill",
    "mine",
    "colliery",
    "ironworks",
    "slope",
    "station",
    "platform",
    "boarding",
    "pasture",
    "train",
    "bridge",
    "build",
    "survey",
    "remedy",
    "locks",
    "charter",
    "title",
    "charters",
    // From here on the main line of `Stage::main_line`.
    "double",
    "junction",
    "signals",
    "traffic",
    "field",
    "level",
    "over",
    // And from here on the lines through the hills.
    "compare",
    "tunnel",
    "course",
    "tunnel-double",
    "cutting",
];
/// The first of the pictures that show the busy main line.
const MAIN_LINE: usize = 21;
/// The first of those of the hills.
const HILLS: usize = 28;

/// Writes the pictures into `directory`, or only those `only` names, with commas between, and the game they show as the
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
    let mut stage = Stage::new(seed, Scenario::FIRST_PAYING_LINE, size, 6)?;
    // The game `check-web.mjs` goes on with has the money for all it builds.
    let mut rich = Session::new(
        seed,
        Scenario {
            cash: 3_000_000 * POUND,
            ..Scenario::FIRST_PAYING_LINE
        },
    );
    run(&mut rich, 6);
    let (places, half) = clicks(&rich);
    for (name, session) in [("game.json", &rich), ("half.json", &half)] {
        let text = serde_json::to_string(&session.record()).map_err(|error| error.to_string())?;
        std::fs::write(directory.join(name), text).map_err(|error| error.to_string())?;
    }
    std::fs::write(directory.join("clicks.json"), places.to_string())
        .map_err(|error| error.to_string())?;
    let mut busy = false;
    for (index, name) in PICTURES.into_iter().enumerate() {
        if only.is_some_and(|only| only.split(',').all(|only| only != name)) {
            continue;
        }
        if index >= HILLS && stage.hill.is_none() {
            stage.game.page = Page::Play;
            stage.game.session.world.cash += 2_000_000 * POUND;
            stage.hill = stage.find_hill(440.0, is_worth_boring);
        }
        if (MAIN_LINE..HILLS).contains(&index) && !std::mem::replace(&mut busy, true) {
            stage.game.page = Page::Play;
            stage.main_line();
        }
        stage.stage(name);
        // Time for the smoke to rise; where a train is to be seen, not so much that it gets away.
        let waits = matches!(
            name,
            "boarding"
                | "train"
                | "bridge"
                | "over"
                | "level"
                | "tunnel"
                | "tunnel-double"
                | "cutting"
                | "slope"
        );
        for _ in 0..if waits { 40 } else { 200 } {
            stage.pass(0.05);
        }
        stage.draw()?;
        let path = directory.join(format!("{name}.png"));
        stage.save(&path)?;
        println!("{}", path.display());
        stage.game.take_tool(Tool::Look);
        stage.game.traffic = false;
        stage.game.shows_charter = false;
        stage.game.page = Page::Play;
        stage.game.chosen = None;
        stage.pointer = Vec2::ZERO;
    }
    Ok(())
}

/// Times `count` frames of a railway `months` old from far, from the middle, over its busiest station and close to that.
///
/// # Errors
///
/// If there is no adapter.
pub fn frames(count: u64, months: u64, seed: u64, size: (u32, u32)) -> Result<(), String> {
    let begun = Instant::now();
    let mut stage = Stage::new(seed, Scenario::FIRST_PAYING_LINE, size, months)?;
    let world = &stage.game.session.world;
    println!(
        "built in {:.2} s, {} trains, {} stations",
        begun.elapsed().as_secs_f64(),
        world.trains.len(),
        world.stations.len()
    );
    let calls =
        |station: &&railhead_sim::world::Station| station.waiting.iter().sum::<f64>() as i64;
    let busiest = world.stations.values().max_by_key(calls);
    let busiest = busiest.map_or(DVec2::ZERO, |station| station.at);
    let views = [
        ("far", DVec2::ZERO, 3_000.0),
        ("middle", busiest, 1_200.0),
        ("station", busiest, 300.0),
        ("close", busiest, 95.0),
    ];
    for (name, at, distance) in views {
        stage.look(at, distance, 0.45, 0.7);
        for _ in 0..60 {
            stage.pass(1.0 / 60.0);
            stage.draw()?;
        }
        let mut spent = [0.0; 2];
        let mut worst: f64 = 0.0;
        for _ in 0..count.max(1) {
            let begun = Instant::now();
            stage.pass(1.0 / 60.0);
            spent[0] += begun.elapsed().as_secs_f64();
            stage.draw()?;
            let all = begun.elapsed().as_secs_f64();
            spent[1] += all;
            worst = worst.max(all);
        }
        let [update, all] = spent.map(|seconds| seconds * 1000.0 / count.max(1) as f64);
        println!(
            "{name}: {all:.1} ms a frame, {update:.2} ms of it the update, at worst {:.1} ms",
            worst * 1000.0
        );
    }
    Ok(())
}
