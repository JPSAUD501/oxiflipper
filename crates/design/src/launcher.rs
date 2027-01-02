// SPDX-License-Identifier: GPL-3.0-only

//! The main menu, in the style that the person chose. This is the one place where things are looked at for fun, so it
//! is apart from [`List`](crate::List) and from every [`Content`](crate::Content): draw it on a
//! [`Content::Drawing`](crate::Content::Drawing).

use oxiflipper_stays::Stays;

use crate::{
    Drawing, Icon,
    action::Action,
    canvas::{Area, Canvas, Moment, Motion},
    feel::Place,
    frame::Ink,
    glide::{Part, SLIDES},
    keys::{Key, Touch, Turn},
    letters::{Align, LINE, Label, Name, Rule, Weight, codes, fits},
    line::Text,
    list::{leap, scroll_bar, step, within},
    status::{Battery, Gauge, Status},
    steps::toward,
};

/// How the menu looks. They have the names that the person knows them by.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Style {
    /// Three large rows.
    List,
    /// Tiles, two by three.
    Wii,
    /// Five in a row, with the name of the one in the middle over it.
    Dsi,
    /// Who the device is, a row of tiles, and the name of the first one.
    Ps4,
    /// Eight rows, always upright.
    Vertical,
    /// A numbered list, as an old computer has it.
    C64,
    /// Only names, as many as there is room for.
    Compact,
    /// A list beside how the device is.
    Mntm,
    /// Covers, smaller to the sides.
    CoverFlow,
}

impl Style {
    pub const ALL: [Self; 9] = [
        Self::List,
        Self::Wii,
        Self::Dsi,
        Self::Ps4,
        Self::Vertical,
        Self::C64,
        Self::Compact,
        Self::Mntm,
        Self::CoverFlow,
    ];

    /// How many go one after the other before the next column or, for tiles in portrait, the next row.
    fn group(self, portrait: bool) -> Option<usize> {
        match (self, portrait) {
            (Self::Wii, _) => Some(2),
            (Self::C64, false) => Some(4),
            (Self::Compact, false) => Some(6),
            _ => None,
        }
    }
}

/// Something that the menu opens.
#[derive(Clone, Copy)]
pub struct Launch<'a> {
    name: Label<'a>,
    short: Label<'a>,
    icon: Icon,
    picture: Option<&'a Drawing<'a>>,
    opens: bool,
}

impl<'a> Launch<'a> {
    /// `name` is ours, or the [`Name`] of a mod or a file. A tag before that one, such as "[NFC]", is left out.
    pub fn new(name: impl Into<Label<'a>>, icon: Icon) -> Self {
        let mut name = name.into();
        let after_tag = name.text.strip_prefix('[').and_then(|text| text.split_once(']')).map(|(_, rest)| rest.trim());
        if let Some(text) = after_tag.filter(|text| name.rule == Rule::Name && !text.is_empty()) {
            name.text = text;
        }
        Self { name, short: name, icon, picture: None, opens: true }
    }

    /// For where there is little room: "RFID".
    pub fn short(self, short: &'a str) -> Self {
        Self { short: short.into(), ..self }
    }

    /// A picture that is not ours, in the place of the icon.
    pub const fn picture(self, picture: &'a Drawing<'a>) -> Self {
        Self { picture: Some(picture), ..self }
    }

    /// Nobody knows yet what is there, so OK does nothing with it.
    pub const fn unknown(self) -> Self {
        Self { opens: false, ..self }
    }

    pub const fn opens(&self) -> bool {
        self.opens
    }

    pub const fn name(&self) -> Label<'a> {
        self.name
    }

    fn drawing<'c>(&self, canvas: &Canvas<'c>) -> Drawing<'c>
    where
        'a: 'c,
    {
        self.picture.map_or_else(|| canvas.icon(self.icon), |picture| *picture)
    }
}

/// What some styles say beside the things. All of it is only what they show.
#[derive(Clone, Copy, Default)]
pub struct About<'a> {
    /// Of this Flipper.
    pub name: &'a str,
    /// "Level 3".
    pub level: &'a str,
    /// With AM or PM, when the person has it so.
    pub time: &'a str,
    pub battery: Battery,
    /// Whether there are 5 V on the pin: "On".
    pub power: &'a str,
    /// "182340 bytes free".
    pub memory: &'a str,
}

/// Gives the thing in this place to whoever draws it.
pub type Launches<'a> = dyn Fn(usize, &mut dyn FnMut(Launch<'_>)) + 'a;

#[derive(Clone, Copy)]
pub struct Launcher<'a> {
    pub style: Style,
    pub count: usize,
    pub selected: usize,
    pub launch: &'a Launches<'a>,
    /// What OK does: "Open".
    pub open: &'a str,
    /// While there is nothing in it: "Empty".
    pub empty: &'a str,
    pub about: About<'a>,
}

/// How long the icon that is selected goes up and down, and how long it stays at each of the two places.
const HOP: u32 = 400;
const HOPS: u32 = 10;
/// A large icon.
const LARGE: i32 = 2 * Icon::SIZE;
/// And one that has a part of the display for itself.
const HUGE: i32 = 3 * Icon::SIZE;

impl Launcher<'_> {
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        if self.style == Style::Vertical {
            self.draw_in(&mut canvas.upright());
        } else {
            self.draw_in(canvas);
        }
    }

    fn draw_in(&self, canvas: &mut Canvas<'_>) {
        if self.count == 0 {
            let place = canvas.area().center(canvas.width(), LINE);
            canvas.write_lines(self.empty, place, Align::Center, Weight::Bold);
            return;
        }
        let selected = within(self.selected, self.count);
        canvas.frame.said.feel.at = Some(Place { at: selected, of: self.count });
        match self.style {
            Style::List => self.list(canvas, selected, canvas.height() / 3, Weight::Bold),
            Style::Wii => self.tiles(canvas, selected),
            Style::Dsi => self.row_of_five(canvas, selected),
            Style::Ps4 if canvas.is_portrait() => self.tall_tile(canvas, selected),
            Style::Ps4 => self.row_of_tiles(canvas, selected),
            Style::Vertical => self.list(canvas, selected, canvas.height() / 8, Weight::Regular),
            Style::C64 => self.old_computer(canvas, selected),
            Style::Compact => {
                let area = canvas.area();
                self.names(&mut canvas.part(area), selected, false);
            }
            Style::Mntm => self.beside_panel(canvas, selected),
            Style::CoverFlow if canvas.is_portrait() => self.covers_upright(canvas, selected),
            Style::CoverFlow => self.covers(canvas, selected),
        }
        (self.launch)(selected, &mut |launch| {
            canvas.frame.said.aim(launch.name.text);
            if launch.opens {
                canvas.offer(&Action::press(self.open), false);
            }
        });
    }

    /// What is selected after this. A press goes round at the ends, and a held arrow stops there. `turn` is how the
    /// device is held.
    pub fn step(&self, touch: Touch, turn: Turn) -> usize {
        let selected = within(self.selected, self.count);
        let (key, goes_round) = match touch {
            Touch::Press(key) => (key, true),
            Touch::Repeat(key) => (key, false),
            _ => return selected,
        };
        let key = if self.style == Style::Vertical { turn.upright(key) } else { key };
        if matches!(key, Key::Ok | Key::Back) {
            return selected;
        }
        let portrait = turn == Turn::Portrait;
        if let Some(group) = self.style.group(portrait) {
            let place = |at: usize| {
                let (line, beside) = ((at / group) as i32, (at % group) as i32);
                let (x, y) = if portrait { (beside, line) } else { (line, beside) };
                Some(Area::new(x, y, 1, 1))
            };
            return toward(self.count, &place, selected, key, goes_round);
        }
        let again = |key| if goes_round { Touch::Press(key) } else { Touch::Repeat(key) };
        match self.style {
            Style::Dsi | Style::Ps4 | Style::CoverFlow => {
                let key = if matches!(key, Key::Left | Key::Up) { Key::Up } else { Key::Down };
                step(selected, self.count, again(key))
            }
            _ => leap(selected, self.count, again(key)),
        }
    }

    /// The key that takes the selection closer to this place, and how many presses there are to it at most.
    pub fn way(&self, to: usize, turn: Turn) -> Option<(Key, usize)> {
        let from = within(self.selected, self.count);
        let portrait = turn == Turn::Portrait;
        if let Some(group) = self.style.group(portrait) {
            let (line, beside) = ((from / group, to / group), (from % group, to % group));
            let left = line.0.abs_diff(line.1) + beside.0.abs_diff(beside.1);
            let is_by_line = line.0 != line.1;
            let is_on = if is_by_line { line.0 < line.1 } else { beside.0 < beside.1 };
            let key = match (is_by_line != portrait, is_on) {
                (true, true) => Key::Right,
                (true, false) => Key::Left,
                (false, true) => Key::Down,
                (false, false) => Key::Up,
            };
            return (left > 0).then_some((key, left));
        }
        let key = if from < to { Key::Down } else { Key::Up };
        let key = if self.style == Style::Vertical { turn.key(Turn::Portrait.pressed(key)) } else { key };
        (from != to).then_some((key, from.abs_diff(to)))
    }

    /// Rows under each other. The one that is selected takes what its name needs, over the ones beside it.
    fn list(&self, canvas: &mut Canvas<'_>, selected: usize, height: i32, weight: Weight) {
        let mut area = canvas.area();
        let shown = area.height / height;
        let bar = (self.count as i32 > shown).then(|| area.take_right(3));
        let first = self.rows(canvas, selected, area, height, &|canvas, cell, is_selected, launch| {
            let weight = if is_selected { weight } else { Weight::Regular };
            let spot = Spot { area, cell, weight, is_selected };
            if height < LARGE {
                spot.row(canvas, launch);
            } else if canvas.is_portrait() {
                spot.tile(canvas, launch);
            } else {
                spot.large_row(canvas, launch);
            }
        });
        if let Some(bar) = bar {
            scroll_bar(&mut canvas.part(bar), first as i32, shown, self.count as i32);
        }
    }

    /// As many rows of this height as there is room for in `area`. It says which one is the first.
    fn rows(
        &self,
        canvas: &mut Canvas<'_>,
        selected: usize,
        area: Area,
        height: i32,
        draw: &dyn Fn(&mut Canvas<'_>, Area, bool, &Launch<'_>),
    ) -> usize {
        let shown = area.height / height;
        let first = first_of(selected, self.count, shown);
        let place = Shown { area, first, shown, by: (0, height), group: 1 };
        self.each(canvas, &place, selected, &|canvas, at, (_, y), is_selected, launch| {
            draw(canvas, Area { y: area.y + at * height + y, height, ..area }, is_selected, launch);
        });
        first
    }

    fn tiles(&self, canvas: &mut Canvas<'_>, selected: usize) {
        const LINES: i32 = 3;
        let portrait = canvas.is_portrait();
        let area = canvas.area();
        let (width, height) =
            if portrait { (area.width / 2, area.width / 2) } else { (area.width / LINES, area.height / 2) };
        let first = first_of(selected / 2, self.count.div_ceil(2), LINES);
        // The name of the selected one is under them in portrait, and stays there.
        let shown = Area { height: if portrait { LINES * height } else { area.height }, ..area };
        let by = if portrait { (0, height) } else { (width, 0) };
        let place = Shown { area: shown, first: 2 * first, shown: 2 * LINES, by, group: 2 };
        self.each(canvas, &place, selected, &|canvas, at, off, is_selected, launch| {
            let (line, beside) = (at.div_euclid(2), at.rem_euclid(2));
            let (x, y) = if portrait { (beside, line) } else { (line, beside) };
            let cell = Area::new(x * width + off.0, y * height + off.1, width - 1, height - 1);
            let spot = Spot { area, cell, weight: Weight::Regular, is_selected };
            if !is_selected {
                canvas.outline(cell);
            }
            if !portrait {
                spot.tile(canvas, launch);
                return;
            }
            // Half of the display is less than most names need, so the one that is selected has its name under all.
            let place = cell.center(LARGE, LARGE);
            let lift = spot.lift(canvas);
            large(canvas, place.x, place.y - lift, &launch.drawing(canvas));
            if is_selected {
                canvas.select_cursor(cell);
                let top = LINES * height;
                name_under(canvas, Area { y: top, height: area.height - top, ..area }, launch.name, true);
            }
        });
    }

    fn row_of_five(&self, canvas: &mut Canvas<'_>, selected: usize) {
        let portrait = canvas.is_portrait();
        let area = canvas.area();
        let open = Weight::Regular.width(self.open);
        let size = if portrait { HUGE } else { LARGE };
        let middle = Area { width: (open + 6).max(if portrait { 36 } else { 30 }), height: size + LINE + 8, ..area };
        let middle = Area { x: (area.width - middle.width) / 2, y: area.height - middle.height - 1, ..middle };
        let middle = if portrait { Area { y: (area.height - middle.height) / 2, ..middle } } else { middle };
        let sides = if portrait { 1 } else { 2 };
        let room = middle.x / sides;
        let place = |side: i32| {
            let x = match side {
                ..0 => middle.x + side * room,
                0 => middle.x + (middle.width - room) / 2,
                _ => middle.right() + (side - 1) * room,
            };
            Area::new(x, middle.y, room, middle.height).center((room - 2).min(19), 19)
        };
        let row = Row {
            area: Area { y: middle.y, height: middle.height, ..area },
            sides,
            place: &place,
            draw: &|canvas, cell, _, launch| {
                canvas.outline(cell);
                centered(canvas, cell, &launch.drawing(canvas));
            },
        };
        self.go_by(canvas, selected, &row, &|canvas, launch| {
            name_under(canvas, Area { y: 0, height: middle.y - 1, ..area }, launch.name, true);
            canvas.outline(middle);
            canvas.outline(middle.inset(1, 1));
            let place = Area { y: middle.y - lift(canvas), height: size + 8, ..middle };
            in_the_middle(canvas, place, size, &launch.drawing(canvas));
            canvas.focus(middle);
            let y = middle.bottom() - LINE - 2;
            canvas.write(self.open, middle.x + middle.width / 2, y + 1, Align::Center, Weight::Regular);
        });
        // The frame stays, and things are large while they go through it.
        self.flow_on(canvas, middle, selected, 1, &|canvas, far, launch| {
            let place = Area { x: middle.x + far * middle.width / 256, height: size + 8, ..middle };
            in_the_middle(canvas, place, size, &launch.drawing(canvas));
        });
        if canvas.is_flowing(selected) {
            canvas.outline(middle);
            canvas.outline(middle.inset(1, 1));
            let y = middle.bottom() - LINE - 1;
            canvas.again(Area::new(middle.x + 2, y - 1, middle.width - 4, LINE), |canvas| {
                canvas.write(self.open, middle.x + middle.width / 2, y, Align::Center, Weight::Regular);
            });
        }
    }

    fn row_of_tiles(&self, canvas: &mut Canvas<'_>, selected: usize) {
        const WIDE: i32 = 28;
        const SIZE: i32 = 20;
        /// Where the selected one is: the one before it stays in sight.
        const FIRST: i32 = SIZE + 1;
        let mut area = canvas.area();
        let bar = area.take_bottom(2);
        let About { name, level, .. } = self.about;
        let mut head = area.take_top(LINE).inset(1, 0);
        let width = Weight::Regular.width(level);
        canvas.write_lines(level, head.take_right(width), Align::Right, Weight::Regular);
        head.take_right(4);
        canvas.write_lines(Name(name), head, Align::Left, Weight::Bold);
        area.take_top(1);
        let tiles = area.take_top(WIDE);
        let place = |at: i32| {
            let x = match at {
                ..0 => FIRST + at * (SIZE + 1),
                0 => FIRST,
                _ => FIRST + WIDE + 1 + (at - 1) * (SIZE + 1),
            };
            let size = if at == 0 { WIDE } else { SIZE };
            Area::new(x, tiles.y, size, WIDE).center(size, size)
        };
        self.row_of(canvas, selected, tiles, 5, &place);
        area.take_top(1);
        self.at(selected as i32, &mut |launch| {
            let place = Area { x: FIRST, width: area.width - FIRST, ..area };
            canvas.write_lines(launch.name, place, Align::Left, Weight::Bold);
        });
        self.place_among(&mut canvas.part(bar), selected);
    }

    /// The same upright, where the one that is selected has most of the display, and the next one looks in from the side.
    fn tall_tile(&self, canvas: &mut Canvas<'_>, selected: usize) {
        const WIDE: i32 = 44;
        const SIZE: i32 = 18;
        let mut area = canvas.area();
        let bar = area.take_bottom(2);
        let mut head = area.take_top(2 * LINE).inset(1, 0);
        canvas.write_lines(Name(self.about.name), head.take_top(LINE), Align::Left, Weight::Bold);
        canvas.write_lines(self.about.level, head, Align::Left, Weight::Regular);
        area.take_top(12);
        let tiles = area.take_top(WIDE);
        let room = tiles.width - WIDE - 1;
        let place = |at: i32| match at {
            ..0 => Area { x: at * (WIDE + 1), width: WIDE, ..tiles }.center(SIZE, SIZE),
            0 => Area { width: WIDE, ..tiles },
            _ => Area { x: WIDE + 1 + (at - 1) * room, width: room, ..tiles }.center(SIZE, SIZE),
        };
        self.row_of(canvas, selected, tiles, 1, &place);
        area.take_top(6);
        self.at(selected as i32, &mut |launch| name_in(canvas, area.inset(1, 0), launch.name, Align::Left));
        self.place_among(&mut canvas.part(bar), selected);
    }

    /// Tiles, with the picture of the selected one as large as there is room for.
    fn row_of(&self, canvas: &mut Canvas<'_>, selected: usize, area: Area, sides: i32, place: &dyn Fn(i32) -> Area) {
        let size = if area.height > HUGE + 4 { HUGE } else { LARGE };
        let draw = |canvas: &mut Canvas<'_>, cell, far, launch: &Launch<'_>| {
            canvas.fill(cell, Ink::Clear);
            canvas.outline(cell);
            draw_flowing(canvas, cell, far, size, launch);
        };
        self.go_by(canvas, selected, &Row { area, sides, place, draw: &draw }, &|canvas, launch| {
            let cell = place(0);
            canvas.outline(cell);
            let place = Area { y: cell.y - lift(canvas), ..cell };
            in_the_middle(canvas, place, size, &launch.drawing(canvas));
            canvas.select(cell);
        });
    }

    /// Where it is among all of them, along the edge of the display.
    fn place_among(&self, canvas: &mut Canvas<'_>, selected: usize) {
        let bar = canvas.area();
        let length = (bar.width / self.count as i32).max(6);
        let x = (bar.width - length) * selected as i32 / (self.count as i32 - 1).max(1);
        let x = canvas.glide(Part::Thumb, x, SLIDES);
        (0..bar.width).step_by(2).for_each(|x| canvas.dot(x, 1, Ink::Dark));
        canvas.fill(Area { x, width: length, ..bar }, Ink::Dark);
    }

    fn old_computer(&self, canvas: &mut Canvas<'_>, selected: usize) {
        let mut area = canvas.area();
        canvas.write_lines("OXIFLIPPER", area.take_top(LINE), Align::Center, Weight::Bold);
        let lines = Label::from(self.about.memory).lines(area.width, Weight::Regular);
        canvas.write_lines(self.about.memory, area.take_top(lines * LINE), Align::Center, Weight::Regular);
        self.names(&mut canvas.part(area), selected, true);
    }

    /// Columns of names, a page at a time.
    fn names(&self, canvas: &mut Canvas<'_>, selected: usize, has_numbers: bool) {
        let area = canvas.area();
        let rows = self.style.group(canvas.is_portrait()).map_or(area.height / (LINE + 1), |rows| rows as i32);
        let columns = match (canvas.is_portrait(), has_numbers) {
            (true, _) => 1,
            (_, true) => 2,
            // One more than the other rows of names have, because fewer lines fit here than in a smaller letter.
            (_, false) => 3,
        };
        let shown = rows * columns;
        let first = selected / shown as usize * shown as usize;
        let (width, height) = (area.width / columns, area.height / rows);
        let place = Shown { area, first, shown, by: (columns * width, 0), group: shown };
        self.each(canvas, &place, selected, &|canvas, at, (x, _), is_selected, launch| {
            let cell = Area::new(at.div_euclid(rows) * width + x, at.rem_euclid(rows) * height, width, height);
            let number = Text::<8>::from_format(format_args!("{}.", first as i32 + at + 1));
            let lead = if has_numbers { Weight::Regular.width("00.") + 3 } else { 0 };
            let spot = Spot { area, cell, weight: Weight::Regular, is_selected };
            spot.named(canvas, lead, launch, &mut |canvas, place| {
                if has_numbers {
                    let y = place.y + (place.height - LINE + 1) / 2;
                    canvas.write(number.as_str(), place.right() - 2, y + 1, Align::Right, Weight::Regular);
                }
            });
        });
    }

    fn beside_panel(&self, canvas: &mut Canvas<'_>, selected: usize) {
        const ROW: i32 = LINE + 2;
        let portrait = canvas.is_portrait();
        let mut area = canvas.area();
        let panel = if portrait { area.take_top(4 * LINE + 5) } else { area.take_left(48) };
        let shown = area.height / ROW;
        let left = area.x + 2;
        let list = Area { x: left, width: area.right() - left, ..area };
        let top = area.y + (area.height - shown * ROW + 1) / 2;
        let sight = Area { y: top, height: shown * ROW, ..list };
        self.rows(canvas, selected, sight, ROW, &|canvas, cell, is_selected, launch| {
            Spot { area: list, cell, weight: Weight::Regular, is_selected }.row(canvas, launch);
        });

        let About { name, time, battery, power, .. } = self.about;
        let panel = Area { height: panel.height - i32::from(portrait), ..panel };
        let lines = panel.inset(4, 0);
        let apart = if portrait { LINE } else { (panel.height - 4) / 4 };
        let line = |at: i32| Area { y: panel.y + 2 + at * apart + (apart - LINE) / 2, height: LINE, ..lines };
        let label = Label::from(Name(name));
        canvas.write_lines(label, line(0), Align::Left, label.weight(lines.width, 1));
        canvas.write_lines(time, line(1), Align::Left, Weight::Regular);
        let gauge = if battery.gauge == Gauge::Hidden { Gauge::Hidden } else { Gauge::BarAndNumber };
        let status = Status { battery: Battery { gauge, ..battery }, ..Status::default() };
        let place = line(2);
        // It is written from the right, and here everything begins at the left.
        let width = status.width(i32::MAX) - 6;
        status.draw(&mut canvas.part(Area { x: place.x - 1, width, ..place }));
        canvas.write("5 V", place.x, line(3).y + 1, Align::Left, Weight::Regular);
        canvas.write(power, place.right(), line(3).y + 1, Align::Right, Weight::Regular);
        canvas.select(panel);
    }

    fn covers(&self, canvas: &mut Canvas<'_>, selected: usize) {
        const MIDDLE: i32 = 36;
        let area = canvas.area();
        let middle = Area::new((area.width - MIDDLE) / 2, 2, MIDDLE, MIDDLE);
        let name = Area { y: middle.bottom() + 1, height: area.height - middle.bottom() - 1, ..area };
        let row = Area { y: middle.y, height: middle.height, ..area };
        let covers = Covers { row, middle, sides: &[(15, 4), (14, 8), (13, 12)], size: LARGE, is_pile: false };
        self.flow_of_covers(canvas, selected, &covers, name);
    }

    /// The same upright, where the pile goes down and not across, so that as many of them are there.
    fn covers_upright(&self, canvas: &mut Canvas<'_>, selected: usize) {
        const MIDDLE: i32 = 42;
        let mut row = canvas.area();
        let name = row.take_bottom(2 * LINE + 3);
        let middle = Area::new((row.width - MIDDLE) / 2, 31, MIDDLE, MIDDLE);
        let covers = Covers { row, middle, sides: &[(15, 4), (12, 10)], size: HUGE, is_pile: true };
        self.flow_of_covers(canvas, selected, &covers, name);
    }

    /// The name of the selected one is under all of them.
    fn flow_of_covers(&self, canvas: &mut Canvas<'_>, selected: usize, covers: &Covers, name: Area) {
        let Covers { row: area, middle, sides, size, is_pile } = *covers;
        let row = Row {
            area,
            sides: sides.len() as i32,
            place: &|side| covers.place(side),
            draw: &|canvas, cell, far, launch| {
                canvas.fill(cell, Ink::Clear);
                if far.abs() > 128 {
                    slanted(canvas, cell, far > 0, is_pile, far.abs().min(256));
                }
                draw_flowing(canvas, cell, far, size, launch);
            },
        };
        self.go_by(canvas, selected, &row, &|canvas, launch| {
            let place = Area { y: middle.y - lift(canvas), ..middle };
            in_the_middle(canvas, place, size, &launch.drawing(canvas));
            canvas.select(middle);
            name_under(canvas, name, launch.name, is_pile);
        });
    }

    /// The things in sight, each with where it is drawn, and then on their way there. The selected one is the last,
    /// because it may need more than its place.
    fn each(&self, canvas: &mut Canvas<'_>, place: &Shown, selected: usize, draw: &Draw<'_>) {
        let Shown { area, first, shown, by, group } = *place;
        let all = |canvas: &mut Canvas<'_>, places: core::ops::Range<i32>, off| {
            let is_selected = |at: &i32| first as i32 + at == selected as i32;
            let last = core::iter::once(selected as i32 - first as i32);
            for at in places.filter(|at| !is_selected(at)).chain(last) {
                self.at(first as i32 + at, &mut |launch| draw(canvas, at, off, is_selected(&at), &launch));
            }
        };
        all(canvas, 0..shown, (0, 0));
        // It only goes one of the two ways.
        let to = first as i32 / group * (by.0 + by.1);
        let left = to - canvas.scroll(to, if by.0 > 0 { area.width } else { area.height });
        if left == 0 {
            return canvas.move_cursor();
        }
        let off = if by.0 > 0 { (left, 0) } else { (0, left) };
        canvas.again(area, |canvas| all(canvas, -shown..2 * shown, off));
        if let Some((_, now)) = canvas.cursor() {
            canvas.select(now);
        }
    }

    /// The things of a row at rest, with `middle` for the selected one, and then on their way from one place to the next.
    fn go_by(
        &self,
        canvas: &mut Canvas<'_>,
        selected: usize,
        row: &Row<'_>,
        middle: &dyn Fn(&mut Canvas<'_>, &Launch<'_>),
    ) {
        let Row { area, sides, place, draw } = *row;
        for side in (-sides..=sides).filter(|side| *side != 0) {
            let cell = place(side);
            if cell.x >= 0 && cell.right() <= area.width {
                self.at(selected as i32 + side, &mut |launch| draw(canvas, cell, side * 256, &launch));
            }
        }
        self.at(selected as i32, &mut |launch| middle(canvas, &launch));
        // One that is not whole in sight is not there at rest, so it comes from the edge.
        let from = |side: i32| {
            let cell = place(side);
            Area { x: if cell.right() > area.width { cell.x.max(area.width) } else { cell.x }, ..cell }
        };
        self.flow_on(canvas, area, selected, sides, &|canvas, far, launch| {
            let (side, part) = (far.div_euclid(256), far.rem_euclid(256));
            let (one, other) = (from(side), from(side + 1));
            let between = |one: i32, other: i32| one + ((other - one) * part + 128) / 256;
            let cell = Area::new(
                between(one.x, other.x),
                between(one.y, other.y),
                between(one.width, other.width),
                between(one.height, other.height),
            );
            draw(canvas, cell, far, launch);
        });
    }

    /// Draws the things that are on their way, with how far each is from the middle, in 256 parts of a place. The nearest one
    /// is the last.
    fn flow_on(
        &self,
        canvas: &mut Canvas<'_>,
        row: Area,
        selected: usize,
        sides: i32,
        draw: &dyn Fn(&mut Canvas<'_>, i32, &Launch<'_>),
    ) {
        if !canvas.is_flowing(selected) {
            return;
        }
        let at = canvas.flow(selected);
        let near = (at + 128).div_euclid(256);
        canvas.again(row, |canvas| {
            for away in (0..=sides + 1).rev() {
                let both = [near - away, near + away];
                for index in both.into_iter().take(if away == 0 { 1 } else { 2 }) {
                    self.at(index, &mut |launch| draw(canvas, index * 256 - at, &launch));
                }
            }
        });
    }

    /// Nothing before the first one and after the last one.
    fn at(&self, at: i32, draw: &mut dyn FnMut(Launch<'_>)) {
        if let Some(at) = usize::try_from(at).ok().filter(|at| *at < self.count) {
            (self.launch)(at, draw);
        }
    }
}

/// Which things are in sight, and where.
struct Shown {
    area: Area,
    first: usize,
    shown: i32,
    /// How far it is from one group to the next, to the right or down.
    by: (i32, i32),
    /// How many come and go together.
    group: i32,
}

/// Things beside each other, with the selected one in the middle.
struct Row<'a> {
    area: Area,
    /// How many there are on each side of it.
    sides: i32,
    /// Where each one is at rest, counted from the selected one.
    place: &'a dyn Fn(i32) -> Area,
    /// Draws one that is beside it or on its way, with how far it is from the middle, in 256 parts of a place.
    draw: &'a dyn Fn(&mut Canvas<'_>, Area, i32, &Launch<'_>),
}

/// Covers, turned away more the farther they are from the middle.
struct Covers {
    row: Area,
    middle: Area,
    /// How long the ones beside it are, and how much less they are across than the one in the middle.
    sides: &'static [(i32, i32)],
    /// Of the picture in the middle.
    size: i32,
    /// Over each other, and not beside each other.
    is_pile: bool,
}

impl Covers {
    /// Where the one that is so many places from the middle is at rest. Past the last one they wait outside.
    fn place(&self, side: i32) -> Area {
        let Self { row, middle, sides, is_pile, .. } = *self;
        let far = side.unsigned_abs() as usize;
        let Some((length, less)) = far.checked_sub(1).and_then(|at| sides.get(at).or(sides.last())).copied() else {
            return middle;
        };
        let near = sides.iter().take(far - 1).map(|(length, _)| length + 1).sum::<i32>();
        let (from, to, start, end) = if is_pile {
            (middle.y, middle.bottom(), row.y, row.bottom())
        } else {
            (middle.x, middle.right(), row.x, row.right())
        };
        let at = match (far > sides.len(), side < 0) {
            (true, true) => start - length,
            (true, false) => end,
            (false, true) => from - near - length - 1,
            (false, false) => to + 1 + near,
        };
        if is_pile {
            Area { y: at, height: length, ..middle.inset(less / 2, 0) }
        } else {
            Area { x: at, width: length, ..middle.inset(0, less / 2) }
        }
    }
}

/// Gets the place among those in sight, and how far it still is from it.
type Draw<'a> = dyn Fn(&mut Canvas<'_>, i32, (i32, i32), bool, &Launch<'_>) + 'a;

/// What is in a cover or a tile on its way. The one that is nearest to the middle is black, and its picture is as large
/// as it has room for, and at most of this size.
fn draw_flowing(canvas: &mut Canvas<'_>, cell: Area, far: i32, size: i32, launch: &Launch<'_>) {
    let drawing = &launch.drawing(canvas);
    if far.abs() > 128 {
        return centered(canvas, cell, drawing);
    }
    let room = cell.width.min(cell.height);
    match [HUGE, LARGE].into_iter().find(|one| *one <= size.min(room)) {
        Some(size) => in_the_middle(canvas, cell, size, drawing),
        None => centered(canvas, cell, drawing),
    }
    canvas.select(cell);
}

/// Which one is the first in sight, when the selected one stays in the middle.
fn first_of(selected: usize, count: usize, shown: i32) -> usize {
    let shown = shown as usize;
    selected.saturating_sub(shown / 2).min(count.saturating_sub(shown))
}

/// Whether it fits in so many lines with every word whole.
fn is_whole(label: &Label<'_>, room: i32, lines: i32, weight: Weight) -> bool {
    let has_wide_word = || {
        let mut width = -1;
        codes([label.text.as_bytes(), b""]).any(|letter| {
            width = if letter == ' '.into() { -1 } else { width + weight.width_of(letter) + 1 };
            width > room
        })
    };
    // Only a short one is worth a look at each of its words.
    label.lines_up_to(lines + 1, room, weight) <= lines && !has_wide_word()
}

/// In our words when all of them fit in so many lines, else in fewer of them, and else as any name.
fn fitted<'a>([name, short]: [Label<'a>; 2], room: i32, lines: i32, weight: Weight) -> Label<'a> {
    [name, short]
        .into_iter()
        .find(|label| is_whole(label, room, lines, weight))
        .unwrap_or(Name(if fits(name.text, room, lines, weight) { name } else { short }.text).into())
}

/// Where one of the things goes.
struct Spot {
    /// What the selected one may take.
    area: Area,
    cell: Area,
    weight: Weight,
    is_selected: bool,
}

impl Spot {
    /// The smallest place for all of a name with a picture over it, which may go over what is beside its cell.
    fn grown(&self, label: Label<'_>, above: i32) -> Area {
        let Self { area, cell, weight, is_selected } = *self;
        if !is_selected {
            return cell;
        }
        let needs = |width: i32| above + label.lines(width - 4, weight) * LINE;
        let width = if needs(cell.width) <= cell.height { cell.width } else { area.width };
        let height = (needs(width) + 1).max(cell.height).min(area.height);
        let x = cell.x.min(area.right() - width).max(area.x);
        let y = (cell.y - (height - cell.height) / 2).min(area.bottom() - height).max(area.y);
        Area::new(x, y, width, height)
    }

    /// As many rows as the name needs, and all of each, so that none beside it is cut in half.
    fn rows(&self, label: Label<'_>, lead: i32) -> Area {
        let Self { area, cell, weight, is_selected } = *self;
        let needs = |width: i32| label.lines(width - lead - 4, weight) * LINE;
        if !is_selected || needs(cell.width) <= cell.height {
            return cell;
        }
        let height = (needs(area.width) + cell.height - 1) / cell.height * cell.height;
        let over = (cell.y + height - area.bottom()).max(0);
        let y = (cell.y - (over + cell.height - 1) / cell.height * cell.height).max(area.y);
        Area { y, height: height.min(area.bottom() - y), ..area }
    }

    fn lift(&self, canvas: &mut Canvas<'_>) -> i32 {
        if self.is_selected { lift(canvas) } else { 0 }
    }

    /// A name beside what is before it. `draw_lead` gets where that is.
    fn named(
        &self,
        canvas: &mut Canvas<'_>,
        lead: i32,
        launch: &Launch<'_>,
        draw_lead: &mut dyn FnMut(&mut Canvas<'_>, Area),
    ) {
        let most = |place: Area| ((place.height - 1) / LINE).max(1);
        let label = fitted([launch.name, launch.short], self.cell.width - lead - 4, most(self.cell), self.weight);
        let place = self.rows(label, lead);
        if self.is_selected {
            canvas.fill(place, Ink::Clear);
        }
        let room = place.width - lead - 4;
        let height = label.lines_up_to(most(place), room, self.weight) * LINE;
        let y = place.y + (place.height - height + 1) / 2;
        draw_lead(canvas, Area { x: place.x + 2, width: lead, ..place });
        canvas.write_lines(label, Area::new(place.x + lead + 2, y, room, height), Align::Left, self.weight);
        if self.is_selected {
            canvas.select_cursor(place);
        }
    }

    /// With its icon, on one line.
    fn row(&self, canvas: &mut Canvas<'_>, launch: &Launch<'_>) {
        let lift = self.lift(canvas);
        self.named(canvas, Icon::SIZE + 3, launch, &mut |canvas, place| {
            let place = place.center(Icon::SIZE, Icon::SIZE);
            centered(canvas, Area { x: place.x - 1, y: place.y - lift, ..place }, &launch.drawing(canvas));
        });
    }

    fn large_row(&self, canvas: &mut Canvas<'_>, launch: &Launch<'_>) {
        let lift = self.lift(canvas);
        self.named(canvas, LARGE + 6, launch, &mut |canvas, place| {
            large(canvas, place.x + 1, place.y + (place.height - LARGE + 1) / 2 - lift, &launch.drawing(canvas));
        });
    }

    /// A picture with a name under it.
    fn tile(&self, canvas: &mut Canvas<'_>, launch: &Launch<'_>) {
        let size = if self.cell.height > HUGE + LINE + 2 { HUGE } else { LARGE };
        let above = size + 1;
        let lines = |place: Area| (place.height - above) / LINE;
        let label = fitted([launch.name, launch.short], self.cell.width - 4, lines(self.cell), self.weight);
        let place = self.grown(label, above);
        if self.is_selected {
            canvas.fill(place, Ink::Clear);
        }
        let height = label.lines_up_to(lines(place), place.width - 4, self.weight) * LINE;
        let y = place.y + (place.height - above - height + 1) / 2;
        let picture = Area { y: y + 1 - self.lift(canvas), height: size, ..place };
        in_the_middle(canvas, picture, size, &launch.drawing(canvas));
        let words = Area::new(place.x + 2, y + above, place.width - 4, height);
        canvas.write_lines(label, words, Align::Center, self.weight);
        if self.is_selected {
            canvas.select_cursor(place);
        }
    }
}

/// Whether the icon that is selected is up now. It rests after a while.
fn lift(canvas: &mut Canvas<'_>) -> i32 {
    let Moment { age, motion, .. } = canvas.moment();
    if motion == Motion::Less || age / HOP >= HOPS {
        return 0;
    }
    canvas.moves(HOP - age % HOP);
    i32::from(age / HOP % 2 == 1)
}

/// The name of the selected one, on lines of its own in the middle of a place.
fn name_under(canvas: &mut Canvas<'_>, place: Area, name: Label<'_>, is_centered: bool) {
    let room = place.inset(1, 0);
    let (label, weight) = whole_name(name, room);
    let height = label.lines_up_to(place.height / LINE, room.width, weight) * LINE;
    let y = if is_centered { place.y + (place.height - height) / 2 } else { place.y + (place.height - height) / 3 };
    canvas.write_lines(label, Area { y, height, ..room }, Align::Center, weight);
}

/// The same from the top of its place on.
fn name_in(canvas: &mut Canvas<'_>, place: Area, name: Label<'_>, align: Align) {
    let (label, weight) = whole_name(name, place);
    canvas.write_lines(label, place, align, weight);
}

/// Bold, unless only the regular letters leave its words whole.
fn whole_name<'a>(name: Label<'a>, place: Area) -> (Label<'a>, Weight) {
    let lines = place.height / LINE;
    let weights = [Weight::Bold, Weight::Regular];
    let weight = weights.into_iter().find(|weight| is_whole(&name, place.width, lines, *weight));
    let weight = weight.unwrap_or(Weight::Bold);
    (fitted([name, name], place.width, lines, weight), weight)
}

fn centered(canvas: &mut Canvas<'_>, place: Area, drawing: &Drawing<'_>) {
    let middle = Area { x: 0, y: 0, ..place }.center(drawing.width(), drawing.height());
    canvas.part(place).draw(drawing, middle.x, middle.y);
}

/// At twice its size, in the place of a large icon.
fn large(canvas: &mut Canvas<'_>, x: i32, y: i32, drawing: &Drawing<'_>) {
    in_the_middle(canvas, Area::new(x, y, LARGE, LARGE), LARGE, drawing);
}

/// In the middle of a place, as large as an icon of this size.
fn in_the_middle(canvas: &mut Canvas<'_>, place: Area, size: i32, drawing: &Drawing<'_>) {
    let times = size / Icon::SIZE;
    let middle = Area::new(0, 0, size, size).center(times * drawing.width(), times * drawing.height());
    let canvas = &mut canvas.part(place.center(size, size));
    if size == HUGE {
        canvas.draw_scaled(drawing, middle.x, middle.y, 3);
    } else {
        canvas.draw_large(drawing, middle.x, middle.y);
    }
}

/// The line around a cover that is seen from the side: its far edge is shorter. In a pile that is the upper or the lower
/// one. `turned` is how far it is turned away, in 256 parts.
fn slanted(canvas: &mut Canvas<'_>, cover: Area, is_after: bool, is_pile: bool, turned: i32) {
    let (long, across) = if is_pile { (cover.height, cover.width) } else { (cover.width, cover.height) };
    let mut fill = |at: i32, from: i32, length: i32| {
        let at = if is_after { at } else { long - 1 - at };
        let place = if is_pile {
            Area::new(cover.x + from, cover.y + at, length, 1)
        } else {
            Area::new(cover.x + at, cover.y + from, 1, length)
        };
        canvas.fill(place, Ink::Dark);
    };
    let less = |at: i32| at * turned / 1024;
    for at in 1..long - 1 {
        fill(at, less(at), 1);
        fill(at, across - 1 - less(at), 1);
    }
    fill(0, 0, across);
    fill(long - 1, less(long), across - 2 * less(long));
}
