// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

use crate::{
    Icon,
    action::{Action, Foot},
    canvas::{Area, Canvas},
    frame::{Fit, Ink},
    glide::{Part, SLIDES},
    keyboard::{Commands, Keyboard},
    letters::{Align, LINE, Label, Weight, count_lines, fits},
    line::Number,
    list::List,
    message::{Found, Journey, Message, Question},
    motion::{self, STEP},
    pad::Pad,
    page::Page,
    pins,
    status::Status,
    typewriter::TypewriterFace,
    value::{Details, Dialing, Graph, Value},
};

/// What a screen has to say. Where each piece goes is decided here, for each way to hold the device, so a screen or a
/// mod never does it.
#[derive(Clone, Copy)]
pub struct View<'a> {
    /// Empty when the content says it all, and then it gets the room.
    pub title: Label<'a>,
    pub tabs: Option<Tabs<'a>>,
    pub status: Option<Status<'a>>,
    pub content: Content<'a>,
    /// What is good to know about the content and is no part of what OK does, in light letters. Under the thing of a
    /// [`Content::Found`] it has one fact on each line, the most important first: a display that lies down has room for
    /// one line of them. With an empty one the thing is all there is to say. Under the number of a [`Content::Graph`]
    /// it is the last news, and an empty one keeps its place. A [`Content::Drawing`] with one leaves all but the square at
    /// the top of a display that stands: there are the title and this, for whoever holds out a code.
    pub note: Option<Label<'a>>,
    /// What OK does. In a list each row says it, and this one is for while the list is empty.
    pub action: Option<Action<'a>>,
    /// What Back does, when it does more than go back: "Stops sending".
    pub back: Option<&'a str>,
    /// What Down opens: "Details", for all there is to know about the thing in the title, and all that can be done with
    /// it. Only on a [`Content::Message`], a [`Content::Invite`] or a [`Content::Graph`], where Down does nothing else.
    pub more: Option<&'a str>,
    /// What Right does, beside what OK does: a script that is paused goes on with it, and OK ends it. It is a press,
    /// and counts as OK would. Only on a [`Content::Message`], a [`Content::Invite`] or a [`Content::Graph`], where Right
    /// does nothing else. On a text it goes on reading.
    pub right: Option<Action<'a>>,
    /// The same for Left, on a [`Content::Message`] alone: the first of the three answers that a script gives.
    pub left: Option<Action<'a>>,
    /// What OK does when it is held, beside what a press of it does. On a [`Content::Pad`] or a [`Content::Value`],
    /// where the arrows have something else to do: "Power" of a remote, or "Buttons" of the pointer of a computer. In a
    /// list each row has its own: see [`Row::held`](crate::Row::held).
    pub held: Option<Action<'a>>,
    /// What the thing of a [`Content::Pad`] does right now: "High". It is in the middle of the pad, and what OK does goes
    /// to the foot, so that nobody takes one for the other. A remote has none, because it does not know. A mod cannot
    /// give it.
    pub now: Option<&'a str>,
    /// The pins at the top of the device that this is about, by their numbers, so that a person finds the hole for a
    /// wire. They are over the content, or beside the title of a pad that lies down. A mod cannot give them.
    pub pins: &'a [u8],
    /// Draws the content in a way of its own, in the place that it has. `content` says the same in words, for a program
    /// that reads the screen. The title and the foot stay as on any other screen, so what a key does is still said, and
    /// OK waits as long as it does anywhere. Down and Right can lead on from it.
    pub drawn: Option<&'a dyn Fn(&mut Canvas<'_>)>,
}

#[derive(Clone, Copy)]
pub enum Content<'a> {
    /// Things to choose from. A row that is a [`Name`](crate::Name) is what its own action acts on.
    List(List<'a>),
    /// What can be done with the thing in the title, or the buttons of its remote. All of it acts on that thing,
    /// whatever the rows say, so its name has to be read first.
    Menu(List<'a>),
    Message(Message<'a>),
    /// How to use what is in the title: "Hold OK". While a long name goes by OK does nothing yet, so the words come
    /// after it.
    Invite(Message<'a>),
    /// A long job with an end that the person waits for, such as an update.
    Journey(Journey<'a>),
    /// Something that is there in a moment, in our words. They only come when it takes longer than that.
    Loading(&'a str),
    Question(Question<'a>),
    Found(Found<'a>),
    Pad(Pad<'a>),
    Value(Value<'a>),
    Dial(Dialing<'a>),
    Details(Details<'a>),
    Page(Page<'a>),
    Graph(Graph<'a>),
    Keyboard {
        keyboard: &'a Keyboard,
        words: Commands<'a>,
    },
    /// The keys of a computer. All of them go to the thing in the title.
    Typewriter(TypewriterFace<'a>),
    /// Anything else, such as a game. It gets the whole display, and the way it is held.
    Drawing(&'a dyn Fn(&mut Canvas<'_>)),
}

/// Places side by side, always in the same order. Left and Right go from one to the other.
#[derive(Clone, Copy)]
pub struct Tabs<'a> {
    pub icons: &'a [Icon],
    pub selected: usize,
}

impl<'a> View<'a> {
    /// `title` is ours, or the [`Name`](crate::Name) of the thing the screen is about.
    pub fn new(title: impl Into<Label<'a>>, content: Content<'a>) -> Self {
        Self {
            title: title.into(),
            tabs: None,
            status: None,
            content,
            note: None,
            action: None,
            back: None,
            more: None,
            right: None,
            left: None,
            held: None,
            now: None,
            pins: &[],
            drawn: None,
        }
    }

    /// The title under a drawing that has the square over it, and then all of the note, or nothing of it.
    fn write_under(&self, note: Label<'_>, canvas: &mut Canvas<'_>) {
        let mut area = canvas.area().inset(1, 0);
        area.take_top(canvas.width() + LINE / 2);
        let lines = canvas.write_lines(self.title, area, Align::Center, Weight::Bold);
        area.take_top(lines * LINE);
        if fits(note.text, area.width, area.height / LINE, Weight::Regular) {
            canvas.write_lines(note, area, Align::Center, Weight::Regular);
        }
    }

    pub(crate) fn draw_here(&self, canvas: &mut Canvas<'_>) {
        if let Content::Drawing(draw) = self.content {
            draw(canvas);
            if let (Some(note), true) = (self.note, canvas.is_portrait()) {
                self.write_under(note, canvas);
            }
            return;
        }
        let empty;
        let content = match &self.content {
            Content::List(List { count: 0, empty: Some(message), .. })
            | Content::Menu(List { count: 0, empty: Some(message), .. }) => {
                empty = Content::Message(*message);
                &empty
            }
            content => content,
        };
        let is_target = self.is_guarded();
        // What a person answers, sends or changes here is only told by us, in our letters, with any theme. In a list that is
        // for each row to say.
        let canvas = &mut canvas.plain_if(is_target || self.content.is(Kind::PLAIN));
        let portrait = canvas.is_portrait();
        let [mut area, foot] = self.places(content, is_target, canvas);
        // Not among the places: an app that draws its own picture would carry it too.
        if !self.pins.is_empty() && (portrait || !matches!(content, Content::Pad(_))) {
            let place = area.take_top(pins::holes_height(area.width));
            pins::draw_holes(&mut canvas.part(place), &|pin| self.pins.contains(&pin));
        }
        let is_message = matches!(content, Content::Message(_));
        let is_out_of_place = (self.more.is_some() || self.right.is_some())
            && !(self.drawn.is_some() || content.is(Kind::LEADS_ON))
            || self.left.is_some() && !is_message
            || self.held.is_some() && !content.is(Kind::HOLDS)
            || self.note.is_some() && !content.is(Kind::NOTED);
        if is_out_of_place {
            canvas.worsen(Fit::Broken);
        }
        canvas.hold_body(area);
        let stage = canvas.stage();
        stage.tab = self.tabs.as_ref().map(|tabs| (tabs.selected as u8, tabs.icons.len() as u8));
        stage.is_sheet |= content.is(Kind::SHEET);
        stage.has_more |= self.more.is_some();
        self.draw_content(content, is_target, &mut canvas.part(area));
        // After the words, because what they look like decides what OK may do.
        self.foot(content, portrait, &mut |part| part.draw(&mut canvas.part(foot)));
    }

    /// In a call of its own, so that the stack has no room for it while the rest is drawn.
    #[inline(never)]
    fn draw_content(&self, content: &Content<'_>, is_target: bool, canvas: &mut Canvas<'_>) {
        if let Some(draw) = self.drawn {
            return draw(canvas);
        }
        match content {
            Content::List(list) | Content::Menu(list) => list.draw(canvas),
            Content::Invite(message) if is_target && !canvas.frame.said.can_offer_hold() => {
                Message { heading: "", body: "", ..*message }.draw(canvas);
            }
            Content::Message(message) | Content::Invite(message) => message.draw(canvas),
            Content::Journey(journey) => journey.draw(canvas),
            Content::Loading(words) => load(canvas, words),
            Content::Question(question) => question.draw(canvas),
            Content::Found(found) => found.draw(self.note.map(Label::text), canvas),
            Content::Pad(pad) => {
                pad.draw(canvas, self.now);
                if let (Some(held), None, false) = (&self.held, self.now, canvas.is_portrait()) {
                    Pad::draw_held(canvas, held);
                }
            }
            Content::Value(value) => value.draw(canvas, self.held.is_some()),
            Content::Dial(dialing) => dialing.draw(canvas),
            Content::Details(details) => details.draw(canvas, is_target),
            Content::Page(page) => page.draw(canvas, is_target),
            Content::Graph(graph) => graph.draw(self.note, canvas),
            Content::Keyboard { keyboard, words } => keyboard.draw(canvas, self.title.text, words),
            Content::Typewriter(typing) => typing.draw(canvas),
            Content::Drawing(_) => {}
        }
    }

    /// Draws what is around the picture and the words of a message, and gives the place for those. It is for an app that
    /// draws that part itself, and has nothing in it of all the other contents, which an app would have a copy of.
    pub fn draw_around(&self, canvas: &mut Canvas<'_>) -> Area {
        let [mut area, foot] = self.places(&self.content, self.is_guarded(), canvas);
        if let Content::Message(message) = &self.content {
            message.draw_progress(canvas, &mut area);
        }
        self.foot(&self.content, canvas.is_portrait(), &mut |part| part.draw(&mut canvas.part(foot)));
        area
    }

    /// Draws what is over the content, and beside it, and gives the place for the content and that for the foot.
    fn places(&self, content: &Content<'_>, is_target: bool, canvas: &mut Canvas<'_>) -> [Area; 2] {
        let portrait = canvas.is_portrait();
        let mut area = canvas.area();
        if let (Some(tabs), false) = (&self.tabs, portrait) {
            tabs.draw(&mut canvas.part(area.take_left(15)));
            area.take_left(1);
        }
        let mut foot = Area::new(0, 0, 0, 0);
        let keeps_place = portrait && content.list().is_some_and(|list| list.selected().is_some());
        self.foot(content, portrait, &mut |part| foot = area.take_bottom(part.height(portrait, keeps_place)));
        if portrait {
            if let Some(status) = &self.status {
                status.draw(&mut canvas.part(area.take_top(11)));
            }
            if let Some(tabs) = &self.tabs {
                tabs.draw(&mut canvas.part(area.take_top(14)));
            }
        }
        self.title(content, is_target, canvas, &mut area);
        [area, foot]
    }

    /// Whether something here acts on the thing in the title.
    fn is_guarded(&self) -> bool {
        [&self.action, &self.left, &self.right, &self.held].into_iter().flatten().any(Action::is_guarded)
    }

    /// Gives the foot of this screen to whoever draws it.
    fn foot(&self, content: &Content<'_>, portrait: bool, show: &mut dyn FnMut(Foot<'_>)) {
        let state = match content {
            // In portrait it is under the number, and beside it when OK takes all of the foot.
            Content::Value(value) if !portrait && self.held.is_none() => value.state,
            Content::Dial(dialing) => dialing.note,
            Content::Page(page) => page.state,
            _ => "",
        };
        let list = content.list();
        let has_rule = portrait || list.is_none();
        let mut show = |action: Option<Action<'_>>, held: Option<Action<'_>>| {
            let [back, more] = [self.back, self.more].map(|words| words.map(Action::press));
            show(Foot::new([back, more, self.left, self.right, action, held], state, has_rule));
        };
        match (list, content) {
            // In landscape the row itself says what OK does with it.
            (Some(List { row, .. }), _) => match list.and_then(List::selected).filter(|_| portrait) {
                Some(selected) => row(selected, &mut |row| show(row.action, row.held)),
                None => show(None, None),
            },
            (None, Content::Pad(pad)) if self.now.is_some() => show(Some(pad.center), self.held),
            // It has it in its corner when the display lies down.
            (None, Content::Pad(_)) => show(self.action, self.held.filter(|_| portrait)),
            _ => show(self.action, self.held),
        }
    }

    /// Writes the title at the top of the area, and leaves the rest of it.
    #[inline(never)]
    fn title(&self, content: &Content<'_>, is_target: bool, canvas: &mut Canvas<'_>, area: &mut Area) {
        let (title, text, portrait) = (&self.title, self.title.text, canvas.is_portrait());
        let list = content.list();
        let is_menu = matches!(content, Content::Menu(_));
        let (mut has_own_name, mut is_nameless) = (false, title.is_name() && text.is_empty());
        if let Some(list) = list
            && let Some(selected) = list.selected()
        {
            (list.row)(selected, &mut |row| {
                has_own_name = !is_menu && row.name.is_name();
                is_nameless |= if is_menu {
                    // The name of a row is only what is done, or what is changed.
                    !title.is_name() && [&row.action, &row.held].into_iter().flatten().any(|action| action.sends)
                } else {
                    // It may be done to the thing in the title, or to one of the others, and nothing says which.
                    title.is_name() && !has_own_name && row.is_guarded()
                };
            });
        }
        if is_nameless {
            canvas.worsen(Fit::Broken);
        }
        // What is done to a thing is the same from any list that has it.
        if title.is_name() && !has_own_name {
            canvas.frame.said.aim_at_name(text);
        } else if !has_own_name {
            // Our own words may tick: "Playing 0:12". What cannot be taken back is still only done under the same ones.
            canvas.aim_with_words(text);
        }
        canvas.name_screen(text);
        // In landscape the keyboard needs every row, and says what it is for in its field.
        let is_keyboard = matches!(content, Content::Keyboard { .. });
        if text.is_empty() || !portrait && is_keyboard {
            return;
        }
        let mut room = Area { height: LINE, ..*area }.inset(2, 0);
        if !portrait {
            self.draw_beside_title(content, canvas, &mut room, area.height);
        }
        // In a menu every row is about it.
        let canvas = &mut canvas.plain_if(is_menu && title.is_name());
        // Where OK acts on the thing in the title, its name has the lines it needs. Any name typed here fits whole.
        // Where it only says what goes on, the rest of the picture matters more.
        let is_about_title = content.is(Kind::ABOUT_TITLE);
        let upright = i32::from(portrait);
        let most = match (is_menu, is_about_title) {
            (true, _) => 2 + upright,
            (_, true) => 2 + upright + i32::from(is_target) * (1 + 2 * upright),
            _ => 1 + upright,
        };
        // Our words have to be whole, and a long name can go by, so it gets the lines that they leave.
        let least = match content {
            Content::Message(message) | Content::Invite(message) => message.least_height(area.width, portrait),
            Content::Value(value) if portrait => value.least_height(area.width),
            _ => 0,
        };
        let most = most.min((area.height - 2 - least) / LINE).max(1);
        let weight = title.weight(room.width, most);
        room.height = title.lines_up_to(most, room.width, weight) * LINE;
        let align = if portrait && self.tabs.is_some() { Align::Center } else { Align::Left };
        // The next screens may have less room for it than the row that opened them. Who read it there does not wait
        // here.
        if is_about_title || content.is(Kind::REMOTE) || is_target && list.is_none() {
            canvas.write_target(*title, room, align, weight);
        } else {
            let shown = canvas.write_label(*title, room, align, weight);
            // In a list it is the row that names what OK acts on.
            if list.is_none() && !fits(text, room.width, shown, weight) {
                canvas.frame.said.is_name_cut = true;
            }
        }
        area.take_top(room.height);
        // Rows only fit whole right under the title. When they do not need to, there is a line between them.
        if portrait || self.tabs.is_none() && !list.is_some_and(|list| list.overflows(area.height - 2)) {
            let line = area.take_top(2);
            // The field of a keyboard has a line of its own.
            if self.tabs.is_none() && !is_keyboard {
                canvas.part(line).rule(1);
            }
        }
    }

    /// What is at the end of the line of the title in landscape, whose place it takes: the clock and the battery, or which row
    /// of a long list is selected.
    fn draw_beside_title(&self, content: &Content<'_>, canvas: &mut Canvas<'_>, room: &mut Area, height: i32) {
        let own = self.title.width(Weight::Bold);
        if let Some(status) = &self.status {
            status.draw(&mut canvas.part(room.take_right(status.width(room.width - own))));
        }
        if !self.pins.is_empty() && matches!(content, Content::Pad(_)) && own + 6 + pins::small_width() <= room.width {
            pins::draw_small(&mut canvas.part(room.take_right(pins::small_width())), self.pins);
            room.take_right(6);
        }
        if let Some(list) = content.list().filter(|list| self.status.is_none() && list.overflows(height - LINE))
            && let Some(selected) = list.selected()
        {
            let count = Number::of_all(selected + 1, list.count);
            let wide = Weight::Regular.width(count.as_str());
            // The name of what everything here acts on comes before how many there are.
            if !matches!(content, Content::Menu(_))
                || Weight::Bold.width_or_more(self.title.text) + 4 + wide <= room.width
            {
                canvas.write(count.as_str(), room.right(), room.y + 1, Align::Right, Weight::Regular);
                room.take_right(wide + 4);
            }
        }
    }
}

/// What takes less than this is not worth a picture that goes away again.
const PATIENCE: u32 = 4 * STEP;

#[inline(never)]
fn load(canvas: &mut Canvas<'_>, words: &str) {
    let age = canvas.frame.moment.age;
    let Some(age) = age.checked_sub(PATIENCE) else { return canvas.moves(PATIENCE - age) };
    let mut area = canvas.area().inset(2, 0);
    let height = count_lines(words, area.width, Weight::Regular) * LINE;
    area.take_top((area.height - height - 16) / 2);
    let way = area.take_top(8);
    let way = way.center(way.width.min(72), 8);
    motion::swim(&mut canvas.part(way), age);
    area.take_top(6);
    canvas.write_lines(words, area, Align::Center, Weight::Regular);
}

/// What is so for some kinds of content, each in a bit.
struct Kind;

impl Kind {
    /// All of it is in our own letters.
    const PLAIN: u8 = 1;
    /// Down and Right can lead on from it.
    const LEADS_ON: u8 = 2;
    /// Its arrows have something else to do, so a held OK does too.
    const HOLDS: u8 = 4;
    /// It has a place for what is only good to know.
    const NOTED: u8 = 8;
    /// It asks the person for something.
    const SHEET: u8 = 16;
    /// The title is the thing that all of it is about.
    const ABOUT_TITLE: u8 = 32;
    /// The title says where the keys go.
    const REMOTE: u8 = 64;
}

impl<'a> Content<'a> {
    fn list(&self) -> Option<&List<'a>> {
        if let Self::List(list) | Self::Menu(list) = self { Some(list) } else { None }
    }

    const fn is(&self, kind: u8) -> bool {
        let all = match self {
            Self::Message(_) | Self::Invite(_) => Kind::LEADS_ON | Kind::ABOUT_TITLE,
            Self::Menu(_) | Self::Details(_) | Self::Page(_) => Kind::ABOUT_TITLE,
            Self::Question(_) => Kind::PLAIN | Kind::SHEET,
            Self::Found(_) => Kind::PLAIN | Kind::NOTED,
            Self::Pad(_) => Kind::PLAIN | Kind::HOLDS | Kind::REMOTE,
            Self::Value(Value { sends: true, .. }) => Kind::PLAIN | Kind::HOLDS | Kind::REMOTE,
            Self::Value(_) => Kind::HOLDS,
            Self::Graph(_) => Kind::LEADS_ON | Kind::NOTED,
            Self::Keyboard { .. } => Kind::SHEET,
            Self::Typewriter(_) => Kind::PLAIN | Kind::SHEET | Kind::REMOTE,
            Self::List(_) | Self::Journey(_) | Self::Loading(_) | Self::Dial(_) | Self::Drawing(_) => 0,
        };
        all & kind != 0
    }
}

impl Tabs<'_> {
    #[inline(never)]
    fn draw(&self, canvas: &mut Canvas<'_>) {
        let portrait = canvas.is_portrait();
        let (width, height) = (canvas.width(), canvas.height());
        const LIFT: i32 = 8;
        let count = self.icons.len() as i32;
        // Its icon comes up over its place, and then down on it.
        let lifted = canvas.glide(Part::Icon, self.selected as i32 * LIFT, SLIDES);
        let lift = i32::from(lifted != self.selected as i32 * LIFT);
        let mut chosen = Area::new(0, 0, 0, 0);
        for (icon, at) in self.icons.iter().zip(0..) {
            // The places share the length so that no dot is left at the end.
            let place = if portrait {
                Area::new(at * width / count, 0, (at + 1) * width / count - at * width / count, height - 1)
            } else {
                Area::new(0, at * height / count, width - 1, (at + 1) * height / count - at * height / count)
            };
            let middle = place.center(Icon::SIZE, Icon::SIZE);
            let is_chosen = at as usize == self.selected;
            canvas.draw(&canvas.icon(*icon), middle.x, middle.y - if is_chosen { lift } else { 0 });
            chosen = if is_chosen { place } else { chosen };
        }
        let (start, end) = if portrait { (chosen.x, chosen.right()) } else { (chosen.y, chosen.bottom()) };
        let start = canvas.glide(Part::TabStart, start, SLIDES);
        let length = canvas.glide(Part::TabEnd, end, SLIDES) - start;
        let place = if portrait {
            Area { x: start, width: length, ..chosen }
        } else {
            Area { y: start, height: length, ..chosen }
        };
        canvas.fill(place, Ink::Flip);
        let line = if portrait { Area::new(0, height - 1, width, 1) } else { Area::new(width - 1, 0, 1, height) };
        canvas.fill(line, Ink::Dark);
    }
}

impl fmt::Debug for View<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("View").field("title", &self.title.text).finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Detail, Dial, Fact, Frame, Graph, Icon, Key, Meaning, Moment, Name, Picture, Progress, Row, Scroll, Touch, Turn,
    };

    /// A hold that fills says that something is on its way.
    #[test]
    fn a_hold_does_not_fill_while_ok_does_nothing() {
        let name = "Controle do portão do estacionamento do prédio da avó, entrada de trás, lado esquerdo, cópia 2";
        let list = List { count: 1, selected: 0, row: &|_, show| show(Row::of(Action::hold("Apagar"))), empty: None };
        for turn in Turn::ALL {
            let [before, after] = [0, 400].map(|ok_down_for| {
                let mut frame = Frame::new();
                let moment = Moment { ok_down_for, ..Moment::default() };
                View::new(Name(name), Content::Menu(list)).draw(&mut Canvas::new(&mut frame, turn, moment));
                frame
            });
            assert!(!after.offers(Touch::Hold(Key::Ok)) && before == after, "{turn:?}");
        }
    }

    /// The first part is often the slowest, and that is where a person wonders whether it stopped.
    #[test]
    fn a_job_that_goes_on_moves_however_little_is_done() {
        for (turn, percent) in Turn::ALL.into_iter().flat_map(|turn| (0..=100).map(move |percent| (turn, percent))) {
            let count_changes = |progress| {
                let draw = |step| {
                    let mut frame = Frame::new();
                    let message = Message {
                        picture: Picture::Icon(Icon::Card),
                        heading: "Reading",
                        body: "",
                        progress: Some(progress),
                    };
                    let age = 10_000 + step * STEP;
                    let moment = Moment { now: age, age, ..Moment::default() };
                    View::new("Card", Content::Message(message)).draw(&mut Canvas::new(&mut frame, turn, moment));
                    frame
                };
                (0..40).filter(|step| draw(*step) != draw(step + 1)).count()
            };
            assert!(count_changes(Progress::Known(percent)) > 3, "{turn:?} {percent}");
            assert_eq!(count_changes(Progress::Paused(percent)), 0);
        }
    }

    /// What the person reads is what they allow. When any of it changes, a key that is on its way is for something
    /// else. Only [`Detail::News`] and what moves by itself, such as [`Progress`], say that they do not matter.
    #[test]
    fn a_held_ok_is_for_every_word_on_the_picture() {
        const WORDS: usize = 4;
        type Draw = fn(&mut Canvas<'_>, [&str; WORDS]);
        const HOLD: Action<'static> = Action::hold("Permitir");
        fn view<'a>(title: &'a str, content: Content<'a>) -> View<'a> {
            View { action: Some(HOLD), ..View::new(title, content) }
        }
        // How many words each of them has.
        let pieces: [(&str, usize, Draw); 10] = [
            ("message", 3, |canvas, [title, heading, body, _]| {
                let message = Message { picture: Picture::Icon(Icon::Card), heading, body, progress: None };
                view(title, Content::Message(message)).draw(canvas);
            }),
            ("invite", 3, |canvas, [title, heading, body, _]| {
                let message = Message { picture: Picture::Icon(Icon::Card), heading, body, progress: None };
                view(title, Content::Invite(message)).draw(canvas);
            }),
            ("question", 2, |canvas, [title, thing, ..]| {
                let question =
                    Question { icon: Icon::Card, thing: Name(thing), words: "", by: "", answers: &[HOLD], selected: 0 };
                View::new(title, Content::Question(question)).draw(canvas);
            }),
            ("value", 4, |canvas, [title, number, name, value]| {
                let value = Value {
                    number,
                    facts: &[Fact::new(name, value)],
                    state: "",
                    is_off: false,
                    sends: false,
                    pressed: None,
                };
                view(title, Content::Value(value)).draw(canvas);
            }),
            ("dial", 3, |canvas, [title, number, unit, _]| {
                view(title, Content::Dial(Dialing { dial: &Dial::new(number), unit, note: "" })).draw(canvas);
            }),
            ("details", 3, |canvas, [title, name, value, _]| {
                let details = Details { facts: &[Fact::new(name, value)], scroll: &Scroll::default() };
                view(title, Content::Details(details)).draw(canvas);
            }),
            ("page", 2, |canvas, [title, text, ..]| {
                view(title, Content::Page(Page::new(text, &Scroll::default()))).draw(canvas);
            }),
            ("graph", 3, |canvas, [title, number, unit, _]| {
                view(title, Content::Graph(Graph { number, unit, samples: &[], threshold: 45, marks: None }))
                    .draw(canvas);
            }),
            ("list", 3, |canvas, [title, name, detail, _]| {
                let row = |_: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show(Row::new(name, HOLD).detail(Detail::Text(detail.into())));
                };
                View::new(title, Content::List(List { count: 1, selected: 0, row: &row, empty: None })).draw(canvas);
            }),
            ("menu", 3, |canvas, [title, name, detail, _]| {
                let row = |_: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show(Row::new(name, HOLD).detail(Detail::Choice(detail.into())));
                };
                let list = List { count: 1, selected: 0, row: &row, empty: None };
                View::new(Name(title), Content::Menu(list)).draw(canvas);
            }),
        ];
        for (turn, (piece, count, draw)) in Turn::ALL.into_iter().flat_map(|turn| pieces.map(|piece| (turn, piece))) {
            let meaning = |words| {
                let mut frame = Frame::new();
                draw(&mut Canvas::new(&mut frame, turn, Moment::default()), words);
                assert!(frame.offers(Touch::Hold(Key::Ok)), "{turn:?} {piece}");
                frame.meaning(Key::Ok)
            };
            // Digits are words as well, and a number can only have those.
            let before = ["12"; WORDS];
            for at in 0..count {
                let mut after = before;
                after[at] = "34";
                assert!(meaning(after) != meaning(before), "{turn:?} {piece}: {at}");
            }
        }
    }

    /// Every remote has the same keys.
    #[test]
    fn an_arrow_says_which_remote_it_is_for() {
        fn draw(title: Label<'_>, turn: Turn) -> Frame {
            let facts = [Fact { sideways: true, ..Fact::new("Vento", "Forte") }];
            let value = Value { number: "23°", facts: &facts, state: "", is_off: false, sends: true, pressed: None };
            let mut frame = Frame::new();
            let action = Some(Action::press("Mais"));
            let canvas = &mut Canvas::new(&mut frame, turn, Moment::default());
            View { action, ..View::new(title, Content::Value(value)) }.draw(canvas);
            frame
        }
        for (turn, key) in Turn::ALL.into_iter().flat_map(|turn| [Key::Up, Key::Left].map(|key| (turn, key))) {
            let [one, other] =
                [Name("Ar da sala"), Name("Ar do quarto")].map(|name| draw(name.into(), turn).meaning(key));
            assert!(one.is_some() && other.is_some() && one != other, "{turn:?}");
            let number = |number, fact| {
                let facts = [Fact::new(fact, "1 h")];
                let value = Value { number, facts: &facts, state: "", is_off: false, sends: true, pressed: None };
                let mut frame = Frame::new();
                let action = Some(Action::press("Enviar").sends());
                let canvas = &mut Canvas::new(&mut frame, turn, Moment::default());
                View { action, ..View::new(Name("Ar da sala"), Content::Value(value)) }.draw(canvas);
                [Key::Up, Key::Ok].map(|key| frame.meaning(key))
            };
            // The same key of the same remote, for the next degree and for something else.
            let [up, ok] = number("23°", "Desligar em");
            assert!(up.is_some() && up == number("24°", "Desligar em")[0], "{turn:?}");
            assert!(up != number("01:00", "Desligar em")[0], "{turn:?}");
            assert!(ok.is_some() && ok != number("23°", "Ligar em")[1], "{turn:?}");
            let unnamed = draw("Ar da sala".into(), turn);
            assert!(unnamed.fit() == Fit::Broken && !unnamed.sends(Touch::Press(key)), "{turn:?}");
        }
    }

    /// Whoever waits for two long names sees how long that still is.
    #[test]
    fn the_wait_for_long_names_only_goes_forward() {
        let long = "Controle_do_portao_da_garagem_do_condominio_da_Avenida_Brasil_10_".repeat(3);
        let lengths = || (30..190).step_by(39);
        for (turn, name, value) in Turn::ALL
            .into_iter()
            .flat_map(|turn| lengths().flat_map(move |name| lengths().map(move |value| (turn, name, value))))
        {
            let mut last = 0;
            for age in (0..30_000).step_by(500) {
                let row = |_: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let row = Row::new(Name(&long[..name]), Action::hold("Apagar"));
                    show(row.detail(Detail::Text(Name(&long[..value]).into())));
                };
                let mut frame = Frame::new();
                let moment = Moment { age, ..Moment::default() };
                let list = List { count: 3, selected: 0, row: &row, empty: None };
                View::new("Tags", Content::List(list)).draw(&mut Canvas::new(&mut frame, turn, moment));
                let passed = frame.said.name_passed.unwrap_or(100);
                assert!(passed >= last, "{turn:?}: {name} and {value} after {age} ms");
                last = passed;
            }
            assert_eq!(last, 100, "{turn:?}: {name} and {value}");
        }
    }

    /// Two rooms have the same menu, whatever its rows are called.
    #[test]
    fn a_menu_that_sends_says_to_what_in_its_title() {
        let fit = |turn, title: Label<'_>, action| {
            let row = |_: usize, show: &mut dyn FnMut(Row<'_>)| {
                show(Row::new(Name("Modo"), action).detail(Detail::Choice("Frio".into())));
            };
            let list = List { count: 1, selected: 0, row: &row, empty: None };
            let mut frame = Frame::new();
            View::new(title, Content::Menu(list)).draw(&mut Canvas::new(&mut frame, turn, Moment::default()));
            frame.fit()
        };
        let (send, open) = (Action::press("Mudar").sends(), Action::press("Mudar"));
        for turn in Turn::ALL {
            assert_eq!(fit(turn, "Quarto".into(), send), Fit::Broken, "{turn:?}");
            assert_eq!(fit(turn, "Quarto".into(), open), Fit::Whole, "{turn:?}");
            assert_eq!(fit(turn, Name("Quarto").into(), send), Fit::Whole, "{turn:?}");
        }
    }

    /// What sends says to what by a name, whichever key does it. For anything else our words are enough.
    #[test]
    fn what_right_does_goes_by_the_rules_of_its_action() {
        let words = Message { picture: Picture::Icon(Icon::Card), heading: "7 days", body: "", progress: None };
        let draw = |turn, title: Label<'_>, right, too_early| {
            let mut frame = Frame::new();
            let canvas = &mut Canvas::new(&mut frame, turn, Moment { too_early, ..Moment::default() });
            View { right: Some(right), ..View::new(title, Content::Message(words)) }.draw(canvas);
            frame
        };
        let (delete, send) = (Action::press("Apagar").commits(), Action::press("Enviar").sends());
        for turn in Turn::ALL {
            let frame = draw(turn, "Capturas".into(), delete, [false; 6]);
            assert!(frame.fit() == Fit::Whole && frame.commits(Key::Right), "{turn:?}");
            assert!(!frame.strips().eq(draw(turn, "Capturas".into(), delete, [true; 6]).strips()), "{turn:?}");
            assert!(draw(turn, Name("Portão").into(), send, [false; 6]).sends(Touch::Press(Key::Right)), "{turn:?}");
            assert_eq!(draw(turn, "Portão".into(), send, [false; 6]).fit(), Fit::Broken, "{turn:?}");
        }
    }

    /// A key that went down for one number does not send another one.
    #[test]
    fn a_key_is_for_the_value_that_was_there() {
        const SEND: Action<'static> = Action::press("Enviar").sends();
        /// Of OK, and of Right where it does something.
        fn meanings(turn: Turn, content: Content<'_>) -> [Option<Meaning>; 2] {
            let mut frame = Frame::new();
            let action = content.list().is_none().then_some(SEND);
            let right = matches!(content, Content::Graph(_)).then_some(SEND);
            let view = View { action, right, ..View::new(Name("Portão"), content) };
            view.draw(&mut Canvas::new(&mut frame, turn, Moment::default()));
            assert!(frame.sends(Touch::Press(Key::Ok)));
            [Key::Ok, Key::Right].map(|key| frame.meaning(key))
        }
        for turn in Turn::ALL {
            let dial =
                |number| meanings(turn, Content::Dial(Dialing { dial: &Dial::new(number), unit: "MHz", note: "" }));
            let graph = |number| {
                meanings(turn, Content::Graph(Graph { number, unit: "MHz", samples: &[], threshold: 45, marks: None }))
            };
            let row = |detail: Detail<'_>| {
                let row = |_: usize, show: &mut dyn FnMut(Row<'_>)| show(Row::new("Modo", SEND).detail(detail));
                meanings(turn, Content::Menu(List { count: 1, selected: 0, row: &row, empty: None }))
            };
            assert!(dial("433.920") != dial("315.000") && dial("433.920") == dial("433.920"), "{turn:?}");
            let ([ok, right], other) = (graph("433.92"), graph("315.00"));
            assert!(right.is_some() && ok != other[0] && right != other[1], "{turn:?}");
            assert!(row(Detail::Choice("Frio".into())) != row(Detail::Choice("Quente".into())), "{turn:?}");
            assert!(row(Detail::Switch(true)) != row(Detail::Switch(false)), "{turn:?}");
        }
    }

    /// A mode and a fan may both be on automatic, and nobody can change them back without the arrows.
    #[test]
    fn no_value_takes_the_arrows_away() {
        const VALUES: [&str; 6] = ["1", "Forte", "Quente", "Automático", "Desumidificar", "Ventilação forte do quarto"];
        let names = ["Modo", "Vento", "Aletas"];
        let ways = Turn::ALL.into_iter().flat_map(|turn| (1..=3).map(move |count| (turn, count)));
        for ((turn, count), pick) in ways.flat_map(|way| (0..VALUES.len().pow(3)).map(move |pick| (way, pick))) {
            for sideways in 0..count {
                let facts = [0, 1, 2].map(|at| {
                    let value = VALUES[pick / VALUES.len().pow(at as u32) % VALUES.len()];
                    Fact { sideways: at == sideways, ..Fact::new(names[at], value) }
                });
                let value = Value {
                    number: "23°",
                    facts: &facts[..count],
                    state: "Enviado",
                    is_off: false,
                    sends: true,
                    pressed: None,
                };
                let action = Some(Action::press("Mais"));
                let mut frame = Frame::new();
                let canvas = &mut Canvas::new(&mut frame, turn, Moment::default());
                View { action, ..View::new(Name("Ar do quarto"), Content::Value(value)) }.draw(canvas);
                let sends = [Key::Up, Key::Down, Key::Left, Key::Right].map(|key| frame.sends(Touch::Press(key)));
                assert!(sends == [true; 4], "{turn:?} {:?}", facts.map(|fact| fact.value));
            }
        }
    }

    /// Left and Right change it, and the person sees that they did.
    #[test]
    fn a_value_that_is_cut_still_shows_that_it_changed() {
        let draw = |value: &str, turn| {
            let facts = [
                Fact::new("Modo", "Desumidificar"),
                Fact { sideways: true, ..Fact::new("Ventilação", value) },
                Fact::new("Aletas", "Para cima e para baixo"),
            ];
            let value =
                Value { number: "23°", facts: &facts, state: "Enviado", is_off: false, sends: true, pressed: None };
            let mut frame = Frame::new();
            let action = Some(Action::press("Mais"));
            let canvas = &mut Canvas::new(&mut frame, turn, Moment::default());
            View { action, ..View::new(Name("Ar do quarto"), Content::Value(value)) }.draw(canvas);
            frame
        };
        let values = ["Automática 1", "Automática 2", "Automático, forte", "Automático, fraco", "Automático"];
        for (turn, one) in Turn::ALL.into_iter().flat_map(|turn| (0..values.len()).map(move |one| (turn, one))) {
            for other in 0..one {
                let is_same = draw(values[one], turn).strips().eq(draw(values[other], turn).strips());
                assert!(!is_same, "{turn:?}: {} and {}", values[one], values[other]);
            }
        }
    }

    /// A name and a value that change places are something else.
    #[test]
    fn the_name_is_not_the_value() {
        let meaning = |name, value: &'static str| {
            let row = |_: usize, show: &mut dyn FnMut(Row<'_>)| {
                show(Row::new(name, Action::press("Enviar").sends()).detail(Detail::Text(value.into())));
            };
            let mut frame = Frame::new();
            let canvas = &mut Canvas::new(&mut frame, Turn::Landscape, Moment::default());
            View::new("", Content::List(List { count: 1, selected: 0, row: &row, empty: None })).draw(canvas);
            frame.meaning(Key::Ok)
        };
        assert!(meaning("Sala", "Quarto").is_some() && meaning("Sala", "Quarto") != meaning("Quarto", "Sala"));
    }

    /// The value of a row can come from anywhere, and it may be the only thing that says what is deleted.
    #[test]
    fn two_values_never_look_the_same_all_the_way_to_a_held_action() {
        let long = |middle: &str| ["https://example.com/", &"abc".repeat(24), middle, &"def".repeat(24)].concat();
        let pairs = [("Gate", "Gate "), ("東京", "京都"), (&*long("X"), &*long("Y"))];
        for (turn, (one, other)) in Turn::ALL.into_iter().flat_map(|turn| pairs.map(|pair| (turn, pair))) {
            let at = |value, age| {
                let row = |_: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show(Row::new("NFC", Action::hold("Apagar")).detail(Detail::Text(Name(value).into())));
                };
                let mut frame = Frame::new();
                let canvas = &mut Canvas::new(&mut frame, turn, Moment { age, ..Moment::default() });
                View::new("Tags", Content::List(List { count: 1, selected: 0, row: &row, empty: None })).draw(canvas);
                frame
            };
            let mut is_told = false;
            for age in (0..60_000).step_by(100) {
                let (one, other) = (at(one, age), at(other, age));
                is_told |= !one.strips().eq(other.strips());
                assert!(is_told || !one.offers(Touch::Hold(Key::Ok)), "{turn:?}: {age}");
            }
            assert!(is_told && at(one, 60_000).offers(Touch::Hold(Key::Ok)), "{turn:?}: {one}");
        }
    }

    #[test]
    fn a_long_name_and_a_long_value_leave_a_place_for_a_held_action() {
        let long = "Controle_do_portao_da_garagem_do_condominio_da_Avenida_Brasil_10_".repeat(3);
        for (turn, count) in Turn::ALL.into_iter().flat_map(|turn| [1, 6, 300].map(|count| (turn, count))) {
            for (name, value) in
                (1..190).step_by(9).flat_map(|name| (1..190).step_by(9).map(move |value| (name, value)))
            {
                let row = |_: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let row = Row::new(Name(&long[..name]), Action::hold("Apagar"));
                    show(row.detail(Detail::Text(Name(&long[..value]).into())));
                };
                let mut frame = Frame::new();
                let moment = Moment { age: 60_000, ..Moment::default() };
                let list = List { count, selected: 0, row: &row, empty: None };
                View::new("Tags", Content::List(list)).draw(&mut Canvas::new(&mut frame, turn, moment));
                assert!(frame.offers(Touch::Hold(Key::Ok)), "{turn:?}: {count} rows, {name} and {value}");
            }
        }
    }

    /// Two of these would look the same, and a mod may put them where only our words go.
    #[test]
    fn words_that_nobody_can_tell_apart_are_not_for_a_held_ok() {
        type Draw = fn(&mut Canvas<'_>, &str);
        const HOLD: Action<'static> = Action::hold("Gravar");
        let pieces: [Draw; 5] = [
            |canvas, title| {
                let message = Message { picture: Picture::Icon(Icon::Card), heading: "A", body: "B", progress: None };
                View { action: Some(HOLD), ..View::new(title, Content::Message(message)) }.draw(canvas);
            },
            |canvas, body| {
                let message = Message { picture: Picture::Icon(Icon::Card), heading: "A", body, progress: None };
                View { action: Some(HOLD), ..View::new("A", Content::Message(message)) }.draw(canvas);
            },
            |canvas, unit| {
                let graph = Graph { number: "433.92", unit, samples: &[], threshold: 45, marks: None };
                View { action: Some(HOLD), ..View::new("A", Content::Graph(graph)) }.draw(canvas);
            },
            |canvas, detail| {
                let row = |_: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show(Row::new(Name("Office"), HOLD).detail(Detail::Text(detail.into())));
                };
                View::new("A", Content::List(List { count: 1, selected: 0, row: &row, empty: None })).draw(canvas);
            },
            |canvas, name| {
                let row = |_: usize, show: &mut dyn FnMut(Row<'_>)| show(Row::new(name, HOLD));
                View::new("A", Content::List(List { count: 1, selected: 0, row: &row, empty: None })).draw(canvas);
            },
        ];
        for (turn, (draw, at)) in
            Turn::ALL.into_iter().flat_map(|turn| pieces.into_iter().zip(0..).map(move |piece| (turn, piece)))
        {
            for (words, is_clear) in [("Rede", true), ("東京", false), ("Rede ", false), ("A  B", false)] {
                let mut frame = Frame::new();
                draw(&mut Canvas::new(&mut frame, turn, Moment::default()), words);
                let is_whole = frame.fit() == Fit::Whole;
                assert_eq!([frame.offers(Touch::Hold(Key::Ok)), is_whole], [is_clear; 2], "{turn:?} {at}: {words:?}");
            }
        }
    }

    /// Whoever writes a screen sees it with a short name.
    #[test]
    fn a_held_action_is_there_whatever_the_name_is() {
        let message = |heading, body, progress| Message { picture: Picture::Icon(Icon::Card), heading, body, progress };
        let facts = [Fact::new("Modo", "Frio"), Fact { sideways: true, ..Fact::new("Vento", "Forte") }];
        let value = Value {
            number: "23°",
            facts: &facts,
            state: "Enviado: desligar",
            is_off: false,
            sends: true,
            pressed: None,
        };
        let (dial, scroll) = (Dial::new("433.920"), Scroll::default());
        let contents = [
            Content::Invite(message("Segure OK", "Encoste o cartão e segure até o fim", None)),
            Content::Message(message("Gravar cartão", "O que está nele será apagado", None)),
            Content::Message(message("Parou no meio", "Encoste de novo para continuar", Some(Progress::Known(40)))),
            Content::Value(value),
            Content::Value(Value { sends: false, pressed: None, ..value }),
            Content::Graph(Graph { number: "433.92", unit: "MHz", samples: &[40; 40], threshold: 45, marks: None }),
            Content::Dial(Dialing { dial: &dial, unit: "MHz", note: "" }),
            Content::Details(Details { facts: &facts, scroll: &scroll }),
            Content::Page(Page::new("DELAY 500", &scroll)),
        ];
        let long = [
            "Controle do portão da garagem do condomínio da Avenida Brasil 10",
            "2024-11-03_Controle_do_portao_do_estacionamento_norte_bloco_B_02",
            "WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW",
        ];
        let actions = [Action::hold("Gravar"), Action::press("Gravar").sends()];
        let views = contents.into_iter().zip(0..).flat_map(|(content, at)| actions.map(|action| (content, action, at)));
        for (content, action, at) in views {
            let view = View { action: Some(action), ..View::new("", content) };
            for (turn, name) in Turn::ALL.into_iter().flat_map(|turn| long.map(|name| (turn, name))) {
                for end in name.char_indices().map(|(at, letter)| at + letter.len_utf8()) {
                    let view = View { title: Name(&name[..end]).into(), ..view };
                    let mut frame = Frame::new();
                    view.draw(&mut Canvas::new(&mut frame, turn, Moment { age: 60_000, ..Moment::default() }));
                    let touch = if action.is_held() { Touch::Hold(Key::Ok) } else { Touch::Press(Key::Ok) };
                    assert!(frame.offers(touch), "{turn:?}: {at} with {:?}", &name[..end]);
                }
            }
        }
    }
}
