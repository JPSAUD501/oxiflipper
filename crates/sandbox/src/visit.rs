// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::{Cell, RefCell},
    task::{Context, Poll},
};

use oxiflipper_calls::{Answer, Asks, Did};
use oxiflipper_design::{Content, Key, Line, Signal, Touch, Turn, View};
use oxiflipper_kit::{Bytes, Language, Leaves, Rights, Typed};
use oxiflipper_ports::{Stand, WakerSlot};
use oxiflipper_ui::{
    Change, Device, End as Until, Language as Spoken, Nature, Says, Settings, Shown,
    settings::{DateOrder, Hours, Midnight},
};

use crate::{
    ask::{Asking, Drawer, Folder, Given},
    bell::Bell,
    files::Home,
    guest::Screen,
    host::World,
    typed::{Stage, Types},
    window::Window,
};

/// How long an app has to save when the person closes it, in milliseconds.
const GOODBYE: u32 = 2_000;
/// Back a second time closes an app that did not answer to the first one for this long, in milliseconds. Two quick taps
/// are two steps back in an app that is only slow.
const PATIENCE: u32 = 500;
/// How many keys wait for an app that is busy.
const KEYS: usize = 12;
/// A key only goes down when there is room for all that come up again.
const FREE: usize = Key::ALL.len();
/// How long an app waits to hear that it may not type, in milliseconds. At once it could ask again without an end.
const REFUSAL: u32 = 10;

/// The one app that is open, between the shell and [`run`](crate::run), which talks to it. Both have it at the same time:
/// the shell gives keys and shows what is there, and never waits for the app.
pub struct Visit<'w> {
    pub(crate) screen: Screen,
    window: Window,
    state: RefCell<State>,
    /// Something is there to do for the app.
    wanted: WakerSlot,
    /// Whether the light and the sound are the app's may have changed, or whether it goes on.
    changed: WakerSlot,
    /// Who has the shell. It also waits while no app is open, so it is not in here.
    shell: &'w Bell,
    drawer: &'w dyn Drawer,
    /// Whether the app has the light and the sound.
    lent: Cell<bool>,
}

struct State {
    keys: Keys,
    /// The app said its first screen.
    is_open: bool,
    /// Something of the shell is over the screen. The shell says when it comes, and shows this when it is gone.
    is_covered: bool,
    closing: Option<Closing>,
    /// Since when the app did not answer to a Back that waits for it here, or to the answer that one gave.
    back: Option<u32>,
    must_pause: bool,
    must_look: bool,
    must_read_clock: bool,
    must_look_at_card: bool,
    /// When to say that it may not type.
    refusal: Option<u32>,
    language: Language,
    turn: Turn,
    /// How the person writes the time. None is that nobody saw the screen yet.
    writes: Option<(Hours, Midnight, DateOrder)>,
    asking: Option<Asking>,
    news: News,
    /// What the app said while something was over it, and only what matters most of it: one thing is all that the shell
    /// says of a screen.
    unheard: Option<Signal>,
}

#[derive(Clone, Copy)]
enum Closing {
    /// It may save first.
    Since(u32),
    Now,
}

/// What the shell did not hear yet.
#[derive(Clone, Copy, Default)]
pub(crate) struct News {
    pub change: Option<Change>,
    /// A key of the person did it.
    pub is_answer: bool,
    /// It is the first screen of the app.
    pub is_first: bool,
    pub said: Option<Signal>,
}

struct Keys {
    all: [Option<Pressed>; KEYS],
}

#[derive(Clone, Copy)]
enum Pressed {
    Back,
    Touch {
        touch: Touch,
        is_ok: bool,
        /// It is for a game, and nothing once that is over.
        is_game: bool,
    },
}

/// What to tell the app next, or to ask the card for it.
pub(crate) enum Job {
    Leave,
    Answer(Given),
    Typed(Typed),
    Pause,
    Touch {
        touch: Touch,
        is_ok: bool,
        is_game: bool,
    },
    Back,
    Look,
    ReadClock,
    LookAtCard,
    /// The card says what is in a folder that the person looks into.
    List,
    /// It says whether a name is free.
    CheckName,
}

/// Where what an app did came from.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum From {
    Itself,
    /// The shell did not have the key of a game, so what comes of it comes by itself.
    Game,
    Key,
    /// It heard the answer to its question.
    Answer,
}

impl<'w> Visit<'w> {
    #[inline]
    pub const fn new(shell: &'w Bell, drawer: &'w dyn Drawer, language: Language, turn: Turn, rights: Rights) -> Self {
        Self {
            screen: Screen::new(),
            window: Window::new(rights, rights),
            state: RefCell::new(State {
                keys: Keys { all: [None; _] },
                is_open: false,
                is_covered: false,
                closing: None,
                back: None,
                must_pause: false,
                must_look: false,
                must_read_clock: false,
                must_look_at_card: false,
                refusal: None,
                language,
                turn,
                writes: None,
                asking: None,
                news: News { change: None, is_answer: false, is_first: false, said: None },
                unheard: None,
            }),
            wanted: WakerSlot::new(),
            changed: WakerSlot::new(),
            shell,
            drawer,
            lent: Cell::new(false),
        }
    }

    fn change<T>(&self, act: impl FnOnce(&mut State) -> T) -> T {
        let done = act(&mut self.state.borrow_mut());
        self.wanted.wake();
        self.changed.wake();
        done
    }

    /// For the [`Guest`](crate::Guest) that is in it.
    pub const fn screen(&self) -> &Screen {
        &self.screen
    }

    /// For the same one, and for whoever has the hardware for it.
    pub const fn window(&self) -> &Window {
        &self.window
    }

    /// The person closes it, or is somewhere else now. It has two seconds to save.
    pub fn close(&self, now: u32) {
        self.window.types().stop();
        self.change(|state| {
            state.closing.get_or_insert(Closing::Since(now));
        });
    }

    pub fn is_closing(&self) -> bool {
        self.state.borrow().closing.is_some()
    }

    /// Whether it has something to show.
    pub fn is_open(&self) -> bool {
        self.state.borrow().is_open
    }

    /// Somebody set the clock.
    pub fn clock_set(&self) {
        self.change(|state| state.must_read_clock = true);
    }

    /// The card was taken out, or it is another one.
    pub fn card_changed(&self) {
        self.change(|state| state.must_look_at_card = true);
    }

    /// Something of the shell is over the screen now.
    pub fn cover(&self) {
        self.window.types().stop();
        self.change(|state| {
            if !state.is_covered {
                (state.is_covered, state.must_pause) = (true, state.is_open);
            }
        });
    }

    pub(crate) fn nature(&self) -> Nature {
        let state = self.state.borrow();
        // The shell ends what has an end when it covers the screen, and this is how it says that it does.
        let end = (!state.is_covered).then_some(Until::Screen(u32::MAX));
        Nature { says: state.unheard.map_or(Says::Nothing, Says::Signal), end, ..Nature::STILL }
    }

    pub(crate) fn show(&self, to: &mut Shown<'_>, settings: &Settings) {
        let is_other = {
            let state = self.state.borrow();
            let seen = (state.language, state.turn) == (language(settings.language), settings.turn);
            let seen = seen && state.writes == Some(writes(settings));
            state.is_covered || state.unheard.is_some() || !seen
        };
        if is_other {
            self.change(|state| state.see(settings));
        }
        let state = self.state.borrow();
        match &state.asking {
            Some(asking) => asking.show(self.drawer, self.window.types(), to, state.language),
            None => {
                if !self.screen.show(&mut |view| to.view("app", view)) {
                    to.view("app", &View::new("", Content::Loading("")));
                }
            }
        }
    }

    pub(crate) fn touch(&self, touch: Touch, is_ok: bool, device: &Device<'_>) -> Change {
        let now = device.now;
        self.change(|state| {
            state.see(device.settings);
            let is_back = touch == Touch::Press(Key::Back);
            let is_late = state.back.is_some_and(|since| now.wrapping_sub(since) >= PATIENCE);
            match state.closing {
                Some(Closing::Now) => return Change::Stay,
                Some(Closing::Since(since)) if !is_back || now.wrapping_sub(since) < PATIENCE => return Change::Stay,
                Some(_) => {
                    state.closing = Some(Closing::Now);
                    return Change::Stay;
                }
                None if is_back && is_late => {
                    state.closing = Some(Closing::Now);
                    return Change::Stay;
                }
                None => {}
            }
            let State { asking, turn, .. } = state;
            if let Some(asking) = asking {
                let types = self.window.types();
                if !asking.is_waiting(types) {
                    return asking.touch(self.drawer, types, touch, is_ok, *turn, now);
                }
                if is_back {
                    asking.leave();
                    state.back.get_or_insert(now);
                }
            } else if is_back {
                // Also what a busy app sends ends with it.
                self.window.leaves(Leaves::Back);
                if state.keys.push_back() {
                    state.back.get_or_insert(now);
                }
            } else if !self.screen.is_playing() {
                self.comes_up(touch);
                state.keys.push(Pressed::Touch { touch, is_ok, is_game: false });
            }
            Change::Stay
        })
    }

    /// Whether each key goes to the app as it is pressed, and not through the shell.
    pub fn is_playing(&self) -> bool {
        self.has_screen() && self.screen.is_playing()
    }

    /// A key of a game. It says whether there was room for it.
    pub(crate) fn play(&self, touch: Touch) -> bool {
        self.comes_up(touch);
        self.change(|state| state.keys.push(Pressed::Touch { touch, is_ok: false, is_game: true }))
    }

    /// What goes on for as long as a key is down ends there, also while the app is busy.
    fn comes_up(&self, touch: Touch) {
        if let Touch::Release(_) = touch {
            self.window.key_up();
        }
    }

    pub(crate) fn take_news(&self) -> News {
        core::mem::take(&mut self.state.borrow_mut().news)
    }

    /// Whether what is on the display is the app's own, and the light and the sound with it. While it opens it is.
    fn has_screen(&self) -> bool {
        let state = self.state.borrow();
        let is_asking = state.asking.as_ref().is_some_and(|asking| asking.given.is_none());
        !state.is_covered && state.closing.is_none() && !is_asking
    }

    /// Ready when the app has to end, whatever it does. It also says when the light and the sound are the app's, as soon as
    /// that changes.
    pub(crate) fn poll_over(&self, cx: &mut Context<'_>, world: &impl World) -> Poll<()> {
        self.changed.register(cx.waker());
        self.lend(world);
        let closing = self.state.borrow().closing;
        match closing {
            None => Poll::Pending,
            Some(Closing::Now) => Poll::Ready(()),
            Some(Closing::Since(since)) => world.poll_until(cx, since.wrapping_add(GOODBYE)),
        }
    }

    /// What an app sends goes on only while the person sees what does it.
    pub(crate) fn lend(&self, world: &impl World) {
        let is_on = self.has_screen();
        if self.lent.replace(is_on) != is_on {
            world.lend(is_on);
            if !is_on {
                self.window.leaves(Leaves::Panel);
            }
        }
    }

    pub(crate) fn seen(&self) -> (Language, Turn) {
        let state = self.state.borrow();
        (state.language, state.turn)
    }

    pub(crate) fn poll_next(&self, cx: &Context<'_>) -> Poll<Job> {
        self.wanted.register(cx.waker());
        self.next().map_or(Poll::Pending, Poll::Ready)
    }

    /// What comes first: the end, then what the person waits for, and then what is only news to the app.
    fn next(&self) -> Option<Job> {
        let state = &mut *self.state.borrow_mut();
        if state.closing.is_some() {
            return Some(Job::Leave);
        }
        if let Some(given) = state.asking.as_ref().and_then(|asking| asking.given) {
            return Some(Job::Answer(given));
        }
        if let Some(typed) = self.window.types().take_typed()
            && state.asking.as_ref().is_some_and(Asking::types)
        {
            return Some(Job::Typed(typed));
        }
        if core::mem::take(&mut state.must_pause) {
            return Some(Job::Pause);
        }
        while let Some(pressed) = state.keys.pop() {
            match pressed {
                Pressed::Back => return Some(Job::Back),
                Pressed::Touch { touch, is_ok, is_game } if is_game == self.screen.is_playing() => {
                    return Some(Job::Touch { touch, is_ok, is_game });
                }
                Pressed::Touch { .. } => {}
            }
        }
        if core::mem::take(&mut state.must_look) {
            return Some(Job::Look);
        }
        if core::mem::take(&mut state.must_read_clock) {
            return Some(Job::ReadClock);
        }
        if core::mem::take(&mut state.must_look_at_card) {
            return Some(Job::LookAtCard);
        }
        let asking = state.asking.as_mut()?;
        if asking.has_files() && self.drawer.inside().is_some_and(|folder| folder.wants_more()) {
            return Some(Job::List);
        }
        asking.has_name().then_some(Job::CheckName)
    }

    /// What the app did. Of several files so many are `left` that it hears of next, and the last one is the one that
    /// counts, so nobody has to see a screen for each.
    pub(crate) fn hear(&self, did: Did<'_>, from: From, left: u16, world: &impl World) -> Heard {
        if left > 0 && !did.has_closed() {
            return Heard { is_felt: did == Did::Felt, ..Heard::default() };
        }
        let state = &mut *self.state.borrow_mut();
        let is_first = !core::mem::replace(&mut state.is_open, true);
        let mut is_corrected = false;
        if from == From::Answer {
            state.back = None;
            is_corrected = match (did, &mut state.asking) {
                (Did::Refused(why), Some(asking)) => asking.refuse(why),
                _ => false,
            };
            if !is_corrected {
                state.asking = None;
            }
        }
        let opens = matches!(did, Did::Open { .. });
        let mut heard = Heard { is_closed: did.has_closed(), is_felt: false, opens };
        let is_asking = state.asking.is_some();
        let change = match did {
            Did::Closed | Did::Open { .. } => Change::Stay,
            Did::Says(signal) if state.is_covered => {
                let before = state.unheard.filter(|before| weight(*before) > weight(signal));
                state.unheard = before.or(Some(signal));
                Change::Opened
            }
            Did::Says(signal) => {
                let before = state.news.said.filter(|before| weight(*before) > weight(signal));
                state.news.said = before.or(Some(signal));
                Change::Stay
            }
            Did::Ask(wish) => {
                let types = self.window.types();
                let is_let = match wish.kind {
                    Asks::Type(through) => {
                        let count = wish.numbers[2].cast_unsigned();
                        !state.is_covered && types.wants(Types { through, count, takes_over: false })
                    }
                    _ => true,
                };
                if !is_let || !matches!(wish.kind, Asks::Type(_)) {
                    types.stop();
                }
                state.asking = is_let.then(|| Asking::new(&wish, self.drawer, &world.clock()));
                state.refusal = (!is_let).then(|| world.time().wrapping_add(REFUSAL));
                if is_let { Change::Opened } else { Change::Returned }
            }
            Did::Refused(_) if is_corrected => Change::Corrected,
            // The person sees the question.
            _ if is_asking => Change::Stay,
            Did::Felt => {
                heard.is_felt = !state.is_covered;
                Change::Moved
            }
            Did::Stay => Change::Stay,
            Did::Progress => Change::Progress,
            Did::Moved => Change::Moved,
            Did::Keys => Change::Keys,
            Did::Opened => Change::Opened,
            Did::Returned | Did::Refused(_) => Change::Returned,
        };
        if !state.asking.as_ref().is_some_and(Asking::has_files) {
            self.drawer.close();
        }
        let change = match (from, change) {
            _ if heard.is_closed => Change::Stay,
            _ if is_first => Change::Opened,
            // The question is gone, whatever the app says.
            (From::Answer, Change::Stay | Change::Progress | Change::Moved) => Change::Returned,
            (_, change) => change,
        };
        if matches!(change, Change::Opened | Change::Returned) {
            // They were for the screen before. Back is for what the person wants to leave, however many screens that is.
            state.keys.keep_backs();
        }
        state.news.add(change, matches!(from, From::Key | From::Answer), is_first);
        self.shell.ring();
        self.changed.wake();
        heard
    }

    pub(crate) fn answered_back(&self) {
        self.state.borrow_mut().back = None;
    }

    /// Something of the app itself goes on, for a person who only looks at it.
    pub(crate) fn go_on(&self) {
        self.state.borrow_mut().news.add(Change::Progress, false, false);
        self.shell.ring();
    }

    /// What is typed for the app went on, or cannot.
    pub(crate) fn types_on(&self) {
        let is_other = matches!(self.window.types().stage(), Stage::Cannot(_));
        let change = if is_other { Change::Opened } else { Change::Progress };
        self.state.borrow_mut().news.add(change, false, false);
        self.shell.ring();
    }

    /// When the app hears that it may not type.
    pub(crate) fn refusal(&self) -> Option<u32> {
        self.state.borrow().refusal
    }

    pub(crate) fn take_refusal(&self) {
        self.state.borrow_mut().refusal = None;
    }

    /// What was typed.
    pub(crate) fn text(&self) -> Line {
        Line::of(self.state.borrow().asking.as_ref().map_or("", Asking::text))
    }

    /// The same as the app hears of it, with a place for what it is in bytes.
    pub(crate) fn answer<'t>(&self, text: &'t str, bytes: &'t mut Bytes) -> Answer<'t> {
        self.state.borrow().asking.as_ref().map_or(Answer::Nothing, |asking| asking.answer(text, bytes))
    }

    /// None is that no question for a file is there any more.
    pub(crate) fn folder<T>(&self, act: impl FnOnce(&mut Folder) -> T) -> Option<T> {
        self.drawer.inside().map(|mut folder| act(&mut folder))
    }

    /// Reads what is in the folder that the person looks into.
    pub(crate) fn look_into_folder(&self, home: &Home<'_>, here: Stand<'_>) {
        let Some(path) = self.folder(Folder::begin) else { return };
        let end = home.look(here, path.as_str(), &mut |entry| self.folder(|folder| folder.take(entry)) == Some(true));
        if self.folder(|folder| folder.finish(end)) == Some(true) {
            self.answers(Change::Moved);
        }
    }

    /// Asks the card for the name that was typed, and as long as they are taken for others like it, unless the person went
    /// back meanwhile.
    pub(crate) fn look_for_name(&self, home: &Home<'_>, here: Stand<'_>) {
        let asking = |act: &mut dyn FnMut(&mut Asking)| _ = self.state.borrow_mut().asking.as_mut().map(act);
        let (mut name, mut is_other) = (None, false);
        asking(&mut |asking| name = asking.new_name());
        let Some(name) = name else { return };
        let mut other = name.other(&|file| {
            let mut is_asked = false;
            asking(&mut |asking| is_asked = asking.has_name());
            is_asked && home.has(here, file)
        });
        asking(&mut |asking| is_other = asking.is_named(other.take()));
        if is_other {
            self.answers(Change::Corrected);
        }
    }

    /// The person has an answer from the card.
    fn answers(&self, change: Change) {
        self.state.borrow_mut().news.add(change, true, false);
        self.shell.ring();
    }
}

#[derive(Default)]
pub(crate) struct Heard {
    pub is_closed: bool,
    /// The person is to feel it.
    pub is_felt: bool,
    /// It wants something to be opened after it.
    pub opens: bool,
}

impl State {
    /// The person sees the screen, or was there with a key.
    fn see(&mut self, settings: &Settings) {
        (self.is_covered, self.unheard) = (false, None);
        let seen = (language(settings.language), settings.turn);
        self.must_look |= (self.language, self.turn) != seen;
        (self.language, self.turn) = seen;
        let writes = writes(settings);
        self.must_read_clock |= self.writes.replace(writes).is_some_and(|before| before != writes);
    }
}

impl News {
    /// Two that come before the shell looks are one: the larger one.
    fn add(&mut self, change: Change, is_answer: bool, is_first: bool) {
        let size = |change: Change| match change {
            Change::Stay | Change::Heard(_) => 0,
            Change::Progress => 1,
            Change::Moved | Change::Sent => 2,
            Change::Corrected => 3,
            Change::Keys => 4,
            Change::Returned => 5,
            Change::Opened => 6,
        };
        self.is_first |= is_first;
        if size(change) > self.change.map_or(0, size) {
            (self.change, self.is_answer) = (Some(change), is_answer);
        }
    }
}

impl Keys {
    fn push(&mut self, pressed: Pressed) -> bool {
        let is_down = !matches!(pressed, Pressed::Touch { touch: Touch::Release(_), .. });
        let free = self.all.iter().filter(|place| place.is_none()).count();
        let has_room = if is_down { free > FREE } else { free > 0 };
        if has_room && let Some(place) = self.all.iter_mut().find(|place| place.is_none()) {
            *place = Some(pressed);
        }
        has_room
    }

    /// Back takes the place of the oldest key that went down when there is no room, because what that was for is what the
    /// person leaves. It has none only among as many others like it.
    fn push_back(&mut self) -> bool {
        if self.push(Pressed::Back) {
            return true;
        }
        let is_down =
            |pressed: &Pressed| matches!(pressed, Pressed::Touch { touch, .. } if !matches!(touch, Touch::Release(_)));
        let Some(at) = self.all.iter().position(|place| place.as_ref().is_some_and(is_down)) else { return false };
        self.all[at..].rotate_left(1);
        self.all[KEYS - 1] = None;
        let end = self.all.iter().position(Option::is_none).unwrap_or(KEYS - 1);
        self.all[end] = Some(Pressed::Back);
        true
    }

    fn pop(&mut self) -> Option<Pressed> {
        let first = self.all[0].take();
        self.all.rotate_left(1);
        first
    }

    fn keep_backs(&mut self) {
        let count = self.all.iter().flatten().filter(|pressed| matches!(pressed, Pressed::Back)).count();
        self.all = [None; _];
        self.all[..count].fill(Some(Pressed::Back));
    }
}

fn writes(settings: &Settings) -> (Hours, Midnight, DateOrder) {
    (settings.clock.hours, settings.clock.midnight, settings.clock.date)
}

fn language(spoken: Spoken) -> Language {
    match spoken {
        Spoken::English => Language::English,
        Spoken::Portuguese => Language::Portuguese,
    }
}

/// Which of two signals a person needs more.
fn weight(signal: Signal) -> u8 {
    match signal {
        Signal::Working | Signal::Waiting | Signal::Sending | Signal::ByteOut | Signal::ByteIn | Signal::ByteBroken => {
            0
        }
        Signal::DoneInLight => 1,
        Signal::DoneQuietly => 2,
        Signal::Done => 3,
        Signal::Failed => 4,
        Signal::Attention => 5,
        Signal::Alarm => 6,
    }
}
