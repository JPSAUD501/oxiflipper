// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    Icon,
    action::{Action, ROW, Sends, filled},
    canvas::{Area, Canvas},
    drawing,
    drawing::Drawing,
    frame::Ink,
    keys::{Key, Touch},
    letters::{Align, LINE, Label, Rule, Weight},
    message::{Message, Progress},
};

pub(crate) const TO_LEFT: Drawing = drawing!("..#" ".##" "###" ".##" "..#");
pub(crate) const TO_RIGHT: Drawing = drawing!("#.." "##." "###" "##." "#..");
pub(crate) const TO_UP: Drawing = drawing!("..#.." ".###." "#####");
pub(crate) const TO_DOWN: Drawing = drawing!("#####" ".###." "..#..");
/// Full is on and empty is off, also when the row is selected. The knob is on the side that says the same.
const ON: Drawing = drawing!(
    ".#########."
    "###########"
    "######...##"
    "######...##"
    "######...##"
    "###########"
    ".#########."
);
const OFF: Drawing = drawing!(
    ".#########."
    "#.........#"
    "#.###.....#"
    "#.###.....#"
    "#.###.....#"
    "#.........#"
    ".#########."
);
const CHOSEN: Drawing = drawing!("......#" ".....##" "#...##." "##.##.." ".###..." "..#....");

/// Four bars and the gaps between them.
const STRENGTH: i32 = 7;
/// The arrows on both sides of a choice, and their air.
const ARROWS: i32 = 14;
/// The bar in the place of the arrows, while a name goes by.
const WAIT: i32 = 20;
/// The dots in the place of a value that only fits when its row is selected.
const HIDDEN: i32 = 5;
/// How many rows Left and Right go over.
const LEAP: usize = 5;

/// What a row says after its name.
#[derive(Clone, Copy, Default)]
pub enum Detail<'a> {
    #[default]
    None,
    /// Something to read: how many, how long ago. What a radio, a tag or a file gave is a [`Name`](crate::Name).
    Text(Label<'a>),
    /// The same, for what changes by itself again and again and does not matter to what OK does: "−67 dBm", "2 s ago". A
    /// held key gets to its end while it changes, when the event that brings it is a `Change::Stay`.
    News(Label<'a>),
    /// A setting that Left and Right change on the spot.
    Choice(Label<'a>),
    Switch(bool),
    /// One of several, and whether it is this one.
    Chosen(bool),
    /// It opens another list.
    More,
    /// Up and Down carry the row to another place.
    Carried,
    /// How strong a signal is, from 0 to 4.
    Strength(u8),
}

#[derive(Clone, Copy)]
pub struct Row<'a> {
    pub name: Label<'a>,
    /// What OK does with it. It shows while the row is selected.
    pub action: Option<Action<'a>>,
    pub icon: Option<Icon>,
    pub detail: Detail<'a>,
    /// The name is the action itself, so only the mark goes beside it.
    is_action: bool,
    /// Nothing else on the screen says what OK does with it.
    is_alone: bool,
}

/// Where the parts of a row go.
struct Places {
    name: Area,
    has_label: bool,
    /// It is held, so what it does has to be there. It goes after the end of a long name.
    is_label_last: bool,
    /// The value has rows of its own, under the name. While the row is not selected it only has them to say so.
    is_under: bool,
}

impl<'a> Row<'a> {
    /// `name` is ours, or a [`Name`](crate::Name).
    pub fn new(name: impl Into<Label<'a>>, action: Action<'a>) -> Self {
        Self { action: Some(action), ..Self::fact(name, "") }.detail(Detail::None)
    }

    /// Something to read among things to do: "Last copy", "yesterday". OK does nothing on it.
    pub fn fact(name: impl Into<Label<'a>>, value: impl Into<Label<'a>>) -> Self {
        let detail = Detail::Text(value.into());
        Self { name: name.into(), action: None, icon: None, detail, is_action: false, is_alone: false }
    }

    /// Something to do, such as "Lock", and not a thing to do something with.
    pub fn of(action: Action<'a>) -> Self {
        Self { is_action: true, ..Self::new(action.label, action) }
    }

    pub(crate) fn answer(action: Action<'a>) -> Self {
        Self { is_alone: true, ..Self::of(action) }
    }

    pub const fn icon(self, icon: Icon) -> Self {
        Self { icon: Some(icon), ..self }
    }

    pub const fn detail(self, detail: Detail<'a>) -> Self {
        Self { detail, ..self }
    }

    /// Beside "Open", the arrow would only repeat it.
    fn detail_beside(&self, portrait: bool, selected: bool) -> Detail<'a> {
        if selected && !portrait && matches!(self.detail, Detail::More) { Detail::None } else { self.detail }
    }

    fn places(&self, width: i32, portrait: bool, selected: bool) -> Places {
        let mut name = Area::new(2, 0, width - 3, ROW);
        if self.icon.is_some() {
            name.take_left(if portrait { 11 } else { 12 });
        }
        let needed = Weight::Regular.width(self.name.text);
        let action = self.action.filter(|_| selected && self.has_mark(portrait));
        let mark = action.map_or(0, |action| action.mark_width() + 5);
        let detail = self.detail_beside(portrait, selected).width(portrait);
        let is_under = match self.detail {
            Detail::Choice(_) if portrait && selected => true,
            Detail::Text(_) | Detail::News(_) | Detail::Choice(_) => needed + detail + mark > name.width,
            _ => false,
        };
        if !is_under {
            name.take_right(detail);
        } else if !selected && needed + HIDDEN + 4 <= name.width {
            name.take_right(HIDDEN + 4);
        }
        // Beside a switch, the word would only repeat what it says. What is held is never left out.
        let label = action.filter(|_| !self.is_action);
        let has_label = label.is_some_and(|action| {
            (action.held || !matches!(self.detail, Detail::Switch(_))) && needed + action.width() + 5 <= name.width
        });
        let is_label_last = !has_label && label.is_some_and(|action| action.held);
        name.take_right(match (label, has_label) {
            (Some(action), true) => action.width() + 5,
            _ if is_label_last => 0,
            _ => mark,
        });
        Places { name, has_label, is_label_last, is_under }
    }

    /// Whether the action has a line of its own, when the name has this many at most.
    fn needs_line(&self, places: &Places, most: i32) -> bool {
        let (count, last) = self.name.shape(places.name.width, Weight::Regular);
        let label = self.action.map_or(0, |action| action.width() + 7);
        places.is_label_last && (count > most || last + label > places.name.width)
    }

    /// In portrait the foot of the screen says what OK does. In a choice it does the same as Right, which has its arrow.
    fn has_mark(&self, portrait: bool) -> bool {
        let is_held = self.action.is_some_and(|action| action.held);
        self.is_alone || !portrait && (is_held || !matches!(self.detail, Detail::Choice(_)))
    }

    /// Left and Right do the same as OK here. When it has to be held they only choose, and what sends is OK.
    fn sends(&self) -> Option<Sends<'a>> {
        let action = self.action.filter(|action| action.sends && !action.held)?;
        Some(Sends { words: action.label, repeats: false })
    }

    /// The selected row says everything. It takes the lines it needs, instead of going by while the person waits.
    fn lines(&self, width: i32, portrait: bool) -> i32 {
        let places = self.places(width, portrait, true);
        let value = if places.is_under { self.detail.lines(width) } else { 0 };
        let own = i32::from(self.needs_line(&places, i32::MAX));
        self.name.lines(places.name.width, Weight::Regular).max(1) + own + value
    }

    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>, is_selected: bool) {
        let (width, portrait) = (canvas.width(), canvas.is_portrait());
        let places = self.places(width, portrait, is_selected);
        let Places { name, has_label, is_label_last, is_under } = places;
        if let Some(icon) = self.icon {
            canvas.draw(icon.drawing(), 2, 1);
        }
        let detail = (!is_under).then(|| self.detail_beside(portrait, is_selected));
        if !is_selected {
            if let Some(detail) = detail {
                detail.draw(canvas, false, None, false);
            }
            let line = Area { y: 1, height: LINE, ..name };
            canvas.write_lines(self.name, line, Align::Left, Weight::Regular);
            if is_under && line.right() < width - 1 {
                canvas.write("…", width - 1, 2, Align::Right, Weight::Regular);
            }
            return;
        }
        // A long name and a long value share the lines, and both go by. What OK does keeps its place beside them.
        let all = (canvas.height() - 1) / LINE;
        let least = self.name.lines(name.width, Weight::Regular).min((all - i32::from(is_label_last)) / 2).max(1);
        let most_value = all - least - i32::from(self.needs_line(&places, least));
        let value = if is_under { self.detail.lines(width).min(most_value) } else { 0 };
        let most = all - value;
        let own = i32::from(self.needs_line(&places, most));
        let lines = Area { y: 1, height: (most - own) * LINE, ..name };
        if self.name.rule == Rule::Name {
            canvas.aim_at_name(self.name.text);
        } else {
            canvas.need_clear(self.name.text);
            if !self.is_alone {
                canvas.aim(self.name.text);
            }
        }
        let taken = canvas.write_target(self.name, lines, Align::Left, Weight::Regular);
        let is_target = self.action.is_some_and(|action| action.needs_name());
        // An arrow is not there while the name goes by, so the name comes first.
        if let Some(detail) = detail {
            detail.draw(canvas, true, self.sends(), is_target);
        }
        if is_under {
            let area = Area::new(0, 1 + (taken + own) * LINE, width, value * LINE);
            self.detail.draw_under(&mut canvas.part(area), self.sends(), is_target);
        }
        // An arrow goes on from whatever is there by now. OK is for what the person saw.
        self.detail.aim(canvas);
        let Some(action) = &self.action else {
            return canvas.select(canvas.area());
        };
        let is_offered = canvas.offer(action);
        // An answer that is held fills its whole row. Anything else fills its own mark and word.
        let fills_row = is_offered && self.is_action && action.is_filling(canvas);
        if self.has_mark(portrait) {
            let (x, y) = if is_label_last {
                (name.right() - action.width() - 1, (taken - 1 + own) * LINE)
            } else {
                (name.right() + 4, 0)
            };
            let has_label = has_label || is_label_last;
            if is_offered {
                action.draw(canvas, x, y, has_label);
                if action.is_filling(canvas) && !fills_row {
                    action.fill(canvas, x, y, has_label);
                    canvas.select(action.area(x, y, has_label));
                }
            } else {
                action.draw_wait(canvas, x, y, has_label);
            }
        } else if let (Some(percent), false, false) = (canvas.name_passed(), portrait, is_under) {
            // The arrows of a choice are its marks, and they are not there yet.
            let place = Area::new(name.right() - WAIT, 2, WAIT, 7);
            if name.x + Weight::Regular.width(self.name.text) + 6 <= place.x {
                Progress::Known(percent).draw(&mut canvas.part(place));
            }
        }
        let filled = if fills_row { filled(width, canvas.moment().ok_down_for) } else { width };
        canvas.select(Area { width: filled, ..canvas.area() });
    }
}

impl Detail<'_> {
    /// How much it takes from the name.
    fn width(&self, portrait: bool) -> i32 {
        match self {
            Self::None | Self::Chosen(false) => 0,
            Self::Choice(text) if !portrait => text.width(Weight::Regular) + ARROWS,
            Self::Text(text) | Self::News(text) | Self::Choice(text) => text.width(Weight::Regular) + 4,
            Self::Switch(_) => ON.width() + 4,
            Self::Chosen(true) => CHOSEN.width() + 4,
            Self::More => TO_RIGHT.width() + 3,
            Self::Carried => TO_UP.width() + 4,
            Self::Strength(_) => STRENGTH + 4,
        }
    }

    /// Makes it a part of what OK acts on.
    fn aim(&self, canvas: &mut Canvas<'_>) {
        match self {
            Self::Text(text) | Self::Choice(text) if text.rule == Rule::Ours => canvas.aim_with_words(text.text),
            Self::Text(text) | Self::Choice(text) => canvas.aim_with(text.text),
            Self::Switch(is_on) => canvas.aim_with(if *is_on { "on" } else { "off" }),
            Self::None | Self::News(_) | Self::Chosen(_) | Self::More | Self::Carried | Self::Strength(_) => {}
        }
    }

    /// Of a value that goes under its name.
    fn lines(&self, width: i32) -> i32 {
        match self {
            Self::Text(text) | Self::News(text) | Self::Choice(text) => text.lines(width - ARROWS - 2, Weight::Regular),
            _ => 0,
        }
    }

    /// `is_target` is whether OK does something with it that cannot be taken back. Then no two of them look the same, and
    /// all of a long one goes by first.
    fn draw(&self, canvas: &mut Canvas<'_>, selected: bool, sends: Option<Sends<'_>>, is_target: bool) {
        let right = canvas.width() - 1;
        let write = |canvas: &mut Canvas<'_>, text: Label<'_>, right| {
            self.write(canvas, text, Area::new(0, 1, right, LINE), Align::Right, is_target);
        };
        match self {
            Self::Text(text) | Self::News(text) => write(canvas, *text, right),
            Self::Choice(text) if canvas.is_portrait() => write(canvas, *text, right),
            Self::Choice(text) => {
                write(canvas, *text, right - 5);
                if selected {
                    canvas.draw_arrow(Key::Left, right - text.width(Weight::Regular) - 11, 3, sends);
                    canvas.draw_arrow(Key::Right, right - 3, 3, sends);
                }
            }
            Self::Switch(on) => canvas.draw(if *on { &ON } else { &OFF }, right - ON.width(), 2),
            Self::Chosen(true) => canvas.draw(&CHOSEN, right - CHOSEN.width(), 2),
            Self::More => canvas.draw(&TO_RIGHT, right - TO_RIGHT.width(), 3),
            Self::Carried => {
                canvas.draw_arrow(Key::Up, right - TO_UP.width(), 2, None);
                canvas.draw_arrow(Key::Down, right - TO_DOWN.width(), 7, None);
            }
            Self::Strength(level) => {
                for bar in 0..4 {
                    let height = if bar < i32::from(*level) { [2, 3, 5, 7][bar as usize] } else { 1 };
                    canvas.fill(Area::new(right - STRENGTH + 2 * bar, 9 - height, 1, height), Ink::Dark);
                }
            }
            Self::None | Self::Chosen(false) => {}
        }
    }

    fn write(&self, canvas: &mut Canvas<'_>, text: Label<'_>, area: Area, align: Align, is_target: bool) {
        if is_target && !matches!(self, Self::News(_)) {
            canvas.write_target(text, area, align, Weight::Regular);
        } else {
            canvas.write_lines(text, area, align, Weight::Regular);
        }
    }

    fn draw_under(&self, canvas: &mut Canvas<'_>, sends: Option<Sends<'_>>, is_target: bool) {
        let area = canvas.area();
        let words = area.inset(ARROWS / 2 + 1, 0);
        let (Self::Text(text) | Self::News(text) | Self::Choice(text)) = self else { return };
        self.write(canvas, *text, words, Align::Center, is_target);
        if matches!(self, Self::Choice(_)) {
            canvas.draw_arrow(Key::Left, 2, area.height / 2 - 2, sends);
            canvas.draw_arrow(Key::Right, area.width - 5, area.height / 2 - 2, sends);
        }
    }
}

/// Gives the row in this place to whoever draws it, so its texts only have to last that long.
pub type Rows<'a> = dyn Fn(usize, &mut dyn FnMut(Row<'_>)) + 'a;

/// Things to choose from. It asks only for the rows it shows, so how many there are costs nothing.
#[derive(Clone, Copy)]
pub struct List<'a> {
    pub count: usize,
    pub selected: usize,
    pub row: &'a Rows<'a>,
    /// What to say while there are no rows. Only rows that are always there, such as settings, do without it.
    pub empty: Option<Message<'a>>,
}

impl List<'_> {
    /// How many whole rows fit. The dot of air over the first may be missing.
    fn rows_in(height: i32) -> i32 {
        (height + 1) / ROW
    }

    pub(crate) fn overflows(&self, height: i32) -> bool {
        self.count as i32 > Self::rows_in(height)
    }

    /// The selected row, when there is any. A list that shrinks can leave the selection past its end.
    pub(crate) fn selected(&self) -> Option<usize> {
        (self.count > 0).then(|| within(self.selected, self.count))
    }

    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>) {
        let Some(selected) = self.selected() else { return };
        let (count, height, portrait) = (self.count as i32, canvas.height(), canvas.is_portrait());
        let most_lines = (height - ROW + 1).max(0) / LINE;
        let more_lines = |width| {
            let mut lines = 0;
            (self.row)(selected, &mut |row| lines = (row.lines(width, portrait) - 1).min(most_lines) * LINE);
            lines
        };
        let mut area = canvas.area();
        // The lines of the selected row may be what leaves another one out of sight.
        let has_bar = self.overflows(height - more_lines(area.width));
        if has_bar {
            area.take_right(3);
        }
        let more_lines = more_lines(area.width);

        let rows = Self::rows_in(height - more_lines);
        // The selected row stays in the middle, so what comes next is always in sight.
        let first = (selected as i32 - rows / 2).clamp(0, (count - rows).max(0));
        let top = (height - more_lines - rows * ROW).min(0);
        let selected = selected as i32;
        let mut draw = |index: i32| {
            let is_selected = index == selected;
            let y = top + (index - first) * ROW + if index > selected { more_lines } else { 0 };
            let place = Area::new(area.x, y, area.width, ROW + if is_selected { more_lines } else { 0 });
            (self.row)(index as usize, &mut |row| row.draw(&mut canvas.part(place), is_selected));
        };
        // The selected one comes last, because all of the others decide what OK may do.
        (first..count.min(first + rows)).filter(|index| *index != selected).for_each(&mut draw);
        draw(selected);
        if has_bar {
            let bar = canvas.area().take_right(3);
            scroll_bar(&mut canvas.part(bar), first, rows, count);
        }
    }
}

/// Where Up and Down go in a list. A press goes round at the ends, and a key that stays down stops there.
pub fn step(selected: usize, count: usize, touch: Touch) -> usize {
    let (selected, last) = (within(selected, count), count.saturating_sub(1));
    match touch {
        Touch::Press(Key::Down) if selected == last => 0,
        Touch::Press(Key::Up) if selected == 0 => last,
        Touch::Press(Key::Down) | Touch::Repeat(Key::Down) => (selected + 1).min(last),
        Touch::Press(Key::Up) | Touch::Repeat(Key::Up) => selected.saturating_sub(1),
        _ => selected,
    }
}

/// The row that is drawn as selected. Rows can go away under a selection, so ask this before using it as an index.
pub fn within(selected: usize, count: usize) -> usize {
    selected.min(count.saturating_sub(1))
}

/// Where Left and Right go in a long list with no tabs and nothing to change in its rows: a few rows at once.
pub fn leap(selected: usize, count: usize, touch: Touch) -> usize {
    match touch {
        Touch::Press(Key::Left) | Touch::Repeat(Key::Left) => selected.saturating_sub(LEAP),
        Touch::Press(Key::Right) | Touch::Repeat(Key::Right) => (selected + LEAP).min(count.saturating_sub(1)),
        _ => step(selected, count, touch),
    }
}

/// Where the visible part is in the whole.
pub(crate) fn scroll_bar(canvas: &mut Canvas<'_>, first: i32, shown: i32, count: i32) {
    let (x, height) = (canvas.width() - 2, canvas.height());
    for y in (0..height).step_by(2) {
        canvas.dot(x + 1, y, Ink::Dark);
    }
    let length = (height * shown / count.max(1)).max(6);
    let top = (height - length) * first / (count - shown).max(1);
    canvas.fill(Area::new(x, top, 2, length), Ink::Dark);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Content, Frame, Moment, Name, Turn, View};

    #[test]
    fn what_a_held_ok_does_is_there_however_long_the_name_is() {
        let long = "Controle_da_garagem_da_casa_de_praia que ninguem usa mais, copia antiga do lado esquerdo 2.sub";
        let draw = |name, detail, verb, turn| {
            let row = |_: usize, show: &mut dyn FnMut(Row<'_>)| {
                show(Row::new(Name(name), Action::hold(verb)).icon(Icon::Radio).detail(detail));
            };
            let list = List { count: 3, selected: 1, row: &row, empty: None };
            let mut frame = Frame::new();
            let moment = Moment { age: 60_000, ..Moment::default() };
            View::new("Remotes", Content::List(list)).draw(&mut Canvas::new(&mut frame, turn, moment));
            frame
        };
        for turn in Turn::ALL {
            let details =
                [Detail::None, Detail::Text("2 min".into()), Detail::Choice("1 s".into()), Detail::Switch(true)];
            for (length, detail) in (1..=long.len()).flat_map(|length| details.map(|detail| (length, detail))) {
                let name = &long[..length];
                let (sends, deletes) = (draw(name, detail, "Send", turn), draw(name, detail, "Delete", turn));
                assert!(sends.offers(Touch::Hold(Key::Ok)) && deletes.offers(Touch::Hold(Key::Ok)), "{name}");
                assert!(!sends.strips().eq(deletes.strips()), "{turn:?}: {name}");
            }
        }
    }
}
