// SPDX-License-Identifier: GPL-3.0-only

//! The main menu, in the style that the person chose. This is the one place where things are looked at for fun, so it
//! is apart from [`List`](crate::List) and from every [`Content`](crate::Content): draw it on a
//! [`Content::Drawing`](crate::Content::Drawing).

use oxiflipper_stays::Stays;

use crate::{
    Drawing, Icon,
    action::Action,
    canvas::{Area, Canvas, Moment, Motion},
    frame::Ink,
    glide::{Part, SLIDES},
    keys::{Key, Touch, Turn},
    letters::{Align, LINE, Label, Name, Rule, Weight, fits},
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

    fn drawing(&self) -> &Drawing<'a> {
        self.picture.unwrap_or(self.icon.drawing())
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
        match self.style {
            Style::List => self.list(canvas, selected, canvas.height() / 3, Weight::Bold),
            Style::Wii => self.tiles(canvas, selected),
            Style::Dsi => self.row_of_five(canvas, selected),
            Style::Ps4 => self.row_of_tiles(canvas, selected),
            Style::Vertical => self.list(canvas, selected, canvas.height() / 8, Weight::Regular),
            Style::C64 => self.old_computer(canvas, selected),
            Style::Compact => {
                let area = canvas.area();
                self.names(&mut canvas.part(area), selected, false);
            }
            Style::Mntm => self.beside_panel(canvas, selected),
            Style::CoverFlow => self.covers(canvas, selected),
        }
        (self.launch)(selected, &mut |launch| {
            canvas.aim(launch.name.text);
            if launch.opens {
                canvas.offer(&Action::press(self.open));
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
            Touch::Hold(_) | Touch::Release(_) => return selected,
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
        let shown = canvas.height() / height;
        let mut area = canvas.area();
        if self.count as i32 > shown {
            area.take_right(3);
        }
        let first = first_of(selected, self.count, shown);
        let place = Shown { area, first, shown, by: (0, height), group: 1 };
        self.each(canvas, &place, selected, &|canvas, at, (_, y), is_selected, launch| {
            let cell = Area::new(area.x, at * height + y, area.width, height);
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
        if self.count as i32 > shown {
            let bar = canvas.area().take_right(3);
            scroll_bar(&mut canvas.part(bar), first as i32, shown, self.count as i32);
        }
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
            large(canvas, place.x, place.y - lift, launch.drawing());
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
        let middle = Area { width: (open + 6).max(30), height: LARGE + LINE + 8, ..area };
        let middle = Area { x: (area.width - middle.width) / 2, y: area.height - middle.height - 1, ..middle };
        let middle = if portrait { Area { y: (area.height - middle.height) / 2, ..middle } } else { middle };
        let sides = if portrait { 1 } else { 2 };
        let room = middle.x / sides;
        for (at, side) in (-sides..=sides).map(|side| (selected as i32 + side, side)).filter(|(_, side)| *side != 0) {
            let x = if side < 0 { middle.x + side * room } else { middle.right() + (side - 1) * room };
            let cell = Area::new(x, middle.y, room, middle.height).center((room - 2).min(19), 19);
            self.at(at, &mut |launch| {
                canvas.outline(cell);
                centered(canvas, cell, launch.drawing());
            });
        }
        self.at(selected as i32, &mut |launch| {
            name_under(canvas, Area { y: 0, height: middle.y - 1, ..area }, launch.name, true);
            canvas.outline(middle);
            canvas.outline(middle.inset(1, 1));
            let lift = lift(canvas);
            large(canvas, middle.x + (middle.width - LARGE) / 2, middle.y + 4 - lift, launch.drawing());
            canvas.focus(middle);
            let y = middle.bottom() - LINE - 2;
            canvas.write(self.open, middle.x + middle.width / 2, y + 1, Align::Center, Weight::Regular);
        });
        // The frame stays, and things are large while they go through it.
        let place = |side: i32| {
            let x = if side < 0 { middle.x + side * room } else { middle.right() + (side - 1) * room };
            let x = if side == 0 { middle.x + (middle.width - room) / 2 } else { x };
            Area::new(x, middle.y, room, middle.height).center((room - 2).min(19), 19)
        };
        let row = Area { y: middle.y, height: middle.height, ..area };
        self.flow(canvas, row, selected, sides, &place, &|canvas, cell, _, launch| {
            canvas.outline(cell);
            centered(canvas, cell, launch.drawing());
        });
        self.flow_on(canvas, middle, selected, 1, &|canvas, far, launch| {
            let x = middle.x + (middle.width - LARGE) / 2 + far * middle.width / 256;
            large(canvas, x, middle.y + 4, launch.drawing());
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
        let portrait = canvas.is_portrait();
        let mut area = canvas.area();
        let bar = area.take_bottom(2);
        let About { name, level, .. } = self.about;
        let mut head = area.take_top(if portrait { 2 * LINE } else { LINE }).inset(1, 0);
        if portrait {
            canvas.write_lines(Name(name), head.take_top(LINE), Align::Left, Weight::Bold);
            canvas.write_lines(level, head, Align::Left, Weight::Regular);
        } else {
            let width = Weight::Regular.width(level);
            canvas.write_lines(level, head.take_right(width), Align::Right, Weight::Regular);
            head.take_right(4);
            canvas.write_lines(Name(name), head, Align::Left, Weight::Bold);
        }
        area.take_top(if portrait { 8 } else { 1 });
        let tiles = area.take_top(WIDE);
        let size = if portrait { 16 } else { 20 };
        let first = if portrait { 0 } else { size + 1 };
        let place = |at: i32| {
            let x = match at {
                ..0 => first + at * (size + 1),
                0 => first,
                _ => first + WIDE + 1 + (at - 1) * (size + 1),
            };
            let size = if at == 0 { WIDE } else { size };
            Area::new(x, tiles.y, size, WIDE).center(size, size)
        };
        for at in -1..=5 {
            let cell = place(at);
            if cell.x < 0 || cell.right() > area.width {
                continue;
            }
            self.at(selected as i32 + at, &mut |launch| {
                canvas.outline(cell);
                if at == 0 {
                    let y = cell.y + (WIDE - LARGE) / 2 - lift(canvas);
                    large(canvas, cell.x + (WIDE - LARGE) / 2, y, launch.drawing());
                    canvas.select(cell);
                } else {
                    centered(canvas, cell, launch.drawing());
                }
            });
        }
        // The ones that are not whole in sight are not there at rest, so they come from the edge.
        let from = |at: i32| {
            let cell = place(at);
            Area { x: if cell.right() > area.width { cell.x.max(area.width) } else { cell.x }, ..cell }
        };
        self.flow(canvas, tiles, selected, 5, &from, &|canvas, cell, far, launch| {
            canvas.fill(cell, Ink::Clear);
            canvas.outline(cell);
            draw_flowing(canvas, cell, far, launch);
        });
        area.take_top(if portrait { 4 } else { 1 });
        self.at(selected as i32, &mut |launch| {
            let place = Area { x: first.min(area.width / 6), ..area };
            canvas.write_lines(launch.name, Area { width: area.width - place.x, ..place }, Align::Left, Weight::Bold);
        });
        // Where it is among all of them.
        let length = (bar.width / self.count as i32).max(6);
        let x = (bar.width - length) * selected as i32 / (self.count as i32 - 1).max(1);
        let x = canvas.glide(Part::Thumb, x, SLIDES);
        (0..bar.width).step_by(2).for_each(|x| canvas.dot(x, bar.y + 1, Ink::Dark));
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
        let first = first_of(selected, self.count, shown);
        let left = area.x + 2;
        let list = Area { x: left, width: area.right() - left, ..area };
        let top = area.y + (area.height - shown * ROW + 1) / 2;
        let sight = Area { y: top, height: shown * ROW, ..list };
        let place = Shown { area: sight, first, shown, by: (0, ROW), group: 1 };
        self.each(canvas, &place, selected, &|canvas, at, (_, y), is_selected, launch| {
            let cell = Area::new(list.x, top + at * ROW + y, list.width, ROW);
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
        /// How wide the ones beside it are, and how much shorter than the one in the middle.
        const SIDES: [(i32, i32); 3] = [(15, 4), (14, 8), (13, 12)];
        let portrait = canvas.is_portrait();
        let area = canvas.area();
        let size = if portrait { MIDDLE - 2 } else { MIDDLE };
        let middle = Area::new((area.width - size) / 2, if portrait { 24 } else { 2 }, size, size);
        let (mut left, mut right) = (middle.x, middle.right());
        let count = if portrait { 1 } else { SIDES.len() };
        for ((width, less), side) in SIDES.into_iter().take(count).zip(1..) {
            let width = if portrait { 14 } else { width };
            (left, right) = (left - width - 1, right + 1);
            for (at, x) in [(selected as i32 - side, left), (selected as i32 + side, right)] {
                let cover = Area { x, width, ..middle.inset(0, less / 2) };
                self.at(at, &mut |launch| {
                    slanted(canvas, cover, x > middle.x, 256);
                    centered(canvas, cover, launch.drawing());
                });
            }
            right += width;
        }
        self.at(selected as i32, &mut |launch| {
            let inside = (size - LARGE) / 2;
            let lift = lift(canvas);
            large(canvas, middle.x + inside, middle.y + inside - lift, launch.drawing());
            canvas.select(middle);
            let top = middle.bottom() + 1;
            name_under(canvas, Area { y: top, height: area.height - top, ..area }, launch.name, portrait);
        });
        let place = |side: i32| {
            let far = side.unsigned_abs() as usize;
            let width = |at: usize| if portrait { 14 } else { SIDES[at.min(SIDES.len() - 1)].0 };
            let Some(last) = far.checked_sub(1) else { return middle };
            let near = (0..last).map(|at| width(at) + 1).sum::<i32>();
            let x = match () {
                // Past the last one there is nothing at rest.
                () if far > count => {
                    if side < 0 {
                        -width(last)
                    } else {
                        area.width
                    }
                }
                () if side < 0 => middle.x - near - width(last) - 1,
                () => middle.right() + 1 + near,
            };
            Area { x, width: width(last), ..middle.inset(0, 2 * far.min(SIDES.len()) as i32) }
        };
        let row = Area { y: middle.y, height: middle.height, ..area };
        self.flow(canvas, row, selected, count as i32, &place, &|canvas, cell, far, launch| {
            canvas.fill(cell, Ink::Clear);
            if far.abs() > 128 {
                slanted(canvas, cell, far > 0, far.abs().min(256));
            }
            draw_flowing(canvas, cell, far, launch);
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

    /// Draws the things of a row where they are on their way from one place to the next. `place` is where each one is at
    /// rest, counted from the selected one, and `sides` how many there are on each side of it.
    fn flow(
        &self,
        canvas: &mut Canvas<'_>,
        row: Area,
        selected: usize,
        sides: i32,
        place: &dyn Fn(i32) -> Area,
        draw: &dyn Fn(&mut Canvas<'_>, Area, i32, &Launch<'_>),
    ) {
        self.flow_on(canvas, row, selected, sides, &|canvas, far, launch| {
            let (side, part) = (far.div_euclid(256), far.rem_euclid(256));
            let (one, other) = (place(side), place(side + 1));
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

    /// The same with how far each thing is from the middle, in 256 parts of a place. The nearest one is the last.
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

/// Gets the place among those in sight, and how far it still is from it.
type Draw<'a> = dyn Fn(&mut Canvas<'_>, i32, (i32, i32), bool, &Launch<'_>) + 'a;

/// What is in a cover or a tile on its way. The one that is nearest to the middle is black and has a large picture.
fn draw_flowing(canvas: &mut Canvas<'_>, cell: Area, far: i32, launch: &Launch<'_>) {
    if far.abs() > 128 {
        return centered(canvas, cell, launch.drawing());
    }
    if cell.width.min(cell.height) >= LARGE {
        large(canvas, cell.x + (cell.width - LARGE) / 2, cell.y + (cell.height - LARGE) / 2, launch.drawing());
    } else {
        centered(canvas, cell, launch.drawing());
    }
    canvas.select(cell);
}

/// Which one is the first in sight, when the selected one stays in the middle.
fn first_of(selected: usize, count: usize, shown: i32) -> usize {
    let shown = shown as usize;
    selected.saturating_sub(shown / 2).min(count.saturating_sub(shown))
}

/// In our words when all of them fit in so many lines, else in fewer of them, and else as any name.
fn fitted<'a>([name, short]: [Label<'a>; 2], room: i32, lines: i32, weight: Weight) -> Label<'a> {
    let has_wide_word = |text: &str| {
        let mut width = -1;
        text.chars().any(|letter| {
            width = if letter == ' ' { -1 } else { width + weight.width_of(letter) + 1 };
            width > room
        })
    };
    // Only a short one is worth a look at each of its words.
    let is_whole =
        |label: &Label<'_>| label.lines_up_to(lines + 1, room, weight) <= lines && !has_wide_word(label.text);
    [name, short]
        .into_iter()
        .find(is_whole)
        .unwrap_or(Name(if fits(name, room, lines, weight) { name } else { short }.text).into())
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
            centered(canvas, Area { x: place.x - 1, y: place.y - lift, ..place }, launch.drawing());
        });
    }

    fn large_row(&self, canvas: &mut Canvas<'_>, launch: &Launch<'_>) {
        let lift = self.lift(canvas);
        self.named(canvas, LARGE + 6, launch, &mut |canvas, place| {
            large(canvas, place.x + 1, place.y + (place.height - LARGE + 1) / 2 - lift, launch.drawing());
        });
    }

    /// A picture with a name under it.
    fn tile(&self, canvas: &mut Canvas<'_>, launch: &Launch<'_>) {
        const ABOVE: i32 = LARGE + 1;
        let lines = |place: Area| (place.height - ABOVE) / LINE;
        let label = fitted([launch.name, launch.short], self.cell.width - 4, lines(self.cell), self.weight);
        let place = self.grown(label, ABOVE);
        if self.is_selected {
            canvas.fill(place, Ink::Clear);
        }
        let height = label.lines_up_to(lines(place), place.width - 4, self.weight) * LINE;
        let y = place.y + (place.height - ABOVE - height + 1) / 2;
        let lift = self.lift(canvas);
        large(canvas, place.x + (place.width - LARGE) / 2, y + 1 - lift, launch.drawing());
        let words = Area::new(place.x + 2, y + ABOVE, place.width - 4, height);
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
    let most = place.height / LINE;
    let label = fitted([name, name], place.width - 2, most, Weight::Bold);
    let height = label.lines_up_to(most, place.width - 2, Weight::Bold) * LINE;
    let y = if is_centered { place.y + (place.height - height) / 2 } else { place.y + (place.height - height) / 3 };
    canvas.write_lines(label, Area { y, height, ..place.inset(1, 0) }, Align::Center, Weight::Bold);
}

fn centered(canvas: &mut Canvas<'_>, place: Area, drawing: &Drawing<'_>) {
    let middle = Area { x: 0, y: 0, ..place }.center(drawing.width(), drawing.height());
    canvas.part(place).draw(drawing, middle.x, middle.y);
}

/// At twice its size, in the place of a large icon.
fn large(canvas: &mut Canvas<'_>, x: i32, y: i32, drawing: &Drawing<'_>) {
    let place = Area::new(0, 0, LARGE, LARGE).center(2 * drawing.width(), 2 * drawing.height());
    canvas.part(Area::new(x, y, LARGE, LARGE)).draw_large(drawing, place.x, place.y);
}

/// The line around a cover that is seen from the side: its far edge is shorter. `turned` is how far it is turned away,
/// in 256 parts.
fn slanted(canvas: &mut Canvas<'_>, cover: Area, is_right: bool, turned: i32) {
    let less = |at: i32| at * turned / 1024;
    let far = less(cover.width);
    for at in 0..cover.width {
        let x = cover.x + if is_right { at } else { cover.width - 1 - at };
        let less = less(at);
        if at == 0 || at == cover.width - 1 {
            let less = if at == 0 { 0 } else { far };
            canvas.fill(Area::new(x, cover.y + less, 1, cover.height - 2 * less), Ink::Dark);
        } else {
            canvas.dot(x, cover.y + less, Ink::Dark);
            canvas.dot(x, cover.bottom() - 1 - less, Ink::Dark);
        }
    }
}
