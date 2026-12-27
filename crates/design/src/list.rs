// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    Animation, Icon,
    action::{Action, Aside, ROW, Takes, draw_wait},
    canvas::{Area, Canvas},
    drawing,
    drawing::Drawing,
    frame::{Ink, digest},
    glide::{Kept, Part, SLIDES, short_of},
    keys::{Key, Touch},
    letters::{Align, LINE, Label, Rule, Weight},
    message::Message,
};

pub(crate) const TO_LEFT: Drawing = drawing!("..#" ".##" "###" ".##" "..#");
pub(crate) const TO_RIGHT: Drawing = drawing!("#.." "##." "###" "##." "#..");
/// The same while it is too early for what they do.
pub(crate) const EARLY_LEFT: Drawing = drawing!("..#" ".#." "#.." ".#." "..#");
pub(crate) const EARLY_RIGHT: Drawing = drawing!("#.." ".#." "..#" ".#." "#..");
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
const ARROWS: i32 = 13;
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
    /// The same, for what changes by itself again and again and does not matter to what OK does: "−67 dBm", "2 s ago".
    /// A held key gets to its end while it changes, when the event that brings it is a `Change::Stay`.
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
    /// In the place of the icon: see [`Self::picture`] and [`Self::animation`].
    picture: Option<&'a Drawing<'a>>,
    animation: Option<Animation<'a>>,
    /// What a held OK does: see [`Self::held`].
    pub held: Option<Action<'a>>,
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
    /// It sends or cannot be taken back, so what it does has to be there. It goes after the end of a long name.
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
        let (name, action, icon, held) = (name.into(), None, None, None);
        let (picture, animation) = (None, None);
        Self { name, action, icon, picture, animation, held, detail, is_action: false, is_alone: false }
    }

    /// Something to do, such as "Lock", and not a thing to do something with.
    pub fn of(action: Action<'a>) -> Self {
        Self { is_action: true, ..Self::new(action.label, action) }
    }

    pub(crate) fn answer(action: Action<'a>) -> Self {
        Self { is_alone: true, ..Self::of(action) }
    }

    /// Whether it is [`Row::of`] an action.
    pub const fn is_action(&self) -> bool {
        self.is_action
    }

    pub const fn icon(self, icon: Icon) -> Self {
        Self { icon: Some(icon), ..self }
    }

    /// A picture that is not one of ours, from an app, a mod, a script or a theme, in the place of the icon. One of another size is in
    /// the middle of that place, and what goes past its edges is left out, so it never covers a word.
    pub const fn picture(self, picture: &'a Drawing<'a>) -> Self {
        Self { picture: Some(picture), animation: None, ..self }
    }

    /// The same for one that moves. It is played once when the row is selected, and then it rests, as all else on a
    /// screen that waits for the person.
    pub const fn animation(self, animation: Animation<'a>) -> Self {
        Self { picture: None, animation: Some(animation), ..self }
    }

    /// What is in the place of the icon, when it is not one of ours.
    pub const fn own_picture(&self) -> Option<&'a Drawing<'a>> {
        self.picture
    }

    pub const fn own_animation(&self) -> Option<Animation<'a>> {
        self.animation
    }

    /// What OK does when it is held, beside what a press of it does: "Open" is a press and "Send" is held. A press only
    /// opens something, and what is held may send or use it at once. The held one always says what it does. The press
    /// does too, where there is room for both.
    pub const fn held(self, held: Action<'a>) -> Self {
        Self { held: Some(held), ..self }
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
        if self.icon.is_some() || self.picture.is_some() || self.animation.is_some() {
            name.take_left(if portrait { 11 } else { 12 });
        }
        let needed = Weight::Regular.width_or_more(self.name.text);
        let action = self.told().filter(|_| selected && self.has_mark(portrait));
        let mark = action.map_or(0, |action| action.mark_width() + 5);
        let detail = self.detail_beside(portrait, selected).width(portrait);
        let is_under = match self.detail {
            Detail::Choice(_) if portrait && selected => true,
            Detail::Text(_) | Detail::News(_) | Detail::Choice(_) => needed + detail + mark > name.width,
            Detail::Chosen(true) if portrait && selected => {
                self.name.is_split(name.width - detail) && !self.name.is_split(name.width)
            }
            _ => false,
        };
        if !is_under {
            name.take_right(detail);
        } else if !selected && needed + HIDDEN + 4 <= name.width {
            name.take_right(HIDDEN + 4);
        }
        // Beside a switch, the word would only repeat what it says. "Open" may give its place to a long name. What
        // sends and what is held are always there, or nobody could tell a row that only opens from one that acts at
        // once.
        let is_switch = matches!(self.detail, Detail::Switch(_));
        let label = action.filter(|action| !self.is_action && (action.is_held() || !is_switch));
        let has_label = label.is_some_and(|action| needed + action.width() + 5 <= name.width);
        let is_label_last = !has_label && label.is_some_and(|action| action.is_guarded());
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
        let label = self.told().map_or(0, |action| action.width() + 7);
        places.is_label_last && (count > most || last + label > places.name.width)
    }

    /// The action whose words have to be there: with two of them, the one that is held.
    fn told(&self) -> Option<Action<'a>> {
        self.held.or(self.action)
    }

    /// Whether OK does something here that the person has to know all of the name for.
    pub(crate) fn is_guarded(&self) -> bool {
        self.action.into_iter().chain(self.held).any(|action| action.is_guarded())
    }

    /// In portrait the foot of the screen says what OK does. In a choice it does the same as Right, which has its
    /// arrow.
    fn has_mark(&self, portrait: bool) -> bool {
        let is_held = self.told().is_some_and(|action| action.is_held());
        self.is_alone || !portrait && (is_held || !matches!(self.detail, Detail::Choice(_)))
    }

    /// Left and Right do the same as OK here, and by the same rules. When it has to be held they only choose.
    fn aside(&self) -> Option<Aside<'a>> {
        let turns = |action: &Action<'_>| !action.is_held() || matches!(self.detail, Detail::Switch(_));
        let action = self.action.filter(|action| action.is_guarded() && turns(action))?;
        let takes = if action.is_held() { Takes::Hold } else { Takes::Press };
        let action = Action { takes, ..action };
        Some(Aside { action, is_for_value: false, repeats: false })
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
        let age = if is_selected { canvas.moment().age } else { u32::MAX };
        let moving = self.animation.map(|animation| {
            if age < animation.length() {
                canvas.moves(animation.left(age));
            }
            animation.once(age)
        });
        if let Some(picture) = moving.as_ref().or(self.picture).or(self.icon.map(Icon::drawing)) {
            let place = Area::new(2, 1, Icon::SIZE, Icon::SIZE);
            let middle = Area { x: 0, y: 0, ..place }.center(picture.width(), picture.height());
            canvas.part(place).draw(picture, middle.x, middle.y);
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
        let least = self.name.lines_up_to((all - i32::from(is_label_last)) / 2, name.width, Weight::Regular).max(1);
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
        let is_target = self.is_guarded();
        // An arrow is not there while the name goes by, so the name comes first.
        if let Some(detail) = detail {
            detail.draw(canvas, true, self.aside(), is_target);
        }
        if is_under {
            let area = Area::new(0, 1 + (taken + own) * LINE, width, value * LINE);
            self.detail.draw_under(&mut canvas.part(area), self.aside(), is_target);
        }
        // An arrow goes on from whatever is there by now. OK is for what the person saw.
        self.detail.aim(canvas);
        let Some(action) = &self.told() else {
            return canvas.select_cursor(canvas.area());
        };
        let is_offered = match (&self.action, self.held) {
            (Some(press), Some(held)) => {
                canvas.offer(press);
                canvas.offer_held(&held)
            }
            _ => canvas.offer(action),
        };
        if let Some(press) = self.action.filter(|_| self.held.is_some() && !portrait && has_label) {
            let x = name.x + Weight::Regular.width_or_more(self.name.text) + 6;
            if x + press.width() + 3 <= name.right() {
                press.draw(canvas, name.right() - press.width() - 2, 0, true);
            }
        }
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
                if !fills_row && action.fill(canvas, x, y, has_label) {
                    canvas.select(action.area(x, y, has_label));
                }
            } else {
                action.draw_wait(canvas, x, y, has_label);
            }
        } else if !portrait && !is_under {
            // The arrows of a choice are its marks, and they are not there yet.
            let place = Area::new(name.right() - WAIT, 2, WAIT, 7);
            if name.x + Weight::Regular.width_or_more(self.name.text) + 6 <= place.x {
                draw_wait(canvas, place);
            }
        }
        if is_offered && self.has_mark(portrait) {
            canvas.press_row_in(Key::Ok, action, canvas.area().inset(1, 1));
        }
        if fills_row {
            canvas.focus(canvas.area());
            let full = canvas.filled(width, canvas.moment().ok_down_for);
            canvas.fill_to(canvas.area(), full);
        } else {
            canvas.select_cursor(canvas.area());
        }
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
            Self::Chosen(true) => CHOSEN.width() + 2,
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
            Self::Chosen(true) => 1,
            _ => 0,
        }
    }

    /// `is_target` is whether OK does something with it that cannot be taken back. Then no two of them look the same,
    /// and all of a long one goes by first.
    fn draw(&self, canvas: &mut Canvas<'_>, selected: bool, acts: Option<Aside<'_>>, is_target: bool) {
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
                    let left = right - text.width(Weight::Regular) - 10;
                    canvas.draw_arrow(Key::Left, left, 3, acts);
                    canvas.draw_arrow(Key::Right, right - 3, 3, acts);
                    let end = right - 4;
                    let now = canvas.glide_in_row(Part::Arrow, left, SLIDES);
                    if now != left {
                        let from = now.min(left);
                        canvas.again(Area::new(from, 1, end - from, LINE), |canvas| {
                            canvas.draw_arrow(Key::Left, now, 3, acts);
                            canvas.write(text.text, right - 5, 2, Align::Right, Weight::Regular);
                        });
                    }
                    let window = Area::new(now + 4, 1, end - now - 4, LINE);
                    canvas.slide_choice(text.text, window, &|canvas, text, aside| {
                        canvas.write(text, right - 5 + aside, 2, Align::Right, Weight::Regular);
                    });
                    // To the end of the row and past it, so that no edge touches the arrow.
                    press_choice_in(canvas, acts, Area::new(now - 2, 1, canvas.width(), canvas.height() - 2));
                }
            }
            Self::Switch(on) => {
                const SIDES: [Key; 2] = [Key::Left, Key::Right];
                canvas.act_aside(SIDES, acts);
                draw_switch(canvas, *on, right - ON.width(), 2, selected);
                if let Some(Aside { action, .. }) = &acts {
                    let place = Area::new(right - ON.width() - 1, 1, ON.width() + 2, ON.height() + 2);
                    SIDES.into_iter().for_each(|key| canvas.press_in(key, action, place));
                }
            }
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

    fn draw_under(&self, canvas: &mut Canvas<'_>, acts: Option<Aside<'_>>, is_target: bool) {
        let area = canvas.area();
        let words = area.inset(ARROWS / 2 + 1, 0);
        let (Self::Text(text) | Self::News(text) | Self::Choice(text)) = self else {
            return self.draw(canvas, true, acts, is_target);
        };
        self.write(canvas, *text, words, Align::Center, is_target);
        if matches!(self, Self::Choice(_)) {
            canvas.slide_choice(text.text, words, &|canvas, text, aside| {
                canvas.write_lines(text, Area { x: words.x + aside, ..words }, Align::Center, Weight::Regular);
            });
        }
        if matches!(self, Self::Choice(_)) {
            canvas.draw_arrow(Key::Left, 2, area.height / 2 - 2, acts);
            canvas.draw_arrow(Key::Right, area.width - 5, area.height / 2 - 2, acts);
            press_choice_in(canvas, acts, Area { height: area.height - 1, ..area.inset(1, 0) });
        }
    }
}

/// Its knob slides to the other side, and leaves it full or empty behind it.
fn draw_switch(canvas: &mut Canvas<'_>, is_on: bool, x: i32, y: i32, is_selected: bool) {
    const KNOB: i32 = 3;
    const FROM: i32 = 2;
    const TO: i32 = 6;
    let rest = if is_on { TO } else { FROM };
    let knob = if is_selected { canvas.glide_in_row(Part::Switch, rest, SLIDES) } else { rest };
    if knob <= FROM || knob >= TO {
        return canvas.draw(if knob >= TO { &ON } else { &OFF }, x, y);
    }
    canvas.outline(Area::new(x, y, ON.width(), ON.height()));
    canvas.fill(Area::new(x + 1, y + 1, knob + KNOB, ON.height() - 2), Ink::Dark);
    canvas.fill(Area::new(x + knob, y + 2, KNOB, KNOB), Ink::Clear);
}

/// The value goes with its arrows. One of them alone would look like one more letter of it.
fn press_choice_in(canvas: &mut Canvas<'_>, acts: Option<Aside<'_>>, area: Area) {
    if let Some(Aside { action, .. }) = &acts {
        // OK does the same as Right.
        [Key::Left, Key::Right, Key::Ok].into_iter().for_each(|key| canvas.press_row_in(key, action, area));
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

    #[inline(never)]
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
        let has_bar = self.overflows(height) || self.overflows(height - more_lines(area.width));
        if has_bar {
            area.take_right(3);
        }
        let more_lines = more_lines(area.width);

        let rows = Self::rows_in(height - more_lines);
        // The selected row stays in the middle, so what comes next is always in sight.
        let first = (selected as i32 - rows / 2).clamp(0, (count - rows).max(0));
        let top = (height - more_lines - rows * ROW).min(0);
        let (at, selected) = (selected, selected as i32);
        let mut kept = Kept {
            count: self.count,
            selected: at,
            first: first as usize,
            scroll: first * ROW - top,
            more: more_lines,
            ..Kept::default()
        };
        canvas.draws_row(at);
        let mut draw = |index: i32| {
            let is_selected = index == selected;
            let y = top + (index - first) * ROW + if index > selected { more_lines } else { 0 };
            let place = Area::new(area.x, y, area.width, ROW + if is_selected { more_lines } else { 0 });
            (self.row)(index as usize, &mut |row| {
                row.draw(&mut canvas.part(place), is_selected);
                if let Some(name) = kept.names.get_mut((index - first) as usize) {
                    *name = short_of(digest(0, row.name.text));
                }
            });
        };
        // The selected one comes last, because all of the others decide what OK may do.
        (first..count.min(first + rows)).filter(|index| *index != selected).for_each(&mut draw);
        draw(selected);
        if has_bar {
            let bar = canvas.area().take_right(3);
            scroll_bar(&mut canvas.part(bar), first, rows, count);
        }
        let Some(rows) = canvas.move_rows(kept, height) else { return canvas.move_cursor() };
        canvas.again(area, |canvas| {
            for index in rows.first()..self.count {
                let (y, tall) = rows.place(index, at);
                if y >= height {
                    break;
                }
                let whole = Area::new(0, 0, area.width, ROW + if index == at { more_lines } else { 0 });
                let mut part = canvas.part(Area::new(area.x, y, area.width, tall));
                (self.row)(index, &mut |row| row.draw(&mut part.part(whole), index == at));
            }
        });
        // The bar went with what was cleared.
        if let Some((_, now)) = canvas.cursor() {
            canvas.select(now);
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
    let selected = within(selected, count);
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
    let part = |all: i32, some: i32, of: i32| {
        (i64::from(all) * i64::from(some) / i64::from(of.max(1))).clamp(0, all.max(0).into()) as i32
    };
    let length = part(height, shown, count).max(6);
    let top = part(height - length, first, count.saturating_sub(shown));
    let top = canvas.glide(Part::Thumb, top, SLIDES);
    canvas.fill(Area::new(x, top, 2, length), Ink::Dark);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Content, Fit, Frame, Moment, Name, Turn, View};

    #[test]
    fn a_leap_begins_at_the_row_that_is_drawn_as_selected() {
        assert_eq!(leap(299, 200, Touch::Press(Key::Left)), 199 - LEAP);
        assert_eq!(leap(299, 200, Touch::Press(Key::Right)), 199);
    }

    #[test]
    fn the_arrows_of_a_setting_go_by_the_rules_of_its_action() {
        let actions = [(Action::press("Change"), false), (Action::press("Change").commits(), true)];
        let details = [Detail::Choice("7 days".into()), Detail::Switch(false)];
        let kinds = actions.into_iter().flat_map(|(action, commits)| details.map(|detail| (action, commits, detail)));
        for turn in Turn::ALL {
            let hold = Action::hold("Change");
            let row = |_: usize, show: &mut dyn FnMut(Row<'_>)| {
                show(Row::new("Sharing", hold).detail(Detail::Switch(false)));
            };
            let list = List { count: 1, selected: 0, row: &row, empty: None };
            let mut frame = Frame::new();
            View::new("Settings", Content::List(list)).draw(&mut Canvas::new(&mut frame, turn, Moment::default()));
            let is_still = |key| frame.is_too_soon(Touch::Press(key)) && frame.is_too_soon(Touch::Repeat(key));
            assert!(frame.offers(Touch::Hold(Key::Ok)) && is_still(Key::Left) && is_still(Key::Right), "{turn:?}");
        }
        for ((action, commits, detail), turn) in kinds.flat_map(|kind| Turn::ALL.map(|turn| (kind, turn))) {
            let row = |_: usize, show: &mut dyn FnMut(Row<'_>)| {
                show(Row::new("Captures", action).detail(detail));
            };
            let list = List { count: 1, selected: 0, row: &row, empty: None };
            let mut frame = Frame::new();
            View::new("Settings", Content::List(list)).draw(&mut Canvas::new(&mut frame, turn, Moment::default()));
            assert!(frame.fit() == Fit::Whole && frame.offers(Touch::Press(Key::Ok)), "{turn:?}");
            assert!([Key::Ok, Key::Left, Key::Right].iter().all(|key| frame.commits(*key) == commits), "{turn:?}");
            // The picture says when it is too early for it.
            let mut early = Frame::new();
            let moment = Moment { too_early: [true; 6], ..Moment::default() };
            View::new("Settings", Content::List(list)).draw(&mut Canvas::new(&mut early, turn, moment));
            assert!(early.strips().eq(frame.strips()) != commits, "{turn:?}");
        }
    }

    #[test]
    fn what_acts_at_once_says_so_however_long_the_name_is() {
        let long = "Controle_da_garagem_da_casa_de_praia que ninguem usa mais, copia antiga do lado esquerdo 2.sub";
        let draw = |name, detail, action, turn| {
            let row = |_: usize, show: &mut dyn FnMut(Row<'_>)| {
                show(Row::new(Name(name), action).icon(Icon::Radio).detail(detail));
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
                let differ = |one, other| {
                    let (one, other) = (draw(name, detail, one, turn), draw(name, detail, other, turn));
                    assert!(one.offers(Touch::Hold(Key::Ok)) && other.offers(Touch::Hold(Key::Ok)), "{name}");
                    assert!(!one.strips().eq(other.strips()), "{turn:?}: {name}");
                };
                differ(Action::hold("Send"), Action::hold("Delete"));
                // The arrows of a choice and the knob of a switch say what a press does there.
                if matches!(detail, Detail::None | Detail::Text(_)) {
                    differ(Action::press("Use").sends(), Action::press("Open"));
                }
            }
        }
    }
}
