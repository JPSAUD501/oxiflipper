// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_quick::digest;

use crate::{
    Animation, Icon,
    action::{Action, Aside, ROW, Takes, draw_wait},
    canvas::{Area, Canvas},
    drawing,
    drawing::Drawing,
    feel::Place,
    frame::Ink,
    glide::{self, Kept, Part, SLIDES, short_of},
    keys::{Key, Touch},
    letters::{Align, LINE, Label, Name, Rule, Weight, splits_word},
    line::count_letters,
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
/// The bar of a level, lying down and upright. In the line of its own that it gets upright it is as wide as that.
const LEVEL: [i32; 2] = [25, 11];
const LEVEL_HEIGHT: i32 = 7;
/// The bar in the place of the arrows, while a name goes by.
const WAIT: i32 = 20;
/// The dots in the place of a value that only fits when its row is selected, and the air before them.
const HIDDEN: i32 = 9;
/// How many lines a name has at most upright, and a value under it, while the row is not selected.
const MOST_AT_REST: i32 = 2;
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
    /// A setting that Left and Right change on the spot, too, for what is felt and not read: how loud, how bright. In
    /// percent.
    Level(u8),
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
    /// A line is over it: see [`Self::apart`].
    is_apart: bool,
    /// The name is the action itself, so only the mark goes beside it.
    is_action: bool,
    /// Nothing else on the screen says what OK does with it.
    is_alone: bool,
    /// See [`Self::coming`].
    pub is_coming: bool,
}

/// Where the parts of a row go, and how many lines they take. It is worked out once for each time that a row is drawn.
struct Laid {
    name: Area,
    /// What OK does is in the row.
    has_mark: bool,
    /// With its word, beside the name.
    has_label: bool,
    /// It sends or cannot be taken back, so what it does has to be there. It goes after the end of a long name.
    is_label_last: bool,
    /// The value has rows of its own, under the name. In landscape it only has them while the row is selected.
    is_under: bool,
    /// How many lines the name takes, and the value under it.
    lines: i32,
    values: i32,
    /// One more, when there is no room for the action after the name.
    own: i32,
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
        let (is_apart, is_action, is_alone, is_coming) = (false, false, false, false);
        Self { name, action, icon, picture, animation, held, detail, is_apart, is_action, is_alone, is_coming }
    }

    /// One of a list that is read as the person goes through it, and that is not here yet. A program can only go to it.
    pub fn coming() -> Self {
        Self { is_coming: true, ..Self::fact("…", "") }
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

    /// It is the first one of another group than the row before it, and a line says so.
    pub const fn apart(self) -> Self {
        Self { is_apart: true, ..self }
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

    #[inline(never)]
    fn lay_out(&self, width: i32, portrait: bool, selected: bool) -> Laid {
        let mut name = Area::new(2, 0, width - 3, ROW);
        if self.icon.is_some() || self.picture.is_some() || self.animation.is_some() {
            name.take_left(if portrait { 11 } else { 12 });
        }
        let needed = Weight::Regular.width(self.name.text);
        let has_mark = selected && self.has_mark(portrait);
        let action = self.told().filter(|_| has_mark);
        let mark = action.map_or(0, |action| action.mark_width() + 5);
        let detail = self.detail.width(portrait, selected);
        let is_open = portrait && selected;
        let is_under = match self.detail {
            Detail::Level(_) => is_open,
            Detail::Chosen(true) if is_open => {
                let splits = |room| splits_word(self.name.text, room, Weight::Regular);
                splits(name.width - detail) && !splits(name.width)
            }
            _ => self.detail.words().is_some() && needed + detail + mark > name.width,
        };
        if !is_under {
            name.take_right(detail);
        } else if !selected && !portrait && needed + HIDDEN <= name.width {
            name.take_right(HIDDEN);
        }
        // Beside a switch, the word would only repeat what it says. "Open" may give its place to a long name. What
        // sends and what is held are always there, or nobody could tell a row that only opens from one that acts at
        // once.
        let is_switch = matches!(self.detail, Detail::Switch(_));
        let label = action.filter(|action| !self.is_action && (action.is_held() || !is_switch));
        let wide = label.map_or(0, |action| action.width() + 5);
        let has_label = label.is_some() && needed + wide <= name.width;
        let is_label_last = !has_label && label.is_some_and(Action::is_guarded);
        name.take_right(match (has_label, is_label_last) {
            (true, _) => wide,
            (_, true) => 0,
            _ => mark,
        });
        let mut laid = Laid { name, has_mark, has_label, is_label_last, is_under, lines: 1, values: 0, own: 0 };
        if selected {
            // The selected row says everything. It takes the lines it needs, instead of going by while the person waits.
            let (count, last) = self.name.shape(name.width, Weight::Regular);
            (laid.lines, laid.own) = (count.max(1), i32::from(is_label_last && last + wide + 2 > name.width));
        } else if portrait {
            // Upright the names of the others would all look alike on one line. A longer one has its middle cut.
            laid.lines = self.name.lines_up_to(MOST_AT_REST, name.width, Weight::Regular).max(1);
        }
        if is_under && (selected || portrait) {
            laid.values = self.detail.lines(width, selected);
        }
        laid
    }

    /// The action whose words have to be there: with two of them, the one that is held.
    fn told(&self) -> Option<&Action<'a>> {
        self.held.as_ref().or(self.action.as_ref())
    }

    /// Whether OK does something here that the person has to know all of the name for.
    pub(crate) fn is_guarded(&self) -> bool {
        self.action.as_ref().is_some_and(Action::is_guarded) || self.held.as_ref().is_some_and(Action::is_guarded)
    }

    /// In portrait the foot of the screen says what OK does. In a choice it does the same as Right, which has its
    /// arrow.
    fn has_mark(&self, portrait: bool) -> bool {
        let is_held = self.told().is_some_and(Action::is_held);
        self.is_alone || !portrait && (is_held || !matches!(self.detail, Detail::Choice(_) | Detail::Level(_)))
    }

    /// Left and Right do the same as OK here, and by the same rules. When it has to be held they only choose.
    fn aside(&self) -> Option<Aside<'a>> {
        let turns = |action: &Action<'_>| !action.is_held() || matches!(self.detail, Detail::Switch(_));
        let action = self.action.filter(|action| action.is_guarded() && turns(action))?;
        let takes = if action.is_held() { Takes::Hold } else { Takes::Press };
        let action = Action { takes, ..action };
        Some(Aside { action, is_for_value: false, repeats: false })
    }

    #[inline(never)]
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>, is_selected: bool) {
        let canvas = &mut canvas.plain_if(self.is_guarded());
        let laid = self.lay_out(canvas.width(), canvas.is_portrait(), is_selected);
        self.draw_picture(canvas, is_selected);
        if is_selected { self.draw_selected(canvas, &laid) } else { self.draw_at_rest(canvas, &laid) }
    }

    fn draw_picture(&self, canvas: &mut Canvas<'_>, is_selected: bool) {
        let picture = if let Some(animation) = &self.animation {
            let age = if is_selected { canvas.frame.moment.age } else { u32::MAX };
            if age < animation.length() {
                canvas.moves(animation.left(age));
            }
            animation.once(age)
        } else if let Some(picture) = self.picture {
            *picture
        } else if let Some(icon) = self.icon {
            canvas.icon(icon)
        } else {
            return;
        };
        let place = Area::new(if canvas.is_portrait() { 1 } else { 2 }, 1, Icon::SIZE, Icon::SIZE);
        let middle = Area { x: 0, y: 0, ..place }.center(picture.width(), picture.height());
        canvas.part(place).draw(&picture, middle.x, middle.y);
    }

    fn draw_at_rest(&self, canvas: &mut Canvas<'_>, laid: &Laid) {
        let width = canvas.width();
        if self.is_apart {
            canvas.rule(0);
        }
        if !laid.is_under {
            self.detail.draw(canvas, &Told::AT_REST);
        }
        // The last one in sight may have less room than it needs.
        let has_room = canvas.height() >= ROW + (laid.lines + laid.values - 1) * LINE;
        let (lines, values) = if has_room { (laid.lines, laid.values) } else { (1, 0) };
        let mut place = Area { y: 1, height: lines * LINE, ..laid.name };
        let is_hidden = laid.is_under && values == 0;
        if is_hidden && canvas.is_portrait() && Weight::Regular.width(self.name.text) + HIDDEN <= place.width {
            place.take_right(HIDDEN);
        }
        // Our own words are cut only there. They are whole as soon as the list goes on.
        let label = if has_room { self.name } else { Name(self.name.text).into() };
        let taken = canvas.write_label(label, place, Align::Left, Weight::Regular);
        if is_hidden && place.right() < width - 1 {
            canvas.write("…", width - 1, 2, Align::Right, Weight::Regular);
        }
        if values > 0 {
            let area = Area::new(0, taken * LINE, width, values * LINE + 1);
            self.detail.draw_under(&mut canvas.part(area), &Told::AT_REST);
        }
    }

    fn draw_selected(&self, canvas: &mut Canvas<'_>, laid: &Laid) {
        let Laid { name, has_mark, has_label, is_label_last, is_under, .. } = *laid;
        let (whole, portrait) = (canvas.area(), canvas.is_portrait());
        // A long name and a long value share the lines, and both go by. What OK does keeps its place beside them.
        let all = (whole.height - 1) / LINE;
        let own = |most| if is_label_last && laid.lines > most { 1 } else { laid.own };
        let least = laid.lines.min((all - i32::from(is_label_last)) / 2).max(1);
        let values = laid.values.min(all - least - own(least));
        let most = all - values;
        let own = own(most);
        let needed = name.x + Weight::Regular.width(self.name.text);
        // What a press does is there beside what a held key does, when the name leaves room for both.
        let press = self.action.as_ref().filter(|_| self.held.is_some() && !portrait && has_label);
        let press = press.map(|press| (press, press.width())).filter(|(_, wide)| needed + wide + 9 <= name.right());
        let beside = press.map_or(0, |(_, wide)| wide + 6);
        let lines = Area { y: 1, width: name.width - beside, height: (most - own) * LINE, ..name };
        if self.name.is_name() {
            canvas.frame.said.aim_at_name(self.name.text);
        } else {
            canvas.need_clear(self.name.text);
            if !self.is_alone {
                canvas.frame.said.aim(self.name.text);
            }
        }
        // An arrow is not there while the name goes by, so the name comes first.
        let taken = canvas.write_target(self.name, lines, Align::Left, Weight::Regular);
        let told = Told { is_selected: true, is_target: self.is_guarded(), acts: self.aside() };
        if is_under {
            let area = Area::new(0, (taken + own) * LINE, whole.width, values * LINE + 1);
            self.detail.draw_under(&mut canvas.part(area), &told);
        } else {
            self.detail.draw(canvas, &told);
        }
        // An arrow goes on from whatever is there by now. OK is for what the person saw.
        self.detail.aim(canvas);
        let Some(action) = self.told() else { return canvas.select_cursor(whole) };
        let is_offered = match (&self.action, &self.held) {
            (Some(press), Some(held)) => {
                canvas.offer(press, false);
                canvas.offer(held, true)
            }
            _ => canvas.offer(action, false),
        };
        if let Some((press, wide)) = press {
            press.draw(canvas, name.right() - wide - 2, 0, true);
        }
        // An answer that is held fills its whole row. Anything else fills its own mark and word.
        let fills_row = is_offered && self.is_action && action.is_filling(canvas);
        if has_mark {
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
                canvas.press_row_in(Key::Ok, action, whole.inset(1, 1));
            } else {
                action.draw_wait(canvas, x, y, has_label);
            }
        } else if !portrait && !is_under && needed + 6 + WAIT <= name.right() {
            // The arrows of a choice are its marks, and they are not there yet.
            draw_wait(canvas, Area::new(name.right() - WAIT, 2, WAIT, 7));
        }
        if fills_row {
            canvas.focus(whole);
            let full = canvas.filled(whole.width, canvas.frame.moment.ok_down_for);
            canvas.fill_to(whole, full);
        } else {
            canvas.select_cursor(whole);
        }
    }
}

/// What a value has to know of its row.
struct Told<'a> {
    is_selected: bool,
    /// OK does something with it that cannot be taken back. Then no two of them look the same, and all of a long one goes by
    /// first.
    is_target: bool,
    /// What Left and Right do, when that is more than to move.
    acts: Option<Aside<'a>>,
}

impl Told<'_> {
    const AT_REST: Self = Self { is_selected: false, is_target: false, acts: None };
}

impl<'a> Detail<'a> {
    const fn words(&self) -> Option<&Label<'a>> {
        if let Self::Text(text) | Self::News(text) | Self::Choice(text) = self { Some(text) } else { None }
    }

    /// How much it takes from the name. Upright, the arrows of a choice only have their place while they are there.
    fn width(&self, portrait: bool, selected: bool) -> i32 {
        match self {
            Self::None | Self::Chosen(false) => 0,
            Self::Text(text) | Self::News(text) | Self::Choice(text) => {
                let air = match self {
                    Self::Choice(_) if !portrait || selected => ARROWS,
                    // Close to its name, a word would look like one more of it.
                    _ if portrait && count_letters(text.text) > 3 => 8,
                    _ => 4,
                };
                text.width(Weight::Regular) + air
            }
            Self::Switch(_) => ON.width() + 4,
            Self::Chosen(true) => CHOSEN.width() + 2,
            // Beside "Open", the arrow would only repeat it.
            Self::More if selected && !portrait => 0,
            Self::More => TO_RIGHT.width() + 3,
            Self::Carried => TO_UP.width() + 4,
            Self::Strength(_) => STRENGTH + 4,
            Self::Level(_) if portrait => LEVEL[1] + 3,
            Self::Level(_) => LEVEL[0] + ARROWS,
        }
    }

    /// Makes it a part of what OK acts on.
    fn aim(&self, canvas: &mut Canvas<'_>) {
        match self {
            Self::Text(text) | Self::Choice(text) if text.rule == Rule::Ours => canvas.aim_with_words(text.text),
            Self::Text(text) | Self::Choice(text) => canvas.frame.said.aim_with(text.text),
            Self::Switch(is_on) => {
                canvas.frame.said.feel.switch = Some(*is_on);
                canvas.frame.said.aim_with(if *is_on { "on" } else { "off" });
            }
            // The next step goes on from whatever is there, and OK does nothing with it.
            Self::Level(_) => {}
            Self::None | Self::News(_) | Self::Chosen(_) | Self::More | Self::Carried | Self::Strength(_) => {}
        }
    }

    /// Where a value under its name starts and ends, from the edges. The arrows of a choice are beside all of its lines.
    const fn edge_under(&self, selected: bool) -> i32 {
        if let (Self::Choice(_), true) = (self, selected) { ARROWS / 2 + 1 } else { 1 }
    }

    /// Of a value that goes under its name. When the row is not selected, one that would take more has only a sign that it
    /// is there.
    fn lines(&self, width: i32, selected: bool) -> i32 {
        let Some(text) = self.words() else { return 1 };
        if !selected && text.is_from_outside() {
            return 1;
        }
        let lines = text.lines(width - 2 * self.edge_under(selected), Weight::Regular);
        if selected || lines <= MOST_AT_REST { lines } else { 0 }
    }

    /// At the end of the first line of a row.
    #[inline(never)]
    fn draw(&self, canvas: &mut Canvas<'_>, told: &Told<'_>) {
        let (right, portrait) = (canvas.width() - 1, canvas.is_portrait());
        match self {
            Self::Text(text) | Self::News(text) | Self::Choice(text) => {
                let has_arrows = matches!(self, Self::Choice(_)) && (told.is_selected || !portrait);
                let end = if has_arrows { right - 5 } else { right };
                // No more than it needs, because the name is beside it.
                let own = text.width(Weight::Regular);
                let width = (own + 1).min(end);
                self.write(canvas, text, Area::new(end - width, 1, width, LINE), Align::Right, told);
                if has_arrows && told.is_selected {
                    draw_choice(canvas, text.text, right, right - own - 10, told);
                }
            }
            Self::Switch(on) => {
                let place = Area::new(right - ON.width(), 2, ON.width(), ON.height());
                draw_switch(canvas, *on, place.x, place.y, told.is_selected);
                for key in [Key::Left, Key::Right] {
                    if let Some(acts) = &told.acts {
                        canvas.frame.said.add_arrow(key, acts);
                        canvas.press_in(key, &acts.action, place.inset(-1, -1));
                    }
                }
            }
            Self::Chosen(true) => canvas.draw(&CHOSEN, right - CHOSEN.width(), 2),
            Self::More if told.is_selected && !portrait => {}
            Self::More => canvas.draw(&TO_RIGHT, right - TO_RIGHT.width(), 3),
            Self::Carried => {
                canvas.draw_arrow(Key::Up, right - TO_UP.width(), 2, None);
                canvas.draw_arrow(Key::Down, right - TO_DOWN.width(), 7, None);
            }
            Self::Strength(level) => {
                for (bar, height) in (0..).zip([2, 3, 5, 7]) {
                    let height = if bar < i32::from(*level) { height } else { 1 };
                    canvas.fill(Area::new(right - STRENGTH + 2 * bar, 9 - height, 1, height), Ink::Dark);
                }
            }
            Self::Level(percent) => {
                let (end, wide) = if portrait { (right, LEVEL[1]) } else { (right - 5, LEVEL[0]) };
                draw_level(canvas, Area::new(end - wide, 2, wide, LEVEL_HEIGHT), *percent);
                if told.is_selected && !portrait {
                    draw_arrows(canvas, end - wide - 5, right - 3, 3, told);
                    press_choice_in(canvas, told, Area::new(end - wide - 7, 1, right + 1, canvas.height() - 2));
                }
            }
            Self::None | Self::Chosen(false) => {}
        }
    }

    fn write(&self, canvas: &mut Canvas<'_>, text: &Label<'_>, area: Area, align: Align, told: &Told<'_>) {
        if told.is_target && !matches!(self, Self::News(_)) {
            canvas.write_target(*text, area, align, Weight::Regular);
        } else {
            canvas.write_label(*text, area, align, Weight::Regular);
        }
    }

    /// On lines of its own. When it needs one, it goes where it would be beside the name.
    #[inline(never)]
    fn draw_under(&self, canvas: &mut Canvas<'_>, told: &Told<'_>) {
        let (area, is_selected) = (canvas.area(), told.is_selected);
        if let Self::Level(percent) = self {
            let bar = Area { y: (area.height - LEVEL_HEIGHT) / 2, height: LEVEL_HEIGHT, ..area };
            draw_level(canvas, bar.inset(ARROWS / 2 + 1, 0), *percent);
        } else {
            let Some(text) = self.words().filter(|text| {
                area.height > LINE + 1 || !is_selected && text.is_from_outside()
            }) else {
                return self.draw(canvas, told);
            };
            let mut words = Area { y: 1, height: area.height - 1, ..area }.inset(self.edge_under(is_selected), 0);
            let is_choice = is_selected && matches!(self, Self::Choice(_));
            let align = if is_choice {
                Align::Center
            } else if words.height > 2 * LINE {
                // From here on it is a text to read, and no more a value beside its name.
                words.x += 1;
                Align::Left
            } else {
                Align::Right
            };
            if !is_selected && let Some(short) = text.shortened_to(words.width) {
                // All of it is there once the row is selected.
                return canvas.write(short.as_str(), words.right(), 2, Align::Right, Weight::Regular);
            }
            self.write(canvas, text, words, align, told);
            if !is_choice {
                return;
            }
            canvas.slide_choice(text.text, words, &|canvas, text, aside| {
                canvas.write_lines(text, Area { x: words.x + aside, ..words }, Align::Center, Weight::Regular);
            });
        }
        // On both sides of what is under the name.
        draw_arrows(canvas, 2, area.width - 5, area.height / 2 - 2, told);
        press_choice_in(canvas, told, area.inset(1, 1));
    }
}

fn draw_arrows(canvas: &mut Canvas<'_>, left: i32, right: i32, y: i32, told: &Told<'_>) {
    canvas.draw_arrow(Key::Left, left, y, told.acts.as_ref());
    canvas.draw_arrow(Key::Right, right, y, told.acts.as_ref());
}

/// What is around the value of a selected row that Left and Right change, which is there already: its arrows, and how the one
/// before it goes out as it comes in. The arrow of Left is here when it is at rest.
fn draw_choice(canvas: &mut Canvas<'_>, text: &str, right: i32, left: i32, told: &Told<'_>) {
    draw_arrows(canvas, left, right - 3, 3, told);
    let end = right - 4;
    let write = |canvas: &mut Canvas<'_>, text: &str, aside: i32| {
        canvas.write(text, right - 5 + aside, 2, Align::Right, Weight::Regular);
    };
    let now = canvas.glide_in_row(Part::Arrow, left, SLIDES);
    if now != left {
        let from = now.min(left);
        canvas.again(Area::new(from, 1, end - from, LINE), |canvas| {
            canvas.draw_arrow(Key::Left, now, 3, told.acts.as_ref());
            write(canvas, text, 0);
        });
    }
    canvas.slide_choice(text, Area::new(now + 4, 1, end - now - 4, LINE), &write);
    // To the end of the row and past it, so that no edge touches the arrow.
    press_choice_in(canvas, told, Area::new(now - 2, 1, canvas.width(), canvas.height() - 2));
}

/// An amount above nothing always shows, and one that is not all is never full.
fn draw_level(canvas: &mut Canvas<'_>, bar: Area, percent: u8) {
    canvas.outline(bar);
    let inside = bar.inset(2, 2);
    let width = match percent {
        0 => 0,
        100.. => inside.width,
        percent => (inside.width * i32::from(percent) / 100).clamp(1, inside.width - 1),
    };
    canvas.fill(Area { width, ..inside }, Ink::Dark);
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
fn press_choice_in(canvas: &mut Canvas<'_>, told: &Told<'_>, area: Area) {
    // OK does the same as Right.
    for key in [Key::Left, Key::Right, Key::Ok] {
        if let Some(Aside { action, .. }) = &told.acts {
            canvas.press_row_in(key, action, area);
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

    /// How tall a row is. Only one that is selected, or that is seen upright, has more than a line.
    #[inline(never)]
    fn height_of(&self, index: usize, selected: usize, room: Room) -> i32 {
        let mut lines = 1;
        if index == selected || room.portrait {
            (self.row)(index, &mut |row| {
                let laid = row.lay_out(room.width, room.portrait, index == selected);
                lines = laid.lines + laid.own + laid.values;
            });
        }
        let most = (room.height - ROW + 1).max(0) / LINE;
        ROW + (lines - 1).min(most) * LINE
    }

    /// How far it is from this row to the next one.
    fn tall_of(&self, index: usize, selected: usize, room: Room) -> i32 {
        let tall = self.height_of(index, selected, room);
        tall + room.air_under(tall)
    }

    /// Which rows are in sight.
    fn sight(&self, selected: usize, mut room: Room) -> Sight {
        // The dot of air over the first one may be missing.
        let height = room.height + 1;
        let is_whole = !self.overflows(room.height)
            && (0..self.count).map(|at| self.tall_of(at, selected, room)).sum::<i32>() <= height;
        room.width -= if is_whole { 0 } else { BAR };
        let own = self.height_of(selected, selected, room);
        // What is left of it, without the rows over the selected one and those under it.
        let (mut first, mut end) = (selected, selected + 1);
        let mut left = height - (own + room.air_under(own)).min(height);
        // The selected row stays in the middle, so what comes next is always in sight. Where the list ends there is more
        // room on the other side.
        let mut above = 0;
        while first > 0 {
            let next = self.tall_of(first - 1, selected, room);
            if above + next > left {
                break;
            }
            (first, above, left) = (first - 1, above + next, left - next);
        }
        while end < self.count {
            let next = self.tall_of(end, selected, room);
            if next > left {
                break;
            }
            (end, left) = (end + 1, left - next);
        }
        while end == self.count && first > 0 {
            let next = self.tall_of(first - 1, selected, room);
            if next > left {
                break;
            }
            (first, left) = (first - 1, left - next);
        }
        // A row of several lines may not fit in what is left, and then it has one.
        if end < self.count && left >= ROW {
            (end, left) = (end + 1, left - ROW);
        }
        Sight { room, is_whole, first, end, selected: own, top: (left - 1).min(0) }
    }

    #[inline(never)]
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>) {
        let Some(selected) = self.selected() else { return };
        canvas.frame.said.feel.at = Some(Place { at: selected, of: self.count });
        let Sight { is_whole, room, first, end, selected: tallest, top } = self.sight(selected, Room::of(canvas));
        let mut kept = Kept { count: self.count, selected, first, top, ..Kept::default() };
        canvas.draws_row(selected);
        let (mut own, mut y) = (Area::new(0, 0, room.width, 0), top);
        for index in first..end {
            let tall = if index == selected { tallest } else { self.height_of(index, selected, room) };
            let place = Area::new(0, y, room.width, tall.min(room.height - y));
            let mut name = 0;
            (self.row)(index, &mut |row| {
                name = short_of(digest(0, row.name.text.as_bytes()));
                if index != selected {
                    row.draw(&mut canvas.part(place), false);
                }
            });
            if index == selected {
                own = place;
            }
            let tall = tall + room.air_under(tall);
            if let (Some(to), Some(of)) = (kept.talls.get_mut(index - first), kept.names.get_mut(index - first)) {
                (*to, *of) = (tall.clamp(0, u8::MAX.into()) as u8, name);
            }
            y += tall;
        }
        // It comes last, because all of the others decide what OK may do.
        (self.row)(selected, &mut |row| row.draw(&mut canvas.part(own), true));
        if !is_whole {
            let bar = canvas.area().take_right(BAR);
            scroll_bar(&mut canvas.part(bar), first as i32, (end - first) as i32, self.count as i32);
        }
        kept.more = tallest + room.air_under(tallest) - self.tall_of(selected, NONE, room);
        let under = |other: usize| {
            let mut far = 0;
            for at in other.min(first)..other.max(first).min(self.count) {
                // Further than this it is no way to look at.
                if far > room.height {
                    break;
                }
                far += self.tall_of(at, NONE, room);
            }
            if other <= first { far } else { -far }
        };
        let Some(rows) = canvas.move_rows(kept, room.height, &under) else { return canvas.move_cursor() };
        canvas.again(Area { width: room.width, ..canvas.area() }, |canvas| {
            self.draw_moving(canvas, &rows, room, selected, (first, top));
        });
        // The bar went with what was cleared.
        if let Some((_, now)) = canvas.cursor() {
            canvas.select(now);
        }
    }

    /// The rows on their way, from the first one in sight on and then from it back up.
    fn draw_moving(&self, canvas: &mut Canvas<'_>, rows: &glide::Rows, room: Room, selected: usize, (first, top): (usize, i32)) {
        for goes_up in [true, false] {
            let (mut index, mut y) = (first, top);
            loop {
                if goes_up {
                    if index == 0 {
                        break;
                    }
                    index -= 1;
                    y -= self.tall_of(index, selected, room);
                } else if index >= self.count {
                    break;
                }
                let tall = self.height_of(index, selected, room);
                // The last one in sight may have less room there, and is drawn for that.
                let whole = if y < room.height { tall.min(room.height - y) } else { tall };
                let (down, taller) = rows.shift(index, selected);
                let place = Area::new(0, y + down, room.width, whole + taller);
                if place.bottom() > 0 && place.y < room.height {
                    let whole = Area::new(0, 0, room.width, whole);
                    (self.row)(index, &mut |row| {
                        row.draw(&mut canvas.part(place).part(whole), index == selected);
                    });
                } else if goes_up || y >= room.height {
                    // Where the row is as it goes by is past the edge. The first ones may be over it already.
                    break;
                }
                if !goes_up {
                    (index, y) = (index + 1, y + tall + room.air_under(tall));
                }
            }
        }
    }
}

/// In the place of the row that is selected, for how a list would be without one.
const NONE: usize = usize::MAX;

/// What the rows have of the display.
#[derive(Clone, Copy)]
struct Room {
    width: i32,
    height: i32,
    portrait: bool,
}

impl Room {
    fn of(canvas: &Canvas<'_>) -> Self {
        Self { width: canvas.width(), height: canvas.height(), portrait: canvas.is_portrait() }
    }

    /// What is free under a row upright, where some have one line and others more: without it nobody sees where each ends.
    const fn air_under(self, tall: i32) -> i32 {
        if self.portrait && tall > ROW { 2 } else { 0 }
    }
}

/// The rows of a [`List`] that a picture has.
struct Sight {
    /// With the bar beside them that there is when some are missing.
    room: Room,
    is_whole: bool,
    first: usize,
    /// The one after the last of them.
    end: usize,
    /// How tall the selected one is.
    selected: i32,
    /// Where the first one starts.
    top: i32,
}

/// What a [`scroll_bar`] takes from the rows.
const BAR: i32 = 3;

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
        let (all, some, of) = (all.max(0) as u32, some.max(0) as u32, of.max(1) as u32);
        // Of what is so long that it does not fit 32 bits, the last ones make no dot.
        let less = 8_u32.saturating_sub(of.leading_zeros());
        (all.saturating_mul(some >> less) / (of >> less)).min(all) as i32
    };
    let length = part(height, shown, count).max(6);
    let top = part(height - length, first, count.saturating_sub(shown));
    let top = canvas.glide(Part::Thumb, top, SLIDES);
    canvas.fill(Area::new(x, top, 2, length), Ink::Dark);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Content, Fit, Frame, Moment, Turn, View};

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
