//! What the company was founded to do, in words: the page where one of the charters is taken, how far
//! along it is, and what a train or a line does for it.
use std::time::Duration;

use glam::Vec2;
use railhead_sim::cargo::Cargo;
use railhead_sim::charter::{Charter, DIVIDEND, Kind, OFFERED, Standing, speed};
use railhead_sim::errand::Errand;
use railhead_sim::places::Site;
use railhead_sim::scenario::FIRST_YEAR;
use railhead_sim::survey::POUND;
use railhead_sim::train::Trip;
use railhead_sim::world::{MONTH, World};
use web_time::Instant;

use crate::game::{Chosen, Game, MONTHS, Page, Tool, pounds};
use crate::ui::{Align, Area, BRASS, FADED, GREEN, PAPER, RED, Ui};

const LINE: f32 = 21.0;
/// The time of a frame that goes into drawing up charters: nothing else happens meanwhile.
const SHIFT: Duration = Duration::from_millis(60);

/// The charters the company chooses from. Drawing one up takes a survey, so they come one by one.
#[derive(Debug, Default)]
pub struct Offers {
    pub drawn: Vec<Charter>,
    /// The kinds still to be tried, the last one first, and the one that is being drawn up.
    kinds: Vec<Kind>,
    work: Option<Errand<Option<Charter>>>,
}

impl Offers {
    /// Begins to draw up the charters, unless that is done already.
    pub fn begin(&mut self) {
        if self.drawn.is_empty() {
            let profit = DIVIDEND;
            self.drawn.push(Charter::Dividend { profit });
            self.kinds = Kind::ALL.into_iter().rev().collect();
        }
    }

    /// Whether there are more to come.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.work.is_some() || !self.kinds.is_empty()
    }

    /// Does the next bit.
    pub fn go_on(&mut self, world: &World) {
        let begun = Instant::now();
        while self.is_open() && begun.elapsed() < SHIFT {
            let work = match &mut self.work {
                Some(work) => work,
                None => {
                    let kind = self.kinds.pop().expect("one is left");
                    self.work.insert(world.drawing(kind))
                }
            };
            if let Some(found) = work.go_on() {
                self.drawn.extend(found);
                self.work = None;
            }
        }
    }

    /// Draws them all up in one go.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn finish(&mut self, world: &World) {
        while self.is_open() {
            self.go_on(world);
        }
    }
}

/// `number` with a comma for each thousand.
#[must_use]
pub fn many(number: f64) -> String {
    pounds((number.max(0.0) * POUND as f64).round() as i64).replace('£', "")
}

fn place(world: &World, index: usize) -> &str {
    &world.sites[index].name
}

/// What the charter asks, as an order.
#[must_use]
pub fn asks(world: &World, charter: &Charter) -> String {
    match *charter {
        Charter::Dividend { profit } => format!("Make {} of operating profit", pounds(profit)),
        Charter::Feed {
            cargo,
            place: index,
            units,
        } => format!(
            "Bring {} units of {} to {}",
            many(f64::from(units)),
            cargo.name().to_lowercase(),
            place(world, index)
        ),
        Charter::Join {
            towns: [a, b],
            people,
            speed,
        } => format!(
            "Carry {} people between {} and {} at {speed} km/h or more",
            many(f64::from(people)),
            place(world, a),
            place(world, b)
        ),
    }
}

/// What it wants of a railway, for who has to choose.
fn advice(charter: &Charter) -> [&'static str; 3] {
    match charter {
        Charter::Dividend { .. } => [
            "Any line that pays is right. What it cost",
            "to build does not count against it, but",
            "money spent late has no time to pay.",
        ],
        Charter::Feed { .. } => [
            "One line, and all it can carry: long trains,",
            "a climb they get up, and a second track",
            "before the first is full.",
        ],
        Charter::Join { .. } => [
            "The speed counts as the crow flies, so a",
            "way round is slow however fast it is run.",
            "A train that waits in a loop comes late.",
        ],
    }
}

/// The places a charter is about: those it names, and those that send what it wants.
#[must_use]
pub fn sites(world: &World, charter: &Charter) -> Vec<usize> {
    let mut sites = charter.places();
    let sends = |site: &Site| match charter {
        Charter::Feed { cargo, .. } => site.offers(*cargo),
        _ => false,
    };
    let all = world.sites.iter().enumerate();
    sites.extend(all.filter(|(_, site)| sends(site)).map(|(index, _)| index));
    sites
}

/// The last month there is for it.
#[must_use]
pub fn last_month(world: &World) -> String {
    format!("Dec {}", FIRST_YEAR + world.scenario.years - 1)
}

/// The month so many months from now.
fn month_in(world: &World, months: f64) -> String {
    let (year, month) = world.date();
    let month = month - 1 + months.ceil() as u32;
    format!("{} {}", MONTHS[month as usize % 12], year + month / 12)
}

/// Whether the company is on course, in a few words.
#[must_use]
pub fn course(world: &World) -> (String, u32) {
    let standing = world.standing();
    if standing.is_met() {
        return ("met".into(), GREEN);
    }
    match standing.ahead {
        Some(months) if months <= world.months_left() as f64 => {
            (format!("on course for {}", month_in(world, months)), GREEN)
        }
        // One line pays little in its first months, whatever becomes of it.
        _ if !world.trains.is_empty() && world.tick < 12 * MONTH => {
            ("too early to tell".into(), BRASS)
        }
        Some(months) if months < 600.0 => (
            format!("too slow: {} at this pace", month_in(world, months)),
            RED,
        ),
        _ if world.trains.is_empty() => ("nothing runs for it yet".into(), FADED),
        _ => ("not on course yet".into(), BRASS),
    }
}

/// How far along the company is, in a line.
fn along(world: &World, standing: &Standing) -> String {
    let (done, asked) = (standing.done, standing.asked);
    match world.scenario.charter {
        Charter::Dividend { profit } => {
            format!("Profit {} of {}", pounds(world.profit()), pounds(profit))
        }
        Charter::Feed { cargo, .. } => {
            format!(
                "{} brought: {} of {}",
                cargo.name(),
                many(done),
                many(asked)
            )
        }
        Charter::Join { .. } => format!("People joined: {} of {}", many(done), many(asked)),
    }
}

/// The charter at the top: what is done, whether that is enough, and a bar. Opens the panel.
pub fn top(ui: &mut Ui, game: &mut Game, mut area: Area) {
    let world = &game.session.world;
    let standing = world.standing();
    if area.contains(ui.pointer) {
        ui.fill(area, 4.0, 0x36424a, 1.0);
    }
    let whole = area;
    let mut row = area.row(18.0);
    let (text, color) = course(world);
    ui.text(
        row.right(ui.width(&text, 13.0) + 4.0),
        &text,
        13.0,
        color,
        Align::Right,
    );
    let text = along(world, &standing);
    ui.text(row, &text, 14.0, PAPER, Align::Left);
    area.row(4.0);
    let share = (standing.done / standing.asked) as f32;
    let color = if share < 0.0 { RED } else { GREEN };
    ui.bar(area.row(7.0), share, color);
    if ui.take(whole) {
        game.shows_charter ^= true;
        if game.shows_charter {
            game.take_tool(Tool::Look);
            game.chosen = None;
            game.traffic = false;
        }
    }
}

/// The lines of the panel: what is asked, what is done and what is needed.
fn lines(world: &World) -> Vec<(String, u32)> {
    let charter = &world.scenario.charter;
    let standing = world.standing();
    let mut lines = vec![(
        format!("By {}, {}", last_month(world), course(world).0),
        course(world).1,
    )];
    lines.push((along(world, &standing), PAPER));
    let left = world.months_left().max(1) as f64;
    if !standing.is_met() {
        let needed = (standing.asked - standing.done) / left;
        let color = if standing.pace >= needed {
            GREEN
        } else {
            BRASS
        };
        let show = |amount: f64| match charter {
            Charter::Dividend { .. } => pounds((amount * POUND as f64) as i64),
            _ => many(amount),
        };
        lines.push((format!("Of late {} a month", show(standing.pace)), color));
        lines.push((
            format!("Needed from now on: {} a month", show(needed)),
            PAPER,
        ));
    }
    if world.cash < 0 {
        lines.push(("Not met while the company is in debt".into(), RED));
    }
    lines
}

/// All there is to know about the charter, at the left. Returns whether it was closed.
pub fn panel(ui: &mut Ui, game: &mut Game) {
    let world = &game.session.world;
    let charter = world.scenario.charter;
    let lines = lines(world);
    let asked = wrap(ui, &asks(world, &charter), 15.0, 292.0);
    let advice = advice(&charter);
    let named = sites(world, &charter);
    let named: Vec<usize> = match charter {
        Charter::Feed { .. } | Charter::Join { .. } => named,
        _ => Vec::new(),
    };
    let count = asked.len() + lines.len() + advice.len();
    let height = 74.0 + LINE * count as f32 + 32.0 * named.len() as f32;
    let panel = Area::new(12.0, 66.0, 318.0, height);
    ui.panel(panel);
    let mut area = panel.inset(12.0);
    let mut head = area.row(26.0);
    let closed = ui.button(head.right(26.0), "x", false);
    ui.text(head, charter.name(), 20.0, BRASS, Align::Left);
    area.row(6.0);
    for line in &asked {
        ui.text(area.row(LINE), line, 15.0, PAPER, Align::Left);
    }
    area.row(6.0);
    for (line, color) in &lines {
        ui.text(area.row(LINE), line, 15.0, *color, Align::Left);
    }
    area.row(6.0);
    let mut picked = None;
    for index in named {
        let mut row = area.row(32.0);
        row.size.y = 27.0;
        if ui.button(row, place(world, index), false) {
            picked = Some(index);
        }
    }
    area.row(6.0);
    for line in advice {
        ui.text(area.row(LINE), line, 13.0, FADED, Align::Left);
    }
    if let Some(index) = picked {
        let at = world.sites[index].at;
        game.camera.wanted = (at, game.camera.wanted.1.min(1_200.0));
        game.choose(Some(Chosen::Site(index)));
        game.shows_charter = false;
    }
    if closed {
        game.shows_charter = false;
    }
}

/// `text` in lines no wider than `width`.
fn wrap(ui: &Ui, text: &str, size: f32, width: f32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let line = lines.last_mut().expect("there is one");
        let longer = if line.is_empty() {
            word.to_string()
        } else {
            format!("{line} {word}")
        };
        if line.is_empty() || ui.width(&longer, size) <= width {
            *line = longer;
        } else {
            lines.push(word.to_string());
        }
    }
    lines
}

/// The page where the company gets its charter: the map, and the offers below it.
pub fn choose(ui: &mut Ui, game: &mut Game) {
    const CARD: Vec2 = Vec2::new(322.0, 206.0);
    let world = &game.session.world;
    // The places stay where they are while the offers come in.
    let count = OFFERED as f32;
    let width = count * (CARD.x + 12.0) + 12.0;
    let height = CARD.y + 62.0;
    let mut area = Area::new(
        (ui.size.x - width) / 2.0,
        ui.size.y - height - 12.0,
        width,
        height,
    );
    ui.panel(area);
    let mut head = area.row(48.0).inset(10.0);
    let is_back = ui.button(head.right(120.0), "Another map", false);
    head.column(4.0);
    let title = format!(
        "What is the company for? It has {}, and until {} to meet its charter.",
        pounds(world.scenario.cash),
        last_month(world)
    );
    ui.text(head, &title, 17.0, PAPER, Align::Left);
    area.column(12.0);
    let (mut looked_at, mut taken) = (None, None);
    for (index, charter) in game.charters.drawn.iter().enumerate() {
        let mut card = area.column(CARD.x);
        area.column(12.0);
        card.size.y = CARD.y;
        let is_hot = card.contains(ui.pointer);
        if is_hot {
            looked_at = Some(index);
        }
        ui.fill(card, 6.0, if is_hot { 0x36424a } else { 0x2a343b }, 1.0);
        let mut card = card.inset(12.0);
        ui.text(card.row(28.0), charter.name(), 20.0, BRASS, Align::Left);
        let asks = wrap(ui, &asks(world, charter), 15.0, CARD.x - 26.0);
        let mut text = card.row(2.0 * LINE + 6.0);
        for line in asks {
            ui.text(text.row(LINE), &line, 15.0, PAPER, Align::Left);
        }
        for line in advice(charter) {
            ui.text(card.row(19.0), line, 13.0, FADED, Align::Left);
        }
        card.row(8.0);
        if ui.button(card.row(34.0), "Take this charter", is_hot) {
            taken = Some(index);
        }
    }
    if game.charters.drawn.len() < OFFERED {
        let mut card = area.column(CARD.x);
        card.size.y = CARD.y;
        let text = if game.charters.is_open() {
            "The surveyor looks at the land ..."
        } else {
            "This land allows no other charter."
        };
        ui.text(card, text, 15.0, FADED, Align::Center);
    }
    // On the map the places of the last one looked at stay marked.
    game.looked_at = looked_at.or(game.looked_at);
    if is_back {
        game.page = Page::Title;
    } else if let Some(index) = taken {
        game.found(index);
    }
}

/// The names of the places over the map while a charter is chosen.
pub fn names(ui: &mut Ui, game: &Game) {
    let world = &game.session.world;
    let charter = game
        .looked_at
        .and_then(|index| game.charters.drawn.get(index));
    let marked = charter.map_or(Vec::new(), |charter| sites(world, charter));
    for (index, site) in world.sites.iter().enumerate() {
        let up = world.land.height(site.at) + 30.0;
        let at = glam::DVec3::new(site.at.x, up, site.at.y);
        let Some(at) = game.camera.project(at, ui.size) else {
            continue;
        };
        let size = Vec2::new(ui.width(&site.name, 14.0) + 14.0, 20.0);
        let area = Area {
            at: at - size * Vec2::new(0.5, 1.0),
            size,
        };
        let is_marked = marked.contains(&index);
        let (back, ink) = if is_marked {
            (BRASS, crate::ui::INK)
        } else {
            (crate::ui::INK, PAPER)
        };
        ui.fill(area, 5.0, back, if is_marked { 0.95 } else { 0.72 });
        ui.text(area, &site.name, 14.0, ink, Align::Center);
    }
}

/// What a place has to do with the charter, under its name on the map.
#[must_use]
pub fn tag(world: &World, index: usize) -> Option<String> {
    match world.scenario.charter {
        Charter::Feed { cargo, place, .. } if place == index => {
            Some(format!("charter: {}", cargo.name().to_lowercase()))
        }
        Charter::Join { towns, .. } if towns.contains(&index) => Some("charter: join".into()),
        _ => None,
    }
}

/// Whether the last load of a train between two places counted, if the charter is about it.
#[must_use]
pub fn trip_line(
    world: &World,
    trip: &Trip,
    serves: [&[(usize, f64)]; 2],
) -> Option<(String, u32)> {
    let charter = &world.scenario.charter;
    if !charter.wants(trip.cargo, serves[0], serves[1]) {
        return None;
    }
    let least = charter.least_speed();
    let made = speed(trip.distance, trip.seconds);
    Some(if made < least {
        (
            format!(
                "Too slow for the charter, by {:.0} km/h",
                (least - made).max(1.0)
            ),
            RED,
        )
    } else {
        ("Counts for the charter".into(), GREEN)
    })
}

/// How the end is told: the heading and the line under it.
#[must_use]
pub fn ending(world: &World, is_won: bool) -> (&'static str, String) {
    let standing = world.standing();
    let (done, asked) = (many(standing.done), many(standing.asked));
    let only = if is_won { "" } else { "Only " };
    match world.scenario.charter {
        Charter::Dividend { .. } => (
            "The railway pays",
            format!("{only}{} of operating profit", pounds(world.profit())),
        ),
        Charter::Feed {
            cargo,
            place: index,
            ..
        } => (
            "The pit is worked",
            if is_won {
                format!(
                    "{done} units of {} for {}",
                    lower(cargo),
                    place(world, index)
                )
            } else {
                format!("Only {done} of {asked} units of {}", lower(cargo))
            },
        ),
        Charter::Join { towns: [a, b], .. } => (
            "The towns are joined",
            if is_won {
                format!(
                    "{done} people between {} and {}",
                    place(world, a),
                    place(world, b)
                )
            } else {
                format!("Only {done} of {asked} people")
            },
        ),
    }
}

fn lower(cargo: Cargo) -> String {
    cargo.name().to_lowercase()
}
