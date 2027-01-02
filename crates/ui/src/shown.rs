// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{
    Action, Battery, Canvas, Content, Gauge, Label, Launcher, Mark, Message, Picture, Progress, Status, Turn, View,
    system::{Lock, Passcode, Prompt},
};

use crate::{
    arrows::AtHome,
    beside::{Goes, Marks},
    condition::Condition,
    guests::Arrival,
    sdcard::SdCard,
    settings::Settings,
    words::Voice,
};

/// What a screen can say of the device, besides its settings.
#[derive(Clone, Copy)]
pub struct Known<'a> {
    /// There is none while nobody knows how the device is.
    pub condition: Option<&'a Condition>,
    /// There is none while nobody said how it is.
    pub card: Option<SdCard>,
    /// What goes on beside the screen that is shown.
    pub goes: Goes,
    pub voice: Voice<'a>,
    pub home: &'a AtHome,
}

impl<'a> Known<'a> {
    /// The marks of a screen that is not the lock.
    pub fn marks(&self, settings: &Settings) -> Marks {
        self.marks_with(settings, false, false)
    }

    /// The marks that also come over a screen without a line of its own: that somebody looks along, and what goes on.
    pub(crate) fn marks_beside(&self) -> Marks {
        self.add_beside(Marks::default())
    }

    fn add_beside(&self, marks: Marks) -> Marks {
        let is_watched = self.condition.is_some_and(|condition| condition.programs.is_watching);
        marks.add(is_watched.then_some(Mark::Watched)).goes(self.goes)
    }

    pub(crate) fn marks_with(&self, settings: &Settings, is_locked: bool, is_waiting: bool) -> Marks {
        // Whoever holds it has to know that a cable can use it, whatever the line is to show.
        let is_open = is_locked && (settings.lock.usb || settings.lock.bluetooth);
        let marks =
            Marks::default().add(is_waiting.then_some(Mark::Waiting)).add(is_open.then_some(Mark::OpenWhileLocked));
        let marks = self.add_beside(marks);
        if !settings.line.marks {
            return marks;
        }
        let card = match self.card {
            Some(SdCard::Missing | SdCard::Bad(_)) => Some(Mark::NoCard),
            Some(SdCard::Reading) => Some(Mark::Reading),
            None | Some(SdCard::Ready { .. }) => None,
        };
        let is_connected = self.condition.is_some_and(|condition| condition.is_connected);
        let programs = self.condition.map(|condition| condition.programs).unwrap_or_default();
        marks
            .add(is_locked.then_some(Mark::Locked))
            .add(card)
            .add((settings.sound == Some(false)).then_some(Mark::Silent))
            .add(is_connected.then_some(Mark::Connected))
            .add(programs.by_cable.then_some(Mark::Cable))
            .add(programs.by_module.then_some(Mark::Module))
    }

    /// The line at the top, with these marks. While nobody knows the time and the battery it has nothing else in it, and
    /// without marks either there is no line.
    pub fn status<'m>(&self, settings: &Settings, marks: &'m Marks) -> Option<Status<'m>>
    where
        'a: 'm,
    {
        let known = self.condition.map(|condition| condition.status(settings, marks));
        known.or_else(|| only(marks))
    }
}

/// One screen, as a value. The display draws it and a program reads it, so both are told the same.
#[derive(Clone, Copy)]
pub(crate) enum Seen<'a> {
    View(&'a View<'a>),
    Prompt(&'a Prompt<'a>),
    Lock(&'a Lock<'a>),
    Passcode(&'a Passcode<'a>),
    Launcher {
        title: &'a str,
        launcher: &'a Launcher<'a>,
        /// Only the parts that have a menu know how to draw it, and they come from the card.
        draw: &'a dyn Fn(&mut Canvas<'_>),
        turn: Turn,
    },
    /// A picture with words in it, which nobody could read from the picture.
    Speaking {
        view: &'a View<'a>,
        words: Label<'a>,
        passes: bool,
    },
}

/// A screen that says one thing, with what its keys do: see [`View`] for each.
pub(crate) struct Notice<'a> {
    pub title: Label<'a>,
    pub picture: Picture<'a>,
    pub heading: &'a str,
    pub body: &'a str,
    pub action: Option<Action<'a>>,
    pub back: Option<&'a str>,
    pub more: Option<&'a str>,
}

impl<'a> Notice<'a> {
    /// No key does anything on it but what it always does.
    pub fn new(title: impl Into<Label<'a>>, picture: Picture<'a>, heading: &'a str, body: &'a str) -> Self {
        Self { title: title.into(), picture, heading, body, action: None, back: None, more: None }
    }

    /// Apart, because a view is large, and whoever says something has none on the stack this way.
    #[inline(never)]
    pub fn show(&self, area: &'static str, name: &'static str, to: &mut dyn Eye) {
        let &Self { title, picture, heading, body, action, back, more } = self;
        let mut view = View::new(title, Content::Message(Message { picture, heading, body, progress: None }));
        (view.action, view.back, view.more) = (action, back, more);
        to.see(area, name, Seen::View(&view));
    }
}

/// See [`Shown::plain`]. Apart for the same reason as [`Notice::show`].
#[inline(never)]
pub(crate) fn plain(area: &'static str, name: &'static str, title: Label<'_>, content: &Content<'_>, to: &mut dyn Eye) {
    to.see(area, name, Seen::View(&View::new(title, *content)));
}

/// Whoever looks at it.
pub(crate) trait Eye {
    fn see(&mut self, area: &'static str, name: &'static str, seen: Seen<'_>);

    /// Only who looks at the picture sees this.
    fn draw_over(&mut self, _: &dyn Fn(&mut Canvas<'_>)) {}
}

/// Where a screen shows itself, with the name that programs, scripts and the pictures of the documentation know it by.
/// The name is the same in every language and never changes: "learned". What comes before it is the name of the area,
/// which the registry gives, so no screen can say the wrong one.
pub struct Shown<'a> {
    eye: &'a mut dyn Eye,
    area: &'static str,
    known: Known<'a>,
    left: Option<u8>,
}

impl<'a> Shown<'a> {
    pub(crate) fn to(eye: &'a mut dyn Eye, known: Known<'a>) -> Self {
        Self { eye, area: "", known, left: None }
    }

    pub const fn known(&self) -> Known<'a> {
        self.known
    }

    /// For what the picture says. It does not borrow this, so the words can be shown with it.
    pub const fn voice(&self) -> Voice<'a> {
        self.known.voice
    }

    /// For a [`Guest`](crate::Guest) that counts down: how much of its time is left, as its picture shows it.
    pub fn left(&self) -> Option<Progress> {
        self.left.map(Progress::Left)
    }

    pub fn view(&mut self, name: &'static str, view: &View<'_>) {
        self.eye.see(self.area, name, Seen::View(view));
    }

    /// A screen that has a title and its content, and nothing beside them.
    pub fn plain<'v>(&mut self, name: &'static str, title: impl Into<Label<'v>>, content: &Content<'v>) {
        plain(self.area, name, title.into(), content, self.eye);
    }

    pub(crate) fn notice(&mut self, name: &'static str, notice: &Notice<'_>) {
        notice.show(self.area, name, self.eye);
    }

    /// Draws over the screen that was just shown, for as long as it comes in. It is no part of what the screen says, so a
    /// program is told nothing of it, and its keys do what they do from the start.
    pub fn over(&mut self, draw: &dyn Fn(&mut Canvas<'_>)) {
        self.eye.draw_over(draw);
    }

    /// The main menu in the style of the person, who holds the device this way. A program reads it as a list, whatever
    /// it looks like, and the title is for that one.
    pub fn launcher(&mut self, name: &'static str, title: &str, launcher: &Launcher<'_>, turn: Turn) {
        let draw = &|canvas: &mut Canvas<'_>| launcher.draw(canvas);
        self.eye.see(self.area, name, Seen::Launcher { title, launcher, draw, turn });
    }

    /// A picture of its own that says something, such as the dolphin with its bubble. `passes` is for words that come and
    /// go by themselves, so that they make no other screen for a program that reads it.
    pub fn speaking(&mut self, name: &'static str, view: &View<'_>, words: Label<'_>, passes: bool) {
        self.eye.see(self.area, name, Seen::Speaking { view, words, passes });
    }

    pub fn prompt(&mut self, name: &'static str, prompt: &Prompt<'_>) {
        self.eye.see(self.area, name, Seen::Prompt(prompt));
    }

    /// How many steps were given, and which one was the last only for the eyes of the person. Only for a screen that is
    /// [`is_only_for_person`](crate::Nature::is_only_for_person).
    pub fn passcode(&mut self, name: &'static str, passcode: &Passcode<'_>) {
        self.eye.see(self.area, name, Seen::Passcode(passcode));
    }

    /// For a screen of this area. The registry gives it.
    pub fn of(&mut self, area: &'static str) -> Shown<'_> {
        Shown { eye: self.eye, area, known: self.known, left: None }
    }

    /// For a guest that came at `since`.
    pub(crate) fn of_guest(&mut self, arrival: &Arrival, since: u32, now: u32) -> Shown<'_> {
        Shown { left: arrival.percent_left(since, now), ..self.of(arrival.guest().area()) }
    }
}

/// It draws what it sees.
pub(crate) struct Painter<'c, 'f> {
    pub canvas: &'c mut Canvas<'f>,
    /// What goes on beside a screen is on it, too, without the screen having to say so.
    pub marks: Marks,
    /// A program can ask for the picture, and it is not told the steps of a passcode.
    pub is_seen_by_others: bool,
}

/// A line with nothing in it but the marks.
fn only(marks: &Marks) -> Option<Status<'_>> {
    let battery = Battery { gauge: Gauge::Hidden, ..Battery::default() };
    let marks = marks.all();
    (!marks.is_empty()).then(|| Status { marks, battery, ..Status::default() })
}

impl Painter<'_, '_> {
    fn view(&mut self, view: &View<'_>) {
        let Some(beside) = only(&self.marks) else { return view.draw(self.canvas) };
        // A screen that has a line of its own keeps what it says there, after what goes on beside it.
        let own = view.status.unwrap_or(Status { marks: &[], ..beside });
        let beside = beside.marks;
        let mut marks = [Mark::Waiting; Mark::ALL.len()];
        let all = beside.iter().chain(own.marks.iter().filter(|mark| !beside.contains(mark)));
        let count = marks.iter_mut().zip(all).map(|(place, mark)| *place = *mark).count();
        let status = Status { marks: &marks[..count], ..own };
        let has_line = !view.title.text().is_empty() && !matches!(view.content, Content::Drawing(_));
        // Where there is no title there is no line to put them in.
        if view.status.is_none() && !has_line {
            view.draw(self.canvas);
            status.draw_over(self.canvas);
        } else {
            View { status: Some(status), ..*view }.draw(self.canvas);
        }
    }
}

impl Eye for Painter<'_, '_> {
    fn see(&mut self, _: &'static str, _: &'static str, seen: Seen<'_>) {
        match seen {
            Seen::View(view) | Seen::Speaking { view, .. } => self.view(view),
            Seen::Prompt(prompt) => prompt.draw(self.canvas),
            Seen::Lock(lock) => lock.draw(self.canvas),
            Seen::Passcode(passcode) => {
                let last = passcode.last.filter(|_| !self.is_seen_by_others);
                Passcode { last, ..*passcode }.draw(self.canvas);
            }
            Seen::Launcher { title, draw, .. } => self.view(&View::new(title, Content::Drawing(draw))),
        }
    }

    fn draw_over(&mut self, draw: &dyn Fn(&mut Canvas<'_>)) {
        draw(self.canvas);
    }
}
