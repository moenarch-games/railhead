//! The surveyor: asked for the ways between two places, it shows them side by side, on the map and
//! in figures, and has the one that is taken laid.

use std::time::Duration;

use glam::DVec2;
use railhead_sim::autoplay::{Aid, Gain, Hinge, Left, MONTHS, Remedy, Style, Trust};
use railhead_sim::cargo::Cargo;
use railhead_sim::errand::Errand;
use railhead_sim::forecast;
use railhead_sim::survey::{Money, POUND, Refusal};
use railhead_sim::surveyor::{End, Found, Proposal, Service};
use railhead_sim::track::Segment;
use railhead_sim::train::Engine;
use railhead_sim::world::{REACH, World};
use web_time::Instant;

use crate::game::{Game, Tool, pounds};
use crate::tunnels::{course_of, on_the_land};
use crate::ui::{Align, Area, BRASS, FADED, GREEN, PAPER, RED, Ui};
use crate::view::Mark;

/// What the ways are drawn in: round, over and through the hills; and what can be done about a line
/// that is there, in the order of [`Remedy::ALL`].
const COLORS: [u32; 3] = [0x7fc4e8, 0xf0a94a, 0xd98be0];
const REMEDIES: [u32; 4] = [0xe8e0c8, 0x7fc4e8, 0xf0a94a, 0x9be07a];
const STYLES: [Style; 3] = [Style::ROUND, Style::OVER, Style::THROUGH];
/// How near to a place a click means it, in metres.
const NEAR: f64 = 260.0;
/// The same for a station.
const HERE: f64 = 90.0;
const LABELS: f32 = 104.0;
const COLUMN: f32 = 112.0;
const LINE: f32 = 21.0;

/// The least and the most time of a frame the surveyor takes; in between, as long as the picture
/// does.
const SHIFT: [Duration; 2] = [Duration::from_millis(8), Duration::from_millis(50)];

/// What was asked, and what is known so far.
#[derive(Debug)]
pub struct Enquiry {
    pub ends: [End; 2],
    /// The railway when it was asked: everything is worked out for that one, while time goes on.
    asked: Box<World>,
    /// The line there is, where the two are joined already.
    now: Option<(forecast::Course, Option<Service>)>,
    ways: Vec<Way>,
    /// How the company fares if it leaves the line as it is, once that is known.
    left: Option<Left>,
    leaving: Option<Errand<Left>>,
    /// The way that is being surveyed.
    work: Option<Errand<Found>>,
}

#[derive(Debug)]
struct Way {
    name: &'static str,
    color: u32,
    found: Found,
}

impl Enquiry {
    #[must_use]
    pub fn new(world: &World, ends: [End; 2]) -> Self {
        let now = match ends {
            [End::Station(from), End::Station(to)] => world.line(from, to),
            _ => None,
        };
        Self {
            ends,
            asked: Box::new(world.clone()),
            now,
            ways: Vec::new(),
            left: None,
            leaving: None,
            work: None,
        }
    }

    fn is_done(&self) -> bool {
        let all = if self.now.is_some() {
            Remedy::ALL.len()
        } else {
            STYLES.len()
        };
        self.ways.len() >= all
    }

    /// Does the next bit of the survey.
    fn go_on(&mut self) {
        if self.is_done() {
            return;
        }
        let world = &self.asked;
        // What each remedy is held against comes first.
        if self.now.is_some()
            && self.left.is_none()
            && let [End::Station(from), End::Station(to)] = self.ends
        {
            let asked = self.leaving.get_or_insert_with(|| world.leaving(from, to));
            self.left = asked.go_on();
            return;
        }
        let next = self.ways.len();
        let work = self
            .work
            .get_or_insert_with(|| match (&self.left, self.ends) {
                (Some(left), [End::Station(from), End::Station(to)]) => {
                    world.remedying(from, to, Remedy::ALL[next], left)
                }
                _ => world.proposing(self.ends, STYLES[next]),
            });
        let Some(found) = work.go_on() else {
            return;
        };
        self.work = None;
        let (name, color) = if self.now.is_some() {
            (Remedy::ALL[next].name(), REMEDIES[next])
        } else {
            (["Round", "Over", "Through"][next], COLORS[next])
        };
        self.ways.push(Way { name, color, found });
    }

    /// Surveys all of it in one go.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn finish(&mut self) {
        while !self.is_done() {
            self.go_on();
        }
    }

    /// Whether there is a line to propose.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn finds_a_way(mut self) -> bool {
        self.finish();
        self.now.is_none() && self.ways.iter().any(|way| way.found.is_ok())
    }

    /// The ways on the map.
    #[must_use]
    pub fn marks(&self, world: &World) -> Vec<Mark> {
        let mut marks = Vec::new();
        for (index, way) in self.ways.iter().enumerate() {
            let tracks = way.found.iter().flat_map(|found| &found.tracks);
            // Where two run together both stay in sight.
            let half = 5.0 - 1.3 * index as f32;
            let mark = |track: &Segment| course_of(&world.land, track, half, way.color);
            marks.extend(tracks.flat_map(mark));
        }
        on_the_land(&world.land, marks)
    }
}

impl Game {
    /// A click at `at` with the surveyor in hand.
    pub(crate) fn ask_surveyor(&mut self, at: DVec2) {
        let Some(end) = self.end_near(at) else {
            self.tell(
                "The surveyor goes from one station or place to another.",
                RED,
            );
            return;
        };
        match self.from.take() {
            Some(from) if from != end => {
                self.enquiry = Some(Enquiry::new(&self.session.world, [from, end]));
            }
            _ => {
                self.enquiry = None;
                self.from = Some(end);
            }
        }
        self.sounds.push("built");
    }

    /// The station or place meant by a click at `at`: a station before the place it serves.
    fn end_near(&self, at: DVec2) -> Option<End> {
        let world = &self.session.world;
        let station = |place: DVec2, reach: f64| {
            let near = world.stations.iter();
            let near = near.map(|(id, station)| (station.at.distance(place), End::Station(*id)));
            let near = near.filter(|(far, _)| *far < reach);
            near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, end)| end)
        };
        let sites = world.sites.iter().enumerate();
        let sites = sites.map(|(index, site)| (site.at.distance(at), index));
        let site = sites
            .filter(|(far, _)| *far < NEAR)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        station(at, HERE).or_else(|| {
            let (_, index) = site?;
            Some(station(world.sites[index].at, REACH).unwrap_or(End::Site(index)))
        })
    }

    /// Where an end lies.
    pub(crate) fn end_at(&self, end: End) -> Option<DVec2> {
        let world = &self.session.world;
        match end {
            End::Station(id) => Some(world.stations.get(&id)?.at),
            End::Site(index) => Some(world.sites.get(index)?.at),
        }
    }

    /// Lets the surveyor go on, and forgets what it was asked about a station that is gone.
    /// `seconds` is how long the last frame took.
    pub(crate) fn survey_on(&mut self, seconds: f64) {
        let is_gone = |game: &Self, end: End| game.end_at(end).is_none();
        if self.from.is_some_and(|end| is_gone(self, end)) {
            self.from = None;
        }
        let Some(mut enquiry) = self.enquiry.take() else {
            return;
        };
        if self.tool != Tool::Survey || enquiry.ends.iter().any(|end| is_gone(self, *end)) {
            return;
        }
        let begun = Instant::now();
        // Half the frame, so that the other half is left for the picture.
        let shift = Duration::from_secs_f64(0.5 * seconds.clamp(0.0, 1.0));
        let shift = shift.clamp(SHIFT[0], SHIFT[1]);
        while !enquiry.is_done() && begun.elapsed() < shift {
            enquiry.go_on();
        }
        self.enquiry = Some(enquiry);
    }

    /// Has a way laid.
    fn lay_way(&mut self, index: usize) {
        let Some(enquiry) = &self.enquiry else { return };
        let Some(Ok(way)) = enquiry.ways.get(index).map(|way| &way.found) else {
            return;
        };
        let orders = self.session.world.orders.len();
        match way.lay(&mut self.session) {
            Ok(()) => {
                let text = match &way.gain {
                    Some(gain) if self.session.world.orders.len() > orders => format!(
                        "Ordered: laid once the train at the points has gone on. It then suits {}.",
                        suits(gain)
                    ),
                    Some(gain) => format!("Done. It now suits {}.", suits(gain)),
                    None => "The line is laid. Buy trains at one of its stations.".into(),
                };
                self.sounds.push("built");
                self.enquiry = None;
                self.lookout.look(&self.session.world);
                self.take_tool(Tool::Look);
                self.tell(&text, GREEN);
            }
            Err(refusal) => {
                self.sounds.push("refused");
                self.tell(&refusal.to_string(), RED);
            }
        }
    }
}

/// The trains a line suits once something is done about it, in words.
fn suits(gain: &Gain) -> String {
    let fleet = &gain.then;
    let engine = fleet.engine.name().to_lowercase();
    let trains = if fleet.trains == 1 { "train" } else { "trains" };
    let wagons = fleet.wagons.len();
    format!("{} {trains}: {engine}, {wagons} wagons", fleet.trains)
}

/// A line of the table: what it says and, for each way, the figure and its colour.
struct Row {
    label: &'static str,
    cells: Vec<(String, u32)>,
}

/// What is told of a way or of the line there is.
struct Column<'a> {
    price: Option<Money>,
    length: f64,
    climb: f64,
    steepest: Option<f64>,
    /// The full wagons a goods engine gets along it.
    hauls: usize,
    bored: f64,
    bridged: f64,
    service: Option<&'a Service>,
    gain: Option<&'a Gain>,
    /// What it brings a month.
    brings: Option<Money>,
}

impl<'a> Column<'a> {
    fn of(course: &forecast::Course, service: Option<&'a Service>) -> Self {
        Self {
            price: None,
            length: course.length(),
            climb: course.climb() + course.reversed().climb(),
            steepest: None,
            hauls: course.hauls(Engine::Goods),
            bored: 0.0,
            bridged: 0.0,
            service,
            gain: None,
            brings: service.map(|service| service.fleet.monthly),
        }
    }
}

/// Money in thousands of pounds.
fn short(money: Money) -> String {
    let thousands = money as f64 / POUND as f64 / 1_000.0;
    if thousands < 0.0 {
        format!("-£{:.1}k", -thousands)
    } else {
        format!("£{thousands:.1}k")
    }
}

/// What only something done to a line that is there has to tell.
const TRAINS: &str = "And for trains";
const MORE: &str = "More a month";
const RANGE: &str = "If you build on";
const TRUST: &str = "How steady";
const REPAID: &str = "Paid back in";
const AHEAD: &str = "After 30 months";

fn rows(columns: &[Option<Column>]) -> Vec<Row> {
    let row = |label, cell: &dyn Fn(&Column) -> Option<(String, u32)>| {
        let blank = || ("-".to_string(), FADED);
        let cells = columns.iter();
        let cells = cells.map(|column| column.as_ref().and_then(cell).unwrap_or_else(blank));
        Row {
            label,
            cells: cells.collect(),
        }
    };
    let plain = |text: String| Some((text, PAPER));
    let some = |metres: f64| (metres >= 1.0).then(|| (format!("{metres:.0} m"), BRASS));
    let journey = |column: &Column| column.service.map(|service| service.fleet.journey);
    let mut rows = vec![
        row("Price", &|c| Some((pounds(c.price?), GREEN))),
        row(TRAINS, &|c| Some((pounds(c.gain?.trains), GREEN))),
        row("Whole line", &|c| plain(format!("{:.0} m", c.length))),
        row("Climb and back", &|c| plain(format!("{:.0} m", c.climb))),
        row("Steepest", &|c| {
            plain(format!("{:.1}%", c.steepest? * 100.0))
        }),
        row("Goods engine", &|c| {
            plain(format!("{} full wagons", c.hauls))
        }),
        row("In tunnels", &|c| some(c.bored)),
        row("On bridges", &|c| some(c.bridged)),
        row("Best trains", &|c| {
            let fleet = &c.service?.fleet;
            let name = fleet.engine.name().replace(" engine", "");
            plain(format!("{} {name}, {}", fleet.trains, fleet.wagons.len()))
        }),
        row("There and back", &|c| {
            let journey = journey(c)?;
            let seconds = journey.there.seconds + journey.back.seconds;
            plain(format!("{seconds:.0} s"))
        }),
        row("Coal for it", &|c| {
            let journey = journey(c)?;
            plain(pounds(journey.there.steam + journey.back.steam))
        }),
        row("Paid for it", &|c| plain(pounds(journey(c)?.paid))),
        row("For the charter", &|c| {
            Some(match c.service?.aid.as_ref()? {
                Aid::Carries(fleet) => (format!("{:.0} a month", fleet.counted), GREEN),
                Aid::TooSlow(speed) => (format!("{speed:.0} km/h: slow"), RED),
            })
        }),
        row("Trains for it", &|c| {
            let Aid::Carries(fleet) = c.service?.aid.as_ref()? else {
                return None;
            };
            let name = fleet.engine.name().replace(" engine", "");
            plain(format!("{} {name}, {}", fleet.trains, fleet.wagons.len()))
        }),
        row("Brings a month", &|c| Some((pounds(c.brings?), GREEN))),
        row(MORE, &|c| {
            let more = c.gain?.monthly();
            Some((pounds(more), if more > 0 { GREEN } else { RED }))
        }),
        row(RANGE, &|c| {
            let [least, most] = c.gain?.more.as_ref()?.builds;
            Some((format!("{} to {}", short(least), short(most)), FADED))
        }),
        row(TRUST, &|c| {
            Some(match c.gain?.more.as_ref()?.trust() {
                Trust::Close => ("Steady".into(), GREEN),
                Trust::Rough => ("It varies".into(), BRASS),
                Trust::Loose => ("A gamble".into(), RED),
            })
        }),
        row(REPAID, &|c| {
            let months = c.gain?.months(c.price?)?;
            let color = if months < 36.0 { GREEN } else { BRASS };
            Some((format!("{:.0} months", months.max(0.0)), color))
        }),
        row(AHEAD, &|c| {
            let ahead = c.gain?.ahead(c.price?);
            Some((pounds(ahead), if ahead > 0 { GREEN } else { RED }))
        }),
    ];
    if !columns.iter().flatten().any(|column| column.gain.is_some()) {
        rows.retain(|row| ![TRAINS, MORE, RANGE, TRUST, REPAID, AHEAD].contains(&row.label));
    }
    // What none of them has takes no room.
    rows.retain(|row| row.cells.iter().any(|(text, _)| text != "-"));
    // Only a way that has something to do with the charter is held against it.
    let aids = |column: &Column| column.service.is_some_and(|service| service.aid.is_some());
    if !columns.iter().flatten().any(aids) {
        rows.retain(|row| !["For the charter", "Trains for it"].contains(&row.label));
    }
    rows
}

/// What the surveyor has to say, beside the map.
pub fn panel(ui: &mut Ui, game: &mut Game) {
    let Some(enquiry) = &game.enquiry else {
        return;
    };
    let mut names: Vec<(&str, u32)> = Vec::new();
    let running: Option<Service>;
    let mut columns: Vec<Option<Column>> = Vec::new();
    if let Some((course, service)) = &enquiry.now {
        names.push(("Now", PAPER));
        // What the trains there are bring, not the best there could be.
        let found = enquiry.ways.iter().find_map(|way| way.found.as_ref().ok());
        let now = found.and_then(|found| {
            let gain = found.gain.as_ref()?;
            Some(Service {
                fleet: gain.now.clone(),
                ..found.service.clone()?
            })
        });
        running = now.or_else(|| service.clone());
        columns.push(Some(Column::of(course, running.as_ref())));
    }
    for way in &enquiry.ways {
        names.push((way.name, way.color));
        columns.push(way.found.as_ref().ok().map(|found| {
            Column {
                price: Some(found.price),
                // Trains alone lay no track.
                steepest: (!found.tracks.is_empty()).then_some(found.steepest),
                bored: found.bored,
                bridged: found.bridged,
                gain: found.gain.as_ref(),
                // Of a remedy it is told what it brings more, which was tried.
                brings: found
                    .service
                    .as_ref()
                    .filter(|_| found.gain.is_none())
                    .map(|service| service.fleet.monthly),
                ..Column::of(&found.course, found.service.as_ref())
            }
        }));
    }
    let rows = rows(&columns);
    let places = enquiry.ends.map(|end| name_of(&game.session.world, end));
    let notes = notes(enquiry);
    let shown = if enquiry.now.is_some() {
        1 + Remedy::ALL.len()
    } else {
        STYLES.len()
    };
    let width = 24.0 + LABELS + COLUMN * shown as f32;
    let height = 112.0 + LINE * (rows.len() + notes.len()) as f32;
    let panel = Area::new(12.0, 66.0, width, height);
    ui.panel(panel);
    let mut area = panel.inset(12.0);
    let mut head = area.row(26.0);
    let closed = ui.button(head.right(26.0), "x", false);
    let title = format!("{} to {}", places[0], places[1]);
    ui.text(head, &title, 17.0, PAPER, Align::Left);
    let mut line = area.row(24.0);
    line.column(LABELS);
    for (name, color) in &names {
        ui.text(line.column(COLUMN), name, 16.0, *color, Align::Left);
    }
    for row in rows {
        let mut line = area.row(LINE);
        ui.text(line.column(LABELS), row.label, 13.0, FADED, Align::Left);
        for (text, color) in row.cells {
            ui.text(line.column(COLUMN), &text, 14.0, color, Align::Left);
        }
    }
    area.row(4.0);
    let mut line = area.row(26.0);
    line.column(LABELS);
    let mut taken = None;
    if enquiry.now.is_some() {
        line.column(COLUMN);
    }
    let cash = game.session.world.cash;
    for (index, way) in enquiry.ways.iter().enumerate() {
        let mut cell = line.column(COLUMN);
        cell.right(10.0);
        match &way.found {
            Ok(found) if found.commands.is_empty() => ui.disabled(cell, "At a station"),
            Ok(found) if found.price <= cash => {
                let is_track = !found.tracks.is_empty();
                if ui.button(cell, if is_track { "Lay it" } else { "Change" }, false) {
                    taken = Some(index);
                }
            }
            Ok(_) => ui.disabled(cell, "Too dear"),
            Err(Refusal::NothingGained) => ui.disabled(cell, "No gain"),
            Err(_) => ui.disabled(cell, "No way"),
        }
    }
    area.row(4.0);
    for (note, color) in notes {
        ui.text(area.row(LINE), &note, 13.0, color, Align::Left);
    }
    if let Some(index) = taken {
        game.lay_way(index);
    } else if closed {
        game.enquiry = None;
    }
}

fn notes(enquiry: &Enquiry) -> Vec<(String, u32)> {
    if !enquiry.is_done() {
        return vec![("The surveyor is out ...".into(), BRASS)];
    }
    let mut notes = Vec::new();
    let ways = || {
        enquiry
            .ways
            .iter()
            .filter_map(|way| way.found.as_ref().ok())
    };
    let cargo = ways().find_map(|way| way.service.as_ref().map(|service| service.cargo));
    if enquiry.now.is_some() {
        notes.extend(advice(&ways().collect::<Vec<_>>()));
        // A cut-off is laid for its climbs, and that is not in the table.
        let saves = ways().find_map(|way| Some((way.savings.as_ref()?, way.price)));
        notes.extend(saves.map(|(savings, price)| saved(savings, price)));
    } else if ways().next().is_none() {
        notes.push((
            "No way found: bring the stations nearer, or lay it by hand.".into(),
            FADED,
        ));
    }
    let asked = enquiry.ends.iter();
    let asked = asked.filter(|end| matches!(end, End::Site(_))).count();
    if ways().any(|way| way.stations.len() > asked) {
        notes.push((
            "A station there has no track free: another is built beside it.".into(),
            BRASS,
        ));
    }
    if let Some(cargo) = cargo {
        let load = if cargo == Cargo::Passengers {
            "with full trains both ways"
        } else {
            "with full trains there, empty back"
        };
        let name = cargo.name().to_lowercase();
        notes.push((format!("Reckoned for {name}, {load}."), FADED));
    }
    notes
}

/// Which remedy is worth it, and how far that is to be believed.
fn advice(ways: &[&Proposal]) -> Vec<(String, u32)> {
    let gains = ways
        .iter()
        .filter_map(|way| Some((way.gain.as_ref()?, *way)));
    let most = gains.max_by_key(|(gain, way)| gain.ahead(way.price));
    let Some((gain, way)) = most else {
        let text = "Leave it as it is: nothing done to it would bring more now.";
        return vec![(text.into(), FADED)];
    };
    let ahead = gain.ahead(way.price);
    let name = match way.name {
        name if name == Remedy::Second.name() => "second track".into(),
        name => name.to_lowercase(),
    };
    let mut notes = vec![if ahead > 0 {
        let ahead = pounds(ahead);
        (
            format!(
                "Best after {MONTHS} months: {name}, {ahead} ahead with {}.",
                suits(gain)
            ),
            GREEN,
        )
    } else {
        let text =
            format!("Leaving it as it is may be best: nothing pays back in {MONTHS} months.");
        (text, BRASS)
    }];
    let Some(more) = &gain.more else {
        return notes;
    };
    if more.trust() == Trust::Loose {
        let text = format!("Do not count on {name}: if you build on, it may bring nothing.");
        notes.push((text, RED));
    }
    let text = match more.hinge {
        Some(Hinge::Towns) => {
            "Tried on paper. Another line to one of its towns would take people from it: then expect the lower figure."
        }
        Some(Hinge::Mill) => {
            "Tried on paper. It brings the higher figure if another line carries on what the mill makes of it."
        }
        None => "Tried on paper, your railway as it is. What you build later may change it so far.",
    };
    notes.push((text.into(), FADED));
    notes
}

/// What new track saves the trains there are, in words.
#[must_use]
pub fn saved(savings: &railhead_sim::savings::Savings, price: Money) -> (String, u32) {
    let trains = match savings.trains {
        1 => "1 train".to_string(),
        count => format!("{count} trains"),
    };
    let climb = if savings.climb >= 0.0 {
        format!("{:.0} m less climb", savings.climb)
    } else {
        format!("{:.0} m more climb", -savings.climb)
    };
    let text = format!("{trains}: {climb} a round");
    match savings.months(price) {
        Some(months) => {
            let monthly = pounds(savings.monthly);
            let color = if months < 36.0 { GREEN } else { BRASS };
            (
                format!("{text}, {monthly} a month, paid back in {months:.0} months"),
                color,
            )
        }
        None => (format!("{text}; no saving at the traffic of late"), BRASS),
    }
}

fn name_of(world: &World, end: End) -> String {
    match end {
        End::Station(id) => world.stations[&id].name.clone(),
        End::Site(index) => world.sites[index].name.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_way_the_surveyor_finds_is_laid_by_one_click() {
        let mut game = Game::new(4);
        let sites = &game.session.world.sites;
        let far = |a: usize, b: usize| sites[a].at.distance(sites[b].at);
        let mut pairs: Vec<(usize, usize)> = (0..sites.len())
            .flat_map(|a| (0..a).map(move |b| (a, b)))
            .collect();
        pairs.sort_by(|a, b| far(a.0, a.1).total_cmp(&far(b.0, b.1)));
        let ends = [pairs[0].0, pairs[0].1].map(|index| sites[index].at);
        game.take_tool(Tool::Survey);
        for end in ends {
            game.ask_surveyor(end);
        }
        // A few frames, each of them short.
        let is_done = |game: &Game| game.enquiry.as_ref().expect("asked").is_done();
        while !is_done(&game) {
            game.survey_on(0.016);
        }
        let enquiry = game.enquiry.as_ref().expect("asked");
        assert!(!enquiry.marks(&game.session.world).is_empty());
        let found = enquiry.ways.iter().position(|way| way.found.is_ok());
        game.lay_way(found.expect("a way between neighbours"));
        let world = &game.session.world;
        let stations: Vec<_> = world.stations.keys().copied().collect();
        assert_eq!(stations.len(), 2);
        assert!(world.course(stations[0], stations[1]).is_some());
        assert_eq!(game.tool, Tool::Look);
    }
}
