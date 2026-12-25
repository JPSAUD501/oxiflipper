// SPDX-License-Identifier: GPL-3.0-only

//! What is the same on every screen: what Back does when it is held, the quick panel, the lock, the signals, and which
//! touches count. A screen cannot forget any of it, because it does not do it: it says what it is like, in a
//! [`Nature`], and only gets the touches that are meant for it. What each rule is for is in docs/design/shell.md.

use oxiflipper_design::{
    Action, Begins, Canvas, Color, Content, Detail, Frame, Icon, Key, Line, List, Meaning, Moment, NamesRead, Needs,
    Pattern, Row, Signal, Status, Takes, Touch, Turn, View, step,
    system::{self, ASKING, CLOSING, COMMAND, START},
};

use crate::{
    fingers::{Fingers, Later},
    guards::{ASKED, SETTLE},
    language::Language,
    lock::{self, Code, Locked},
};

/// The mark of a held action goes away and comes back this often after a tap, in milliseconds.
const BLINK: u32 = 160;
/// How long the light of the display stays on after the last key, in milliseconds.
const LIT: u32 = 30_000;
/// How long the lock waits before it calls the person again for the same, in milliseconds.
const ALONE: u32 = 5 * 60_000;
/// How often the picture is drawn again while no key changes it, in milliseconds. A hold fills in steps this long.
const PAUSE: u32 = 80;

/// What the shell runs: the screens, and what they are about.
pub trait App {
    /// What the screen that is on is like. It is asked again whenever something changes.
    fn nature(&self) -> Nature;

    fn draw(&self, canvas: &mut Canvas<'_>, settings: &Settings);

    /// `is_ok` is whether the touch does what the picture says OK does. A held Back never gets here.
    fn touch(&mut self, touch: Touch, is_ok: bool, settings: &mut Settings, now: u32) -> Change;

    /// The time of this screen is over.
    fn end(&mut self) -> Change;

    /// The person stops the work, or says no to the question. What was found so far stays on the screen. When there is
    /// nothing to keep, it goes one step back.
    fn stop(&mut self) -> Change;

    /// To the first screen, where nothing goes on.
    fn home(&mut self);
}

/// What the shell needs to know about a screen.
#[derive(Clone, Copy)]
pub struct Nature {
    pub says: Says,
    /// When it goes on by itself, if it does. Work that goes on when something happens has none.
    pub end: Option<End>,
    /// It is work that will be over, however long it takes, so the light of the display stays on for who waits for it.
    /// To listen, or to use a badge, has no end.
    pub is_awaited: bool,
}

/// What a screen says to who is not looking.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Says {
    Nothing,
    /// While it is [`Signal::Working`] or [`Signal::Sending`] the screen is at work, and Back stops it before it
    /// leaves. Sending only begins with an [`Action::sends`] that the person did, and what sends once and is done with
    /// it is a [`Change::Sent`] instead.
    Signal(Signal),
    /// It sends for as long as OK stays down, as a gate does. It ends with [`Touch::Release`] or, when something else
    /// took the key, with [`App::stop`].
    SendingWhileHeld,
    /// Something that breaks when it stops halfway: the firmware is being written. No key does anything until it is
    /// over, neither the panel nor the lock comes over it, and [`Shell::happened`] takes nothing. Only
    /// [`Shell::went_on`] and [`App::end`] get past it. Its screen says not to turn the device off. It does not begin
    /// while [`Shell::is_stopping`].
    Critical,
    /// It asks for something that only the person can allow. No key from before answers it, and Back is no. A yes opens
    /// a screen that says so, because nothing else tells it from a no, and from a question that was taken back in time.
    Asking,
}

/// In milliseconds.
#[derive(Clone, Copy)]
pub enum End {
    /// Another picture comes, this long after the screen opened or this last happened on it, whatever the person does
    /// there. It does not come while a key is down, unless the screen is at work.
    Screen(u32),
    /// Only the mark of the last key goes, this long after the last [`Change`], when no key is down. The keys may
    /// change with it: see [`Change::Keys`].
    Mark(u32),
}

/// What a touch, the time or an event did.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Nothing, or something that does not start the [`Moment`] again, such as a page that scrolled, or a number that
    /// is only news. It is wrong from an event when what OK acts on changed: a hold on its way would go on to the other
    /// thing.
    Stay,
    /// The same work got closer to its end: more of a card was read. Whatever moves on the picture goes on as well, and
    /// the display stays lit. So does a hold, when the picture says that it is for the same: as with [`Change::Stay`],
    /// what OK acts on has to be the same. This also goes for [`Change::Heard`].
    Progress,
    /// Another thing is selected, or was used, on the same screen. What was being sent is over.
    Moved,
    /// The same, and it gave one command, as a key of a remote does: see [`Shell::command`].
    Sent,
    /// The keys do something else now, on the same screen. The one that is down has to be pressed again.
    Keys,
    /// What the person is about to accept is not what they gave, on the same screen: a name got a number because
    /// another thing has it. No key counts until there was time to see it, so the second half of a double tap accepts
    /// nothing.
    Corrected,
    /// Something came while the work goes on, on the same screen: a radio heard a remote. This is said once, over what
    /// the work says, and the [`Moment`] goes on.
    Heard(Signal),
    /// A new screen. What was being sent on the one before is over.
    Opened,
    /// A screen from before.
    Returned,
}

impl Change {
    /// The person is told of a new screen, and not of one more step on the one they saw.
    const fn is_new(self) -> bool {
        matches!(self, Self::Opened | Self::Returned | Self::Keys)
    }
}

pub struct Settings {
    pub language: Language,
    pub turn: Turn,
    /// The way it was last used sideways, to go back to from portrait. It is saved with the others, so that a restart
    /// in portrait does not forget the hand.
    pub sideways: Turn,
    /// `None` on a device that makes none.
    pub sound: Option<bool>,
    pub code: Option<Code>,
    /// It locks by itself after this long without a key, in milliseconds.
    pub lock_after: Option<u32>,
}

impl Settings {
    /// Holds the picture in the next way of all there are, or with Left in the one before.
    pub fn turn_with(&mut self, key: Key) {
        let step = if key == Key::Left { Turn::ALL.len() - 1 } else { 1 };
        self.turn = Turn::ALL[(self.turn as usize + step) % Turn::ALL.len()];
    }
}

/// What the device knows about itself.
#[derive(Clone)]
pub struct Condition {
    pub time: Line,
    /// From 0 to 100.
    pub battery: u8,
    pub charging: bool,
}

/// In the order of what [`Shell::meanings`] gives.
const KEYS: [Key; 6] = [Key::Up, Key::Down, Key::Left, Key::Right, Key::Ok, Key::Back];

/// What the lock calls the person for, from less to more.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Call {
    Nothing,
    News,
    Answer,
}

#[derive(Clone, Copy)]
enum Quick {
    Lock,
    Turn,
    Sound,
    Off,
    Home,
}

/// What the device shows by itself, over everything.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Scene {
    /// It has just started. Any key goes on from there.
    Start,
    /// The person turned it off. Nothing comes back from this.
    Off,
}

pub struct Shell<A> {
    app: A,
    pub settings: Settings,
    pub condition: Option<Condition>,
    /// The quick panel can turn the device off. Whoever says so does it when [`Shell::is_off`] is true.
    pub can_turn_off: bool,
    /// Since when it is there.
    scene: Option<(Scene, u32)>,
    fingers: Fingers,
    now: u32,
    /// When the last change was.
    changed: u32,
    /// When the screen opened, or last went on by itself.
    began: u32,
    /// When a key was last used, or something still went on.
    used: u32,
    /// The same for the light of the display. Work without an end does not keep it, and what comes while it goes on, or
    /// opens a screen by itself, lights it again.
    lit: Option<u32>,
    /// When a person only tapped OK on what takes a held key.
    tapped: Option<u32>,
    /// When the names on the picture became others.
    named: u32,
    /// The person started what is being sent, and nothing ended it.
    allowed: Option<Says>,
    /// The last touch gave a command that nobody took yet.
    is_command: bool,
    /// Something that came by itself already put the automatic lock off since then.
    is_delayed: bool,
    panel: Option<usize>,
    locked: Option<Locked>,
    /// What the screen says, and since when.
    saying: Option<(Pattern, u32)>,
    /// What is said once over it.
    once: Option<(Pattern, u32)>,
    /// What has just begun to be said.
    started: Option<Pattern>,
    /// Something came by itself, and no key was used since on the screen that shows it.
    is_unseen: bool,
    /// What the lock called the person for, and when.
    called: (Call, u32),
    /// What the last OK that sent was for, until the person or something else goes on from there.
    sent: Option<Meaning>,
    /// The long names that the person read to the end. They go by again after the panel or the lock.
    names_read: NamesRead,
    /// The picture that the person sees, and when it was drawn.
    shown: Option<Frame>,
    drawn: u32,
    /// The [`Shell::marks`] on it.
    marked: ([bool; 6], Option<Key>),
    /// Something changed since then.
    is_stale: bool,
    /// The display does not have it yet.
    is_new: bool,
}

impl<A: App> Shell<A> {
    pub fn new(app: A, settings: Settings) -> Self {
        let mut shell = Self {
            app,
            settings,
            condition: None,
            can_turn_off: false,
            scene: None,
            fingers: Fingers::new(),
            now: 0,
            changed: 0,
            began: 0,
            used: 0,
            lit: Some(0),
            tapped: None,
            named: 0,
            allowed: None,
            is_command: false,
            is_delayed: false,
            panel: None,
            locked: None,
            saying: None,
            once: None,
            started: None,
            is_unseen: false,
            called: (Call::Nothing, 0),
            sent: None,
            names_read: NamesRead::NONE,
            shown: None,
            drawn: 0,
            marked: ([false; 6], None),
            is_stale: true,
            is_new: false,
        };
        shell.follow(Change::Opened);
        shell
    }

    /// The device was off, or an update restarted it. Its first screen comes when the picture of the start is over, and
    /// under a passcode it is still locked: turning it off and on again opens nothing.
    pub fn start_up(&mut self, now: u32) {
        (self.now, self.used, self.lit) = (now, now, Some(now));
        self.is_unseen = true;
        self.panel = None;
        if self.settings.code.is_some() {
            self.cover();
        }
        self.scene = Some((Scene::Start, now));
        self.is_stale = true;
    }

    /// Whether there is nothing left to show, so that the power can go.
    pub fn is_off(&self) -> bool {
        self.scene.is_some_and(|(scene, since)| scene == Scene::Off && self.now.wrapping_sub(since) >= CLOSING)
    }

    /// Whether this key, as the person sees it, is not for the screen that is there.
    fn is_for_no_screen(&mut self, key: Key) -> bool {
        match self.scene {
            Some((Scene::Start, _)) => {
                self.end_start();
                // The person did it, so their next key is for what came. It only sends nothing yet: they may have
                // tapped twice.
                if !self.is_covered() && self.app.nature().says != Says::Asking {
                    self.fingers.guards.listen();
                    self.keep_from_a_second_tap(key, SETTLE);
                }
                // Nobody presses Back to look at the lock.
                return key != Key::Back || !self.is_covered();
            }
            Some((Scene::Off, _)) => {}
            None => return !self.is_covered() && self.app.nature().says == Says::Critical,
        }
        true
    }

    fn end_start(&mut self) {
        self.scene = None;
        if self.is_covered() {
            self.is_stale = true;
        } else {
            self.uncover();
        }
    }

    /// A key goes down. It is named as it is on the device, in landscape.
    pub fn down(&mut self, key: Key, now: u32) {
        (self.now, self.is_command) = (now, false);
        let meant = self.fingers.touch(key, self.settings.turn, now);
        if matches!(key, Key::Ok | Key::Back) {
            // The person does not wait for what is left of the keys before.
            self.fingers.forget();
        } else if self.is_under_ok() || self.fingers.has_more() {
            // As with any tap that does not count, the next one waits.
            if self.shown.as_ref().is_some_and(|shown| shown.commits(meant)) {
                self.fingers.guards.wait(meant, SETTLE, now);
            }
            self.light_with(meant);
            return self.fingers.keep(key, self.meanings()[meant as usize]);
        }
        self.press(key, meant);
    }

    fn press(&mut self, key: Key, meant: Key) {
        let now = self.now;
        let is_way_out = self.fingers.keys.touch(meant);
        if self.is_for_no_screen(meant) {
            self.lit = Some(now);
            return;
        }
        // A hold is for the picture that is there as it begins.
        self.look();
        // Whatever it is on, the person is back.
        self.is_delayed = false;
        self.is_unseen &= self.is_covered();
        self.saying = self.saying.filter(|(pattern, _)| *pattern != Signal::Attention.pattern());
        let is_dark = !self.is_lit();
        self.light_with(meant);
        let meaning = |shown: &Option<Frame>| shown.as_ref().and_then(|shown| shown.meaning(meant));
        let before = meaning(&self.shown);
        if is_dark && self.is_lit() {
            self.fingers.guards.wake(now);
        }
        if is_dark && self.only_lights(meant) {
            return;
        }
        let commits = self.shown.as_ref().is_some_and(|shown| shown.commits(meant));
        if is_way_out && (commits || before.is_some_and(|before| before.sends)) {
            self.fingers.guards.wait(meant, SETTLE, now);
        }
        let begins = match self.fingers.guards.begin(meant, before, commits, now) {
            // However the work came, to stop it is always safe, and what comes after it may not be.
            Some(Begins::OnlyHeld) if !self.is_covered() && self.app.nature().is_at_work() => Some(Begins::Pressed),
            begins => begins,
        };
        let touch = begins.and_then(|begins| self.fingers.keys.down(key, self.settings.turn, begins, now));
        self.take(touch);
        self.end_with_the_key();
        // This key was pressed after the one that it ended, for what that one brings. A hold is not: the person has to
        // see what it does before the key goes down.
        if touch.is_some() {
            self.refresh();
            if meant == Key::Ok
                && meaning(&self.shown).is_some_and(|after| after.takes == Takes::Hold && Some(after) != before)
            {
                self.fingers.keys.let_go();
            }
        }
    }

    /// Whether an arrow may only be touched by the thumb on OK. Only Back ends what a held OK sends, and only Back is
    /// the way out of what it is about to do. What it does as it comes up is another matter: there every key is the way
    /// out.
    fn is_under_ok(&self) -> bool {
        self.fingers.is_ok_on_its_way() || self.fingers.is_down(Key::Ok) && self.is_sending()
    }

    /// Whether OK sends for as long as it is down, or will as soon as that is no tap.
    fn is_sending(&self) -> bool {
        self.fingers.guards.is_resting() || !self.is_covered() && self.app.nature().says == Says::SendingWhileHeld
    }

    /// Who only wants to see what goes on does not end it. Back does, at once: it is there to stop things. What cannot
    /// be taken back waits, too: see [`Guards::wake`].
    fn only_lights(&self, key: Key) -> bool {
        let nature = self.app.nature();
        let sends = || self.shown.as_ref().and_then(|shown| shown.meaning(key)).is_some_and(|meaning| meaning.sends);
        !self.is_covered()
            && match key {
                Key::Back => false,
                Key::Ok => nature.is_at_work() && !sends(),
                _ => nature.goes_on(),
            }
    }

    /// In a pocket keys go down by themselves, so a locked device only lights with Back, and for the rest of the
    /// passcode.
    fn light_with(&mut self, key: Key) {
        if key == Key::Back || self.locked.as_ref().is_none_or(Locked::is_asking) {
            self.lit = Some(self.now);
            self.called = (Call::Nothing, self.now);
        }
    }

    /// A key that stays down is no tap, so what it does on the picture that came begins now.
    fn begin_after_a_rest(&mut self) {
        if !self.fingers.guards.has_rested(self.now) {
            return;
        }
        self.look();
        if self.shown.as_ref().is_some_and(|shown| self.is_as_it_began(shown, Key::Ok)) {
            let touch = self.fingers.keys.down(Key::Ok, self.settings.turn, Begins::Held, self.now);
            self.take(touch);
        }
    }

    pub fn up(&mut self, key: Key, now: u32) {
        (self.now, self.used, self.is_command) = (now, now, false);
        let is_dark = !self.is_lit();
        self.light_with(key);
        if is_dark && self.is_lit() {
            self.fingers.guards.wake(now);
        }
        if key != Key::Ok && self.fingers.is_down(Key::Ok) && self.is_sending() {
            // What comes up while OK sends was only touched.
            self.fingers.forget();
        }
        let touch = self.fingers.lift(key, now);
        self.take(touch);
        self.end_with_the_key();
    }

    /// The next of the keys that went down before OK was up. After a tap it counts on what OK brought, unless it would
    /// do something there that the person did not see. What cannot be taken back needs a press of its own.
    fn go_on_with_the_thumb(&mut self) {
        let Some(Later { key, meaning, is_up }) = self.fingers.next() else { return };
        self.refresh();
        let meant = self.settings.turn.key(key);
        if self.meanings()[meant as usize].is_none_or(|means| Some(means) == meaning && !means.commits) {
            self.press(key, meant);
            if is_up {
                // An arrow that is up says nothing more.
                self.fingers.keys.up(key);
            }
        }
    }

    /// The screen did not hear that the key is up when something came in between.
    fn end_with_the_key(&mut self) {
        if !self.fingers.is_down(Key::Ok) && self.app.nature().says == Says::SendingWhileHeld {
            let change = self.app.stop();
            self.follow(change);
        }
    }

    /// Call it a hundred times a second, with a clock that may go round.
    pub fn tick(&mut self, now: u32) {
        (self.now, self.is_command) = (now, false);
        let touch = self.fingers.keys.tick(now);
        self.take(touch);
        match touch {
            // Now it is no tap any more.
            Some(Touch::Hold(Key::Ok)) => self.fingers.forget(),
            Some(_) => {}
            None => self.go_on_with_the_thumb(),
        }
        self.begin_after_a_rest();
        match self.scene {
            Some((Scene::Start, since)) if now.wrapping_sub(since) >= START => self.end_start(),
            Some(_) => (self.used, self.lit) = (now, Some(now)),
            None => {}
        }
        if !self.is_covered() {
            self.go_on();
        }
        self.fingers.guards.tick(now);
        let nature = self.app.nature();
        let (is_used, is_at_work) =
            (touch.is_some() || self.fingers.keys.is_down(), !self.is_covered() && nature.is_at_work());
        // What goes on keeps the device open. The light is for a person who waits for the end of it.
        if is_used || is_at_work {
            self.used = now;
        }
        if (is_used || is_at_work && nature.is_awaited) && self.locked.is_none() {
            self.lit = Some(now);
        }
        // The clock goes round, and the light does not come back with it.
        self.lit = self.lit.filter(|_| self.is_lit());
        let is_late = self.settings.lock_after.is_some_and(|after| now.wrapping_sub(self.used) >= after);
        if let Some(locked) = &mut self.locked {
            locked.tick(now);
        } else if is_late {
            self.lock_by_itself();
        }
    }

    /// The picture, when there is another one for the display.
    pub fn picture(&mut self) -> Option<&Frame> {
        // A locked device has little to say, until somebody gives the passcode.
        let is_idle = self.scene.is_none()
            && !self.fingers.keys.is_down()
            && self.locked.as_ref().is_some_and(|lock| !lock.is_asking());
        let pause = if is_idle { 10 * PAUSE } else { PAUSE };
        self.is_stale |= self.now.wrapping_sub(self.drawn) >= pause || self.marks() != self.marked;
        self.look();
        self.shown.as_ref().filter(|_| core::mem::take(&mut self.is_new))
    }

    /// Whether Back is down where it stops the work, so that it is over as soon as the key is up, or was held. The work
    /// does not get to its next screen in between, and least of all to what is [`Says::Critical`]. When an event brings
    /// that, whoever has it asks here first.
    pub fn is_stopping(&self) -> bool {
        let nature = self.app.nature();
        !self.is_covered()
            && nature.says != Says::Critical
            && nature.goes_on()
            && self.fingers.guards.is_down(Key::Back)
    }

    /// What it runs. Only [`Shell::happened`] changes it from outside.
    pub fn app(&self) -> &A {
        &self.app
    }

    /// The color of the light right now.
    pub fn light(&self) -> Option<Color> {
        let once = self.once.map(|(pattern, since)| (pattern, self.now.wrapping_sub(since)));
        if let Some((pattern, age)) = once.filter(|(pattern, age)| *age < pattern.length()) {
            return pattern.is_lit(age).then_some(pattern.color);
        }
        let is_lit = |(pattern, since): &(Pattern, u32)| pattern.is_lit(self.now.wrapping_sub(*since));
        // It never says that something is sent when nothing may be.
        let is_over = |(pattern, _): &(Pattern, u32)| self.is_stopping() && *pattern == Signal::Sending.pattern();
        self.saying.filter(|saying| is_lit(saying) && !is_over(saying)).map(|(pattern, _)| pattern.color)
    }

    /// Whether the light of the display is on. A key lights it and does what it says, because the picture is there
    /// without the light too. What an [`Action::commits`] does waits until there was time to see it. While something
    /// goes on, an arrow only lights it, and so does OK unless it sends.
    pub fn is_lit(&self) -> bool {
        self.lit.is_some_and(|since| self.now.wrapping_sub(since) < LIT)
    }

    /// What to vibrate and to play, once, as it begins. There is nothing in silent mode.
    pub fn started(&mut self) -> Option<Pattern> {
        self.started.take().filter(|_| self.settings.sound != Some(false))
    }

    /// Whether anything may be sent right now, to a radio, a reader or a computer. It is the only thing that whoever
    /// sends goes by. What a screen says is not enough: a touch of the person has to start it, and it is over as soon
    /// as anything covers that screen, anything but [`Change::Progress`] happens to it, or the key that it needs is up.
    /// Back takes it away as it goes down: who sees the wrong thing being typed does not wait for the key to come up.
    pub fn may_send(&self) -> bool {
        let says = self.app.nature().says;
        let has_key = self.fingers.is_down(Key::Ok) || says != Says::SendingWhileHeld;
        self.allowed == Some(says) && !self.is_covered() && !self.is_stopping() && has_key
    }

    /// Whether to send one command now, for one touch of a remote. The app knows which. Ask after every key and every
    /// tick, because the next one takes it back, and so does an event. Only an [`Action::sends`] gives one, or a key
    /// whose arrow on the picture does the same. What is sent while OK is down begins with one as well, and that one
    /// goes out whole: a gate does not hear half of a code, however short the tap was. More of it goes for as long as
    /// [`Shell::may_send`] says so.
    pub fn command(&mut self) -> bool {
        core::mem::take(&mut self.is_command)
    }

    pub fn is_locked(&self) -> bool {
        self.locked.is_some()
    }

    fn is_covered(&self) -> bool {
        self.panel.is_some() || self.locked.is_some() || self.scene.is_some()
    }

    /// Whatever was going on stops first. The person finds the screen as it was then.
    pub fn lock(&mut self) {
        self.lock_with(false);
    }

    /// Nobody was there. A question is not answered by that: it waits, and so does what wants the person back.
    fn lock_by_itself(&mut self) {
        self.lock_with(self.app.nature().says == Says::Asking);
    }

    /// `is_waiting` is whether the person may not have seen what is there.
    fn lock_with(&mut self, is_waiting: bool) {
        // What it knows stays: how many wrong passcodes there were, and since when none is taken.
        if self.is_locked() || self.scene.is_some() || self.app.nature().says == Says::Critical {
            return;
        }
        // It came behind the panel, where nothing said so.
        let is_news = self.is_unseen && self.panel.is_some();
        self.is_unseen |= is_waiting;
        self.quiet();
        self.cover();
        if is_news {
            self.call_back();
        }
    }

    fn cover(&mut self) {
        self.is_command = false;
        self.panel = None;
        self.fingers.forget();
        self.locked = Some(Locked::default());
        self.is_stale = true;
    }

    /// Something happened that no key did: a radio heard something, a computer asks to log in. Behind the panel or the
    /// lock it waits for the person, and no work starts there. The lock says that something waits, and not what.
    ///
    /// It says whether it took the event. It takes none during [`Says::Critical`], because the screen of that work is
    /// all that keeps the person from stopping it, and none while [`Shell::is_stopping`]: that key is for what is
    /// there, and what comes over it would take it away. Whoever has the event keeps it for later, or lets it go when
    /// it is old by then, such as a login.
    #[must_use = "the event may still be there to give again"]
    pub fn happened(&mut self, event: impl FnOnce(&mut A) -> Change) -> bool {
        let is_free = self.app.nature().says != Says::Critical && !self.is_stopping();
        if is_free {
            self.went_on(event);
        }
        is_free
    }

    /// The same, for the work that is on the screen itself, and for nothing else: how far it is, and that it failed.
    pub fn went_on(&mut self, event: impl FnOnce(&mut A) -> Change) {
        self.is_command = false;
        if !self.is_covered() {
            let change = self.change_by_itself(event);
            if change == Change::Opened {
                // Not even Back was meant for a screen that nobody saw.
                self.settle();
            }
            if matches!(change, Change::Opened | Change::Progress | Change::Heard(_)) {
                self.lit = Some(self.now);
            }
            // The person has the time to see it, but what comes again and again does not keep the device open.
            if change != Change::Stay && !self.is_delayed {
                (self.is_delayed, self.used) = (true, self.now);
            }
            return;
        }
        let change = event(&mut self.app);
        if matches!(change, Change::Stay | Change::Progress) {
            return;
        }
        self.is_unseen |= self.is_locked() || change.is_new();
        self.is_stale = true;
        if self.app.nature().is_at_work() {
            self.app.stop();
        }
        // The person sees the panel, and what came as soon as it closes. A locked device may be out of sight.
        if self.locked.is_some() {
            self.call_back();
        }
    }

    /// Something waits behind the lock, and the person may be away. Whatever comes after it, they are called once until
    /// they press Back, or [`ALONE`] is over, and once more when the first was only news and this one wants an answer.
    /// So nothing that comes again and again keeps a device in a pocket lit.
    fn call_back(&mut self) {
        let nature = self.app.nature();
        let pattern = nature.pattern();
        let lasting = pattern.filter(|pattern| *pattern == Signal::Attention.pattern());
        let since = self.saying.filter(|(pattern, _)| lasting == Some(*pattern)).map_or(self.now, |(_, since)| since);
        self.saying = lasting.map(|pattern| (pattern, since));
        let call = match nature.says {
            _ if !self.is_waiting() => Call::Nothing,
            Says::Asking => Call::Answer,
            _ if lasting.is_some() => Call::Answer,
            _ => Call::News,
        };
        let (before, then) = self.called;
        if call == Call::Nothing || self.now.wrapping_sub(then) < ALONE && call <= before {
            return;
        }
        (self.called, self.lit) = ((call, self.now), Some(self.now));
        if lasting.is_some() {
            self.started = pattern;
        } else {
            self.say_once(pattern);
        }
    }

    fn say_once(&mut self, pattern: Option<Pattern>) {
        self.once = pattern.map(|pattern| (pattern, self.now));
        self.started = pattern.or(self.started);
    }

    /// Whether the lock says that something waits.
    fn is_waiting(&self) -> bool {
        self.is_unseen && self.app.nature().says != Says::Nothing
    }

    /// What OK does, and each arrow that sends.
    fn meanings(&self) -> [Option<Meaning>; 6] {
        KEYS.map(|key| self.shown.as_ref().and_then(|shown| shown.meaning(key)))
    }

    /// The person did not do it, so no key from before may land on something else than it was meant for.
    fn change_by_itself(&mut self, event: impl FnOnce(&mut A) -> Change) -> Change {
        self.look();
        let was_stopping = self.is_stopping();
        let title = |shown: &Option<Frame>| shown.as_ref().map(Frame::title);
        let (before, meant, screen) = (self.app.nature().goes_on(), self.meanings(), title(&self.shown));
        let change = event(&mut self.app);
        let is_critical = self.app.nature().says == Says::Critical;
        debug_assert!(!was_stopping || !is_critical, "the person is stopping it: see `Shell::is_stopping`");
        let is_on_its_way = self.fingers.keys.is_on_its_way(Key::Ok) || self.fingers.keys.armed().is_some();
        if change == Change::Stay {
            // What a key is about to do is worth a look at the picture even so.
            self.is_stale |= is_on_its_way;
            self.look();
            return change;
        }
        self.is_unseen |= change.is_new();
        self.follow(change);
        self.refresh();
        let means = self.meanings();
        let is_other = means != meant;
        // What cannot be taken back is not done to something that changed under the finger, whatever changed. Only what
        // the screen says to be about something else leaves it alone.
        let is_apart = matches!(change, Change::Progress | Change::Heard(_));
        let is_pending = self.takes() == Some(Takes::Hold) || self.fingers.keys.armed().is_some();
        if is_other || !is_apart && is_pending {
            self.let_go();
        }
        if !is_apart {
            self.fingers.forget();
        }
        // On another screen every key is for something else, and when the work ends, Back comes to leave instead of
        // stopping it. On the same one only what acts on something is.
        //
        // A gate that did not move is tried again at once, also from the list that comes back after "Sent". What sends
        // or is held says all that it acts on, so it is the same one. "Sent" does not say all that the screen under it
        // did, so there it is also what the person sent just before.
        let (ok, was) = (means[Key::Ok as usize].filter(|ok| ok.needs != Needs::Nothing), meant[Key::Ok as usize]);
        let is_sent_again = ok == self.sent && ok.zip(was).is_some_and(|(ok, was)| ok.is_for_the_same(was));
        let is_same_ok = ok.is_some() && (ok == was || is_sent_again) && self.app.nature().says != Says::Asking;
        let is_other_key = |key: usize| means[key] != meant[key] && !(key == Key::Ok as usize && is_same_ok);
        let is_other_screen = change.is_new() && ((0..means.len()).any(is_other_key) || title(&self.shown) != screen);
        if is_other_screen || self.app.nature().goes_on() != before {
            self.settle_but(is_same_ok.then_some(Key::Ok));
        } else {
            KEYS.into_iter()
                .filter(|key| is_other_key(*key as usize))
                .for_each(|key| self.fingers.guards.wait(key, SETTLE, self.now));
        }
        if !is_apart {
            self.sent = None;
        }
        change
    }

    fn follow(&mut self, change: Change) {
        self.follow_touch(change, false);
    }

    /// `starts` is whether the person did an [`Action::sends`]. What was there before does not start with it.
    fn follow_touch(&mut self, change: Change, starts: bool) {
        let nature = self.app.nature();
        let is_same = matches!(change, Change::Stay | Change::Progress | Change::Heard(_));
        // What the person allowed is this, sent in this way, and nothing that comes after it.
        let starts = starts && change != Change::Returned;
        self.allowed =
            if starts { Some(nature.says) } else { self.allowed.filter(|says| is_same && *says == nature.says) };
        self.allowed = self.allowed.filter(|_| nature.is_sending());
        // Only the person starts to send, so it does not begin by itself, or go on after what came over it.
        if nature.is_sending() && self.allowed.is_none() {
            self.app.stop();
            self.is_stale = true;
        }
        if change == Change::Stay {
            return;
        }
        self.is_stale = true;
        if change == Change::Progress {
            return;
        }
        if let Change::Heard(signal) = change {
            return self.say_once(Some(signal.pattern()));
        }
        self.changed = self.now;
        // The last line of a name stays for its time, and only what comes next does without it going by.
        let read = self.shown.as_ref().map(Frame::names_read).filter(|names| !names.is_empty());
        self.names_read = read.unwrap_or(self.names_read);
        if matches!(change, Change::Opened | Change::Returned) {
            self.began = self.now;
            self.fingers.guards.forget(self.now);
        }
        match change {
            Change::Keys => self.fingers.keys.let_go(),
            Change::Corrected => {
                self.settle();
                self.fingers.guards.expect_a_second_tap(Key::Ok, SETTLE, self.now);
            }
            _ => {}
        }
        let pattern = self.app.nature().pattern();
        if self.app.nature().says == Says::Asking && matches!(change, Change::Opened | Change::Returned) {
            self.settle();
            self.refresh();
            if self.takes() == Some(Takes::Press) {
                self.fingers.guards.wait(Key::Ok, ASKED, self.now);
            }
        }
        let lasting = pattern.filter(Pattern::lasts);
        let current = self.saying.map(|(pattern, _)| pattern);
        if !matches!(change, Change::Opened | Change::Returned) {
            // On the same screen only the light of what is over goes, and that of what begins comes. The finger felt it
            // already.
            self.saying = self.saying.filter(|(pattern, _)| !pattern.lasts() || lasting == Some(*pattern));
            if self.app.nature().is_at_work() && self.saying.is_none() {
                self.saying = lasting.map(|pattern| (pattern, self.now));
            }
            return;
        }
        // What happened once is not said again on the way back, and is not cut short by it either.
        let is_told = change == Change::Returned && lasting.is_none() && !current.is_some_and(|now| now.lasts());
        // The same work goes on, so its light does not start again.
        let is_going_on = lasting.is_some() && lasting == current;
        if !is_told && !is_going_on {
            let next = if change == Change::Returned { lasting } else { pattern };
            // What it says is not said under the end of something else.
            self.once = self.once.filter(|_| next.is_none());
            self.saying = next.map(|pattern| (pattern, self.now));
            self.started = next.or(self.started);
        }
    }

    fn take(&mut self, touch: Option<Touch>) {
        if let Some(touch) = touch {
            self.follow_key(touch);
        }
    }

    /// Whether the key does what it did as it went down.
    fn is_as_it_began(&self, shown: &Frame, key: Key) -> bool {
        self.fingers.guards.began_as(key) == shown.meaning(key)
    }

    fn follow_key(&mut self, touch: Touch) {
        // It went down on the screen before.
        if !self.is_covered() && self.app.nature().says == Says::Critical {
            return;
        }
        // The picture that the person was looking at decides what OK does.
        self.look();
        let is_ok = self.shown.as_ref().is_some_and(|shown| shown.offers(touch));
        let sends = self.shown.as_ref().is_some_and(|shown| shown.sends(touch));
        let (Touch::Press(key) | Touch::Repeat(key) | Touch::Hold(key) | Touch::Release(key)) = touch;
        // Ending the key before it may have brought another picture, and nothing that matters is done to that one.
        let meaning = self.shown.as_ref().and_then(|shown| shown.meaning(key));
        let commits = (is_ok || key != Key::Ok) && meaning.is_some_and(|meaning| meaning.commits);
        let is_other = |shown: &Frame| (sends || commits) && !self.is_as_it_began(shown, key);
        if self.shown.as_ref().is_some_and(|shown| shown.is_too_soon(touch) || is_other(shown)) {
            // As with any tap that does not count, the next one waits.
            if commits {
                self.fingers.guards.wait(key, SETTLE, self.now);
            }
            return;
        }
        let began = self.fingers.guards.began_as(Key::Ok);
        match touch {
            Touch::Release(Key::Ok) => {}
            // Sending again from "Sent" is still for the screen under it.
            Touch::Press(Key::Ok) | Touch::Hold(Key::Ok) if sends => {
                self.sent = self.sent.filter(|sent| began.is_some_and(|began| sent.is_for_the_same(began))).or(began);
            }
            _ => self.sent = None,
        }
        let is_yes = is_ok && !self.is_covered() && self.app.nature().says == Says::Asking;
        let turn = self.settings.turn;
        (self.is_stale, self.is_command, self.tapped) = (true, false, None);
        let is_tap = touch == Touch::Press(Key::Ok) && self.takes() == Some(Takes::Hold);
        // A slow press is still a press.
        let is_press = touch == Touch::Press(Key::Ok)
            || touch == Touch::Hold(Key::Ok) && is_ok && self.takes() == Some(Takes::Press);
        if let Some(locked) = &mut self.locked {
            if locked.touch(touch, self.settings.code.as_ref(), self.now) {
                self.uncover();
                self.settle();
            }
        } else if let Some(selected) = self.panel {
            self.touch_panel(selected, touch, is_ok);
            self.tapped = is_tap.then_some(self.now);
            if is_ok && !self.is_covered() {
                self.keep_from_a_second_tap(Key::Ok, SETTLE);
            }
        } else if touch == Touch::Hold(Key::Back) {
            self.quiet();
            self.changed = self.now;
            self.panel = Some(0);
        } else {
            let change = if touch == Touch::Press(Key::Back) && self.app.nature().goes_on() {
                self.app.stop()
            } else {
                self.app.touch(touch, is_ok, &mut self.settings, self.now)
            };
            debug_assert!(!is_yes || change != Change::Returned, "nothing says that the answer was heard");
            debug_assert!(change != Change::Sent || sends, "nothing on the picture says that this key sends");
            self.follow_touch(change, sends);
            self.tapped = (is_tap && change == Change::Stay).then_some(self.now);
            let is_sending = self.app.nature().says == Says::SendingWhileHeld;
            self.is_command = sends && (change == Change::Sent || is_sending);
            // A new screen says what it does.
            if self.is_command && change != Change::Opened {
                self.once = Some((COMMAND, self.now));
            }
            // Another press of an arrow is as often meant as not, so only another screen keeps it from counting.
            if is_press && change.is_new()
                || matches!(touch, Touch::Press(key) if key != Key::Back)
                    && matches!(change, Change::Opened | Change::Returned)
            {
                // Whoever hits OK to end a script did not come for the screen that is there now, where it runs.
                let time = if change == Change::Returned && self.commits(key) { ASKED } else { SETTLE };
                self.keep_from_a_second_tap(key, time);
            }
        }
        // Going through the ways there are is not using one of them, and neither is the rest of the key that did it.
        let is_new = matches!(touch, Touch::Press(_) | Touch::Hold(_));
        if is_new && self.settings.turn == turn && turn != Turn::Portrait {
            self.settings.sideways = turn;
        }
    }

    /// Many people tap twice. The second tap was for the picture that the first one took away, so it sends nothing from
    /// the one that came, answers and types nothing, and does not stop what the first one began.
    fn keep_from_a_second_tap(&mut self, key: Key, time: u32) {
        self.refresh();
        let meaning = self.meanings()[key as usize];
        let is_held = meaning.is_some_and(|meaning| meaning.takes == Takes::Hold);
        let matters = meaning.is_some_and(|meaning| meaning.needs != Needs::Nothing)
            || self.app.nature().is_at_work()
            || key == Key::Ok && self.shown.as_ref().is_some_and(Frame::is_answered);
        if meaning.is_some_and(|meaning| meaning.commits) && !is_held {
            // A brush of another key does not make it another thing.
            self.fingers.guards.wait(key, time, self.now);
        } else if matters && !is_held {
            self.fingers.guards.expect_a_second_tap(key, time, self.now);
        }
    }

    /// Another screen came by itself, so no key from before may land on it.
    fn settle(&mut self) {
        self.settle_but(None);
    }

    fn settle_but(&mut self, kept: Option<Key>) {
        self.fingers.keys.let_go();
        self.fingers.guards.settle_but(kept, self.now);
    }

    /// Whether this key does what cannot be taken back.
    fn commits(&mut self, key: Key) -> bool {
        self.refresh();
        self.meanings()[key as usize].is_some_and(|meaning| meaning.commits)
    }

    fn takes(&self) -> Option<Takes> {
        self.shown.as_ref().and_then(Frame::takes)
    }

    /// Nothing is sent, typed, read or asked behind the panel or the lock, and nothing changes there by itself. What
    /// came up there and was not seen yet stays, and so does a question that nobody read.
    fn quiet(&mut self) {
        if self.is_covered() {
            return;
        }
        if self.is_unseen && self.app.nature().says == Says::Asking {
            self.saying = None;
            return;
        }
        // Under a question there may be work, and under that some more.
        const DEEPEST: usize = 4;
        for _ in 0..DEEPEST {
            // There may be work under what only says that something is done, too.
            let nature = self.app.nature();
            if nature.says == Says::Critical {
                return;
            }
            let change = match nature.end {
                _ if nature.goes_on() => self.app.stop(),
                Some(_) => self.app.end(),
                None => return,
            };
            self.follow(change);
        }
        if self.app.nature().goes_on() {
            self.app.home();
            self.follow(Change::Returned);
        }
    }

    /// Takes the panel or the lock away. What came up behind it starts now.
    fn uncover(&mut self) {
        (self.panel, self.locked) = (None, None);
        (self.changed, self.began) = (self.now, self.now);
        self.names_read = NamesRead::NONE;
        self.is_stale = true;
        self.fingers.guards.uncover(self.now);
        if core::mem::take(&mut self.is_unseen) {
            self.settle();
            self.follow(Change::Opened);
        }
    }

    /// The screen goes on by itself, when its time comes.
    fn go_on(&mut self) {
        let nature = self.app.nature();
        let since = |then| self.now.wrapping_sub(then);
        match nature.end {
            // Work goes on whatever the person does, unless they are about to stop it. Anything else waits for them to
            // let go of the key.
            Some(End::Screen(after))
                if since(self.began) >= after
                    && (nature.is_at_work() || !self.fingers.keys.is_down())
                    && !self.is_stopping() =>
            {
                self.began = self.now;
                self.change_by_itself(A::end);
            }
            // The mark of a key stays for as long as it is down.
            Some(End::Mark(after)) if since(self.changed) >= after && !self.fingers.keys.is_down() => {
                let change = self.app.end();
                self.follow(change);
                // The person was reaching for a key as it was until now.
                if change == Change::Keys {
                    self.settle();
                }
            }
            _ => {}
        }
    }

    fn quick(&self) -> &'static [Quick] {
        use Quick::{Home, Lock, Off, Sound, Turn};
        match (self.settings.sound.is_some(), self.can_turn_off) {
            (true, true) => &[Lock, Turn, Sound, Off, Home],
            (true, false) => &[Lock, Turn, Sound, Home],
            (false, true) => &[Lock, Turn, Off, Home],
            (false, false) => &[Lock, Turn, Home],
        }
    }

    fn touch_panel(&mut self, selected: usize, touch: Touch, is_ok: bool) {
        let rows = self.quick();
        let is_sideways = matches!(touch, Touch::Press(Key::Left | Key::Right));
        self.changed = self.now;
        match (touch, rows.get(selected)) {
            (Touch::Press(Key::Back), _) => self.uncover(),
            (_, Some(Quick::Sound)) if is_ok || is_sideways => {
                self.settings.sound = self.settings.sound.map(|is_on| !is_on);
            }
            (_, Some(Quick::Lock)) if is_ok => self.lock(),
            (_, Some(Quick::Off)) if is_ok => self.scene = Some((Scene::Off, self.now)),
            (_, Some(Quick::Turn)) if is_ok => {
                self.uncover();
                self.settings.turn = match self.settings.turn {
                    Turn::Portrait => self.settings.sideways,
                    _ => Turn::Portrait,
                };
            }
            (_, Some(Quick::Home)) if is_ok => {
                // Nothing is thrown away before it was seen.
                if !self.is_unseen {
                    self.app.home();
                    self.follow(Change::Returned);
                }
                self.uncover();
            }
            _ => self.panel = Some(step(selected, rows.len(), touch)),
        }
    }

    /// Brings the picture up to date. When a key does something else on it, one on its way to what was there is over.
    fn look(&mut self) {
        let is_other = self.is_stale && self.refresh();
        if is_other {
            self.let_go();
        }
    }

    /// When a key is on its way to something, it has to be pressed again, also when that comes back before it is up.
    fn let_go(&mut self) {
        if self.fingers.keys.is_on_its_way(Key::Ok) || self.fingers.keys.armed().is_some() {
            self.fingers.keys.let_go();
        }
    }

    /// Whether OK, or the key that is down for what cannot be taken back, does something else on the new picture.
    fn refresh(&mut self) -> bool {
        let mut frame = self.draw();
        // A name that something brought goes by from its beginning, however long the screen has been there.
        if self.shown.as_ref().is_none_or(|shown| shown.names() != frame.names()) {
            self.named = self.now;
            frame = self.draw();
        }
        // The last line of a long name is only there now, and nobody read it yet.
        let is_named = |key: &Key| {
            let shown = self.shown.as_ref().filter(|shown| shown.names() == frame.names());
            frame.commits(*key)
                && frame.meaning(*key).is_some()
                && shown.is_some_and(|shown| shown.commits(*key) && shown.meaning(*key).is_none())
        };
        let named = KEYS.map(|key| is_named(&key).then_some(key));
        if named.iter().any(Option::is_some) {
            named.into_iter().flatten().for_each(|key| self.fingers.guards.wait(key, SETTLE, self.now));
            frame = self.draw();
        }
        (self.drawn, self.marked) = (self.now, self.marks());
        self.is_stale = false;
        let is_other = |key| self.shown.as_ref().is_some_and(|shown| shown.meaning(key) != frame.meaning(key));
        let is_other = is_other(Key::Ok) || self.fingers.keys.armed().is_some_and(is_other);
        if self.shown.as_ref() != Some(&frame) {
            self.shown = Some(frame);
            self.is_new = true;
        }
        is_other
    }

    /// What the marks of the keys say: which of them it is too early for, and which one the finger is on. They are
    /// never late, because the person goes by them.
    fn marks(&self) -> ([bool; 6], Option<Key>) {
        (KEYS.map(|key| self.fingers.guards.is_too_early(key, self.now)), self.fingers.keys.armed())
    }

    /// The picture as it is now, whether it is on the display or not.
    pub fn draw(&self) -> Frame {
        let mut frame = Frame::new();
        let (too_early, armed) = self.marks();
        let down_for =
            |key| self.fingers.keys.holding(self.now).filter(|(down, _)| *down == key).map_or(0, |(_, time)| time);
        let moment = Moment {
            now: self.now,
            age: self.now.wrapping_sub(self.changed),
            ok_down_for: down_for(Key::Ok),
            name_late: self.now.wrapping_sub(self.changed).saturating_sub(self.now.wrapping_sub(self.named)),
            names_read: self.names_read,
            too_early,
            armed,
            hides_hold: self
                .tapped
                .map(|tapped| self.now.wrapping_sub(tapped) / BLINK)
                .is_some_and(|part| part < 4 && part % 2 == 0),
        };
        let canvas = &mut Canvas::new(&mut frame, self.settings.turn, moment);
        if let Some((Scene::Start, since)) = self.scene {
            system::draw_start(canvas, self.now.wrapping_sub(since));
        } else if let Some(locked) = &self.locked {
            let time = self.condition.as_ref().map_or("", |condition| condition.time.as_str());
            let code = self.settings.code.as_ref();
            let state = lock::State { time, is_waiting: self.is_waiting(), down_for: down_for(Key::Back) };
            locked.draw(canvas, self.settings.language.text(), code, &state, self.now);
        } else if let Some(selected) = self.panel {
            self.draw_panel(canvas, selected);
        } else {
            self.app.draw(canvas, &self.settings);
        }
        if let Some((Scene::Off, since)) = self.scene {
            system::close(canvas, self.now.wrapping_sub(since));
        }
        frame
    }

    fn draw_panel(&self, canvas: &mut Canvas<'_>, selected: usize) {
        let text = self.settings.language.text();
        let rows = self.quick();
        let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| {
            show(match rows[index] {
                Quick::Lock => Row::of(Action::press(text.lock)).icon(Icon::Lock),
                Quick::Turn => Row::of(Action::press(text.turn_it)).icon(Icon::Turn),
                Quick::Sound => {
                    let is_on = self.settings.sound.unwrap_or_default();
                    Row::new(text.sound, Action::press(text.change))
                        .icon(if is_on { Icon::Sound } else { Icon::Mute })
                        .detail(Detail::Switch(is_on))
                }
                // The panel does not ask again, so this takes more than a press.
                Quick::Off => Row::of(Action::hold(text.turn_off)).icon(Icon::Power),
                Quick::Home => Row::of(Action::press(text.go_home)).icon(Icon::House),
            });
        };
        let list = List { count: rows.len(), selected, row: &row, empty: None };
        let status = self.condition.as_ref().map(|condition| condition.status(&self.settings));
        View { status, ..View::new(text.quick, Content::List(list)) }.draw(canvas);
    }
}

impl Condition {
    pub fn status(&self, settings: &Settings) -> Status<'_> {
        let is_silent = settings.sound == Some(false);
        Status { time: self.time.as_str(), battery: self.battery, charging: self.charging, is_silent }
    }
}

impl Nature {
    /// Nothing goes on, and it stays until the person leaves.
    pub const STILL: Self = Self { says: Says::Nothing, end: None, is_awaited: false };

    fn pattern(self) -> Option<Pattern> {
        match self.says {
            Says::Nothing => None,
            Says::Critical => Some(Signal::Working.pattern()),
            Says::Signal(signal) => Some(signal.pattern()),
            Says::SendingWhileHeld => Some(Signal::Sending.pattern()),
            Says::Asking => Some(ASKING),
        }
    }

    fn is_at_work(self) -> bool {
        self.is_sending() || matches!(self.says, Says::Signal(Signal::Working) | Says::Critical)
    }

    fn is_sending(self) -> bool {
        matches!(self.says, Says::Signal(Signal::Sending) | Says::SendingWhileHeld)
    }

    /// Something ends here when the person says so.
    fn goes_on(self) -> bool {
        self.is_at_work() || self.says == Says::Asking
    }
}

#[cfg(test)]
mod tests {
    use oxiflipper_design::{Axis, Graph, HOLD, Message, Name, Pad, Picture, Progress, Value};

    use super::*;

    /// One screen of each nature.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Screen {
        Home,
        /// OK held sends, for as long as it is held.
        Gate,
        Sending,
        /// It sends until it is stopped.
        Typing,
        Sent,
        /// It is done after a second.
        Script,
        Finished,
        Question,
        /// The same question, that came up while something was being sent.
        QuestionOverSending,
        Allowed,
        Alarm,
        /// It only says what OK does after a second, as with a long name.
        Late,
        /// Any key brings up the other layer, where the same key does something else.
        Layer,
        Other,
        Pressed,
        /// Its name has one line, and takes two seconds to go by.
        Named,
        /// The same, with something that a press does and that cannot be taken back.
        NamedForGood,
    }

    impl App for Screen {
        fn nature(&self) -> Nature {
            let (says, end) = match self {
                Self::Sending => (Says::SendingWhileHeld, None),
                Self::Typing => (Says::Signal(Signal::Sending), None),
                Self::Sent => (Says::Signal(Signal::Done), Some(End::Screen(1300))),
                Self::Script => (Says::Signal(Signal::Working), Some(End::Screen(1000))),
                Self::Finished => (Says::Signal(Signal::Done), None),
                Self::Question | Self::QuestionOverSending => (Says::Asking, None),
                Self::Alarm => (Says::Signal(Signal::Attention), None),
                Self::Layer => (Says::Nothing, Some(End::Mark(200))),
                _ => (Says::Nothing, None),
            };
            Nature { says, end, is_awaited: *self == Self::Script }
        }

        fn draw(&self, canvas: &mut Canvas<'_>, _: &Settings) {
            if matches!(self, Self::Named | Self::NamedForGood) {
                let message = Message {
                    picture: Picture::Icon(Icon::Card),
                    heading: "It stopped halfway",
                    body: "Hold it there again to go on with the rest",
                    progress: Some(Progress::Paused(40)),
                };
                let name = Name("Gate of the parking lot of the building downtown, Entry 1 BLOCK B");
                let for_good = Action::press("Write").commits();
                let action = Some(if *self == Self::Named { Action::hold("Write").sends() } else { for_good });
                return View { action, ..View::new(name, Content::Message(message)) }.draw(canvas);
            }
            let action = match self {
                Self::Gate | Self::Sent => Action::hold("Send").sends().harmless(),
                Self::Question | Self::QuestionOverSending => Action::hold("Allow"),
                Self::Finished => Action::press("Save"),
                Self::Late if canvas.moment().age >= 1000 => Action::hold("Send").sends().harmless(),
                _ => Action::press("Open"),
            };
            let row = |_: usize, show: &mut dyn FnMut(Row<'_>)| show(Row::of(action));
            let list = List { count: 1, selected: 0, row: &row, empty: None };
            View::new(Name("Test"), Content::Menu(list)).draw(canvas);
        }

        fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Settings, _: u32) -> Change {
            *self = match self {
                Self::Gate | Self::Sent | Self::Late if is_ok => Self::Sending,
                Self::Sending if touch == Touch::Release(Key::Ok) => Self::Sent,
                Self::Question | Self::QuestionOverSending if is_ok => Self::Allowed,
                Self::NamedForGood if is_ok => Self::Allowed,
                Self::Finished if is_ok => Self::Home,
                Self::Other if matches!(touch, Touch::Press(_) | Touch::Repeat(_)) => Self::Pressed,
                _ => return Change::Stay,
            };
            Change::Opened
        }

        fn end(&mut self) -> Change {
            let change = if *self == Self::Layer { Change::Keys } else { Change::Opened };
            *self = match *self {
                Self::Sent => Self::Gate,
                Self::Script => Self::Finished,
                Self::Layer => Self::Other,
                screen => screen,
            };
            change
        }

        fn stop(&mut self) -> Change {
            *self = match *self {
                Self::QuestionOverSending => Self::Sending,
                Self::Sending | Self::Typing => Self::Gate,
                Self::Script => Self::Finished,
                _ => Self::Home,
            };
            Change::Returned
        }

        fn home(&mut self) {
            *self = Self::Home;
        }
    }

    fn press(shell: &mut Shell<Screen>, key: Key) {
        shell.down(key, shell.now);
        shell.up(key, shell.now);
    }

    fn hold(shell: &mut Shell<Screen>, key: Key) {
        shell.down(key, shell.now);
        wait(shell, HOLD);
        shell.up(key, shell.now);
    }

    fn happen<A: App>(shell: &mut Shell<A>, event: impl FnOnce(&mut A) -> Change) {
        assert!(shell.happened(event));
    }

    fn shell(screen: Screen) -> Shell<Screen> {
        let settings = Settings {
            language: Language::English,
            turn: Turn::Landscape,
            sideways: Turn::Landscape,
            sound: Some(true),
            code: None,
            lock_after: None,
        };
        Shell::new(screen, settings)
    }

    fn wait(shell: &mut Shell<Screen>, milliseconds: u32) {
        for _ in 0..milliseconds / 10 {
            shell.tick(shell.now + 10);
            shell.picture();
        }
    }

    fn open(shell: &mut Shell<Screen>, screen: Screen) {
        happen(shell, |app| {
            *app = screen;
            Change::Opened
        });
    }

    #[test]
    fn a_gate_that_did_not_move_is_sent_to_again_at_once() {
        // Before and after "Sent" leaves by itself.
        for pause in (50..2000).step_by(50) {
            let mut shell = shell(Screen::Gate);
            shell.down(Key::Ok, 0);
            wait(&mut shell, 1000);
            assert_eq!(shell.app, Screen::Sending);
            shell.up(Key::Ok, 1000);
            wait(&mut shell, pause);
            shell.down(Key::Ok, 1000 + pause);
            wait(&mut shell, 3000);
            assert_eq!(shell.app, Screen::Sending, "{pause} ms later");
        }
    }

    #[test]
    fn work_that_just_came_can_be_stopped() {
        for pause in (0..500).step_by(50) {
            let mut shell = shell(Screen::Home);
            open(&mut shell, Screen::Script);
            wait(&mut shell, pause);
            shell.down(Key::Back, shell.now);
            wait(&mut shell, 200);
            shell.up(Key::Back, shell.now);
            assert_eq!((shell.app, shell.is_covered()), (Screen::Finished, false), "{pause}");
        }
        // This key was for the screen before.
        let mut shell = shell(Screen::Home);
        shell.down(Key::Back, 0);
        open(&mut shell, Screen::Script);
        shell.up(Key::Back, 100);
        assert_eq!(shell.app, Screen::Script);
    }

    #[test]
    fn nothing_comes_between_a_key_and_the_work_that_it_stops() {
        let mut shell = shell(Screen::Script);
        wait(&mut shell, 500);
        shell.down(Key::Back, shell.now);
        assert!(!shell.happened(|app| {
            *app = Screen::Question;
            Change::Opened
        }));
        shell.up(Key::Back, shell.now);
        assert_eq!(shell.app, Screen::Finished);
        open(&mut shell, Screen::Question);
        assert_eq!(shell.app, Screen::Question);
    }

    #[test]
    fn who_taps_again_and_again_does_not_answer_as_a_long_name_ends() {
        for turn in Turn::ALL {
            let shell_with = || {
                let mut shell = shell(Screen::NamedForGood);
                shell.settings.turn = turn;
                shell
            };
            for pause in (60..240).step_by(20) {
                let mut shell = shell_with();
                while shell.now < 6000 {
                    shell.down(Key::Ok, shell.now);
                    wait(&mut shell, 50);
                    shell.up(Key::Ok, shell.now);
                    wait(&mut shell, pause);
                }
                assert_eq!(shell.app, Screen::NamedForGood, "{turn:?} {pause}");
                wait(&mut shell, 300);
                press(&mut shell, Key::Ok);
                assert_eq!(shell.app, Screen::Allowed, "{turn:?} {pause}");
            }
            // And who did nothing until then has the time to read the end of it.
            let mut shell = shell_with();
            let is_there = |shell: &Shell<Screen>| shell.shown.as_ref().is_some_and(|shown| shown.takes().is_some());
            while !is_there(&shell) {
                wait(&mut shell, 10);
            }
            wait(&mut shell, 200);
            press(&mut shell, Key::Ok);
            assert_eq!(shell.app, Screen::NamedForGood, "{turn:?}");
            wait(&mut shell, 300);
            press(&mut shell, Key::Ok);
            assert_eq!(shell.app, Screen::Allowed, "{turn:?}");
        }
    }

    #[test]
    fn nothing_goes_on_behind_the_panel_or_the_lock() {
        for screen in [Screen::Script, Screen::Gate, Screen::Question] {
            let mut shell = shell(screen);
            if screen == Screen::Gate {
                shell.down(Key::Ok, 0);
                wait(&mut shell, 600);
            }
            assert!(shell.light().is_some());
            let now = shell.now;
            shell.down(Key::Back, now);
            wait(&mut shell, 600);
            shell.up(Key::Back, now + 600);
            assert!(shell.panel.is_some() && shell.light().is_none(), "{screen:?}");
            let stopped = shell.app;
            press(&mut shell, Key::Ok);
            wait(&mut shell, 5000);
            assert!(shell.is_locked() && shell.app == stopped && !stopped.nature().goes_on(), "{screen:?}");
        }
    }

    #[test]
    fn what_comes_up_behind_the_lock_or_the_panel_waits_for_the_person() {
        for is_locked in [true, false] {
            let mut shell = shell(Screen::Home);
            hold(&mut shell, Key::Back);
            if is_locked {
                shell.lock();
            }
            open(&mut shell, Screen::Question);
            wait(&mut shell, 1000);
            assert!(shell.is_covered() && shell.light().is_none());
            // The lock says once that something came.
            assert_eq!((shell.started() == Some(ASKING), shell.is_waiting()), (is_locked, true));
            if is_locked {
                hold(&mut shell, Key::Back)
            } else {
                press(&mut shell, Key::Back)
            }
            assert!(!shell.is_covered() && shell.light() == Some(Color::White) && shell.started() == Some(ASKING));
            shell.down(Key::Ok, shell.now + 10);
            wait(&mut shell, 1000);
            assert_eq!(shell.app, Screen::Question);
        }
    }

    #[test]
    fn the_end_of_a_name_stays_as_long_as_the_rest_of_it() {
        let mut shell = shell(Screen::Named);
        while !shell.draw().offers(Touch::Hold(Key::Ok)) {
            wait(&mut shell, 10);
        }
        // The mark of OK says that the end was there for long enough to be read.
        wait(&mut shell, SETTLE + PAUSE);
        let end = shell.draw();
        wait(&mut shell, 500);
        assert!(shell.draw() == end);
        wait(&mut shell, 200);
        // On one line it then rests with both of its ends.
        assert!(shell.draw() != end);
    }

    #[test]
    fn a_tap_of_back_does_not_open_the_lock() {
        let mut shell = shell(Screen::Gate);
        shell.lock();
        shell.down(Key::Back, 0);
        wait(&mut shell, 100);
        shell.up(Key::Back, 100);
        assert!(shell.is_locked());
        shell.down(Key::Back, 200);
        wait(&mut shell, 500);
        assert!(!shell.is_locked() && shell.panel.is_none());
    }

    #[test]
    fn it_locks_by_itself_when_nobody_uses_it_and_nothing_goes_on() {
        let mut shell = shell(Screen::Script);
        shell.settings.lock_after = Some(700);
        // The work takes a second.
        wait(&mut shell, 1600);
        assert!(shell.app == Screen::Finished && !shell.is_locked());
        shell.down(Key::Down, 1600);
        wait(&mut shell, 1000);
        shell.up(Key::Down, 2600);
        wait(&mut shell, 600);
        assert!(!shell.is_locked());
        wait(&mut shell, 100);
        assert!(shell.is_locked() && shell.app == Screen::Finished);
    }

    #[test]
    fn the_panel_goes_home_from_work_that_goes_on() {
        for start in (0..200).step_by(10) {
            let mut shell = shell(Screen::Script);
            wait(&mut shell, start);
            shell.down(Key::Back, start);
            for _ in 0..6 {
                wait(&mut shell, 100);
                shell.went_on(|_| Change::Progress);
            }
            let now = shell.now;
            for key in [Key::Back, Key::Up, Key::Ok] {
                if key != Key::Back {
                    shell.down(key, now);
                }
                shell.up(key, now);
                shell.went_on(|_| Change::Moved);
            }
            assert!(!shell.is_covered() && shell.app == Screen::Home, "{start}");
        }
    }

    #[test]
    fn a_question_that_came_up_on_the_way_to_the_panel_waits_behind_it() {
        for before in [100, 300, 450] {
            let mut shell = shell(Screen::Home);
            shell.down(Key::Back, 0);
            wait(&mut shell, before);
            open(&mut shell, Screen::Question);
            wait(&mut shell, 600);
            assert!(shell.panel.is_some() && shell.app == Screen::Question);
            let now = shell.now;
            shell.up(Key::Back, now);
            shell.down(Key::Back, now + 100);
            shell.up(Key::Back, now + 200);
            assert!(!shell.is_covered() && shell.app == Screen::Question && shell.light() == Some(Color::White));
        }
    }

    #[test]
    fn the_light_of_a_question_does_not_wait_for_what_was_heard_before() {
        let mut shell = shell(Screen::Script);
        happen(&mut shell, |_| Change::Heard(Signal::Done));
        wait(&mut shell, 20);
        open(&mut shell, Screen::Question);
        assert_eq!(shell.light(), Some(Color::White));
    }

    #[test]
    fn a_question_that_nobody_answered_waits_behind_the_lock() {
        let mut shell = shell(Screen::Home);
        shell.settings.lock_after = Some(700);
        wait(&mut shell, 600);
        open(&mut shell, Screen::Question);
        // It came just before, and the person has all of the time to see it.
        wait(&mut shell, 600);
        assert!(!shell.is_locked() && shell.light() == Some(Color::White));
        wait(&mut shell, 1000);
        assert!(shell.is_locked() && shell.app == Screen::Question && shell.is_waiting());
        assert_eq!(shell.light(), None);
        // The computer gave up.
        happen(&mut shell, |app| {
            *app = Screen::Home;
            Change::Returned
        });
        assert!(!shell.is_waiting());
    }

    /// The panel did not say that it came, so the lock does, whoever locks.
    #[test]
    fn the_lock_tells_what_came_behind_the_panel() {
        for is_locked_by_hand in [false, true] {
            let mut shell = shell(Screen::Home);
            hold(&mut shell, Key::Back);
            open(&mut shell, Screen::Question);
            assert!(shell.light().is_none() && shell.started().is_none());
            if is_locked_by_hand {
                press(&mut shell, Key::Ok);
            } else {
                shell.settings.lock_after = Some(100);
                wait(&mut shell, 200);
            }
            assert!(shell.is_locked() && shell.started().is_some() && shell.light() == Some(Color::White));
        }
    }

    #[test]
    fn the_display_goes_dark_before_it_locks_and_not_during_work() {
        let mut shell = shell(Screen::Home);
        shell.settings.lock_after = Some(2 * LIT);
        wait(&mut shell, LIT + 100);
        assert!(!shell.is_lit() && !shell.is_locked());
        shell.down(Key::Down, LIT + 100);
        assert!(shell.is_lit());
        shell.up(Key::Down, LIT + 200);
        // The work takes a second, and the person waits for it.
        open(&mut shell, Screen::Script);
        wait(&mut shell, LIT);
        assert!(shell.is_lit());
        // One event came already since the last key, and only what opens a screen lights it.
        shell.app = Screen::Home;
        happen(&mut shell, |_| Change::Moved);
        wait(&mut shell, LIT + 100);
        happen(&mut shell, |_| Change::Moved);
        assert!(!shell.is_lit());
        open(&mut shell, Screen::Question);
        assert!(shell.is_lit());
    }

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Shows {
        Graph,
        /// The arrows send as well.
        Value,
        /// A row with how strong a device is.
        Row,
        /// Only a title, over something that OK keeps.
        Title,
    }

    /// Everything on it changes again and again.
    struct Ticking {
        is_awaited: bool,
        turns: usize,
        shows: Shows,
        presses: usize,
        stops: usize,
        holds: usize,
    }

    impl App for Ticking {
        fn nature(&self) -> Nature {
            Nature { says: Says::Signal(Signal::Working), end: None, is_awaited: self.is_awaited }
        }

        fn draw(&self, canvas: &mut Canvas<'_>, _: &Settings) {
            let number = Line::from_format(format_args!("{}.92", 300 + self.turns));
            let number = number.as_str();
            let action = Some(Action::press("Send").sends());
            let title = match self.shows {
                Shows::Graph => {
                    let graph = Graph { number, unit: "MHz", samples: &[], threshold: 45 };
                    return View { action, ..View::new(Name("Room"), Content::Graph(graph)) }.draw(canvas);
                }
                Shows::Value => {
                    let value = Value { number, facts: &[], state: "", sends: true, pressed: None };
                    return View { action, ..View::new(Name("Room"), Content::Value(value)) }.draw(canvas);
                }
                Shows::Title => {
                    let message =
                        Message { picture: Picture::Icon(Icon::Card), heading: "Playing", body: "", progress: None };
                    let action = Some(Action::press("Save"));
                    return View { action, ..View::new(number, Content::Message(message)) }.draw(canvas);
                }
                Shows::Row => "Near",
            };
            let row = |_: usize, show: &mut dyn FnMut(Row<'_>)| {
                let delete = Action::hold("Delete");
                show(Row::new(Name("Keyboard"), delete).detail(Detail::News(number.into())));
            };
            View::new(title, Content::List(List { count: 1, selected: 0, row: &row, empty: None })).draw(canvas);
        }

        fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Settings, _: u32) -> Change {
            self.presses += usize::from(matches!(touch, Touch::Press(key) if key != Key::Ok));
            self.holds += usize::from(is_ok);
            Change::Stay
        }

        fn end(&mut self) -> Change {
            Change::Stay
        }

        fn stop(&mut self) -> Change {
            self.stops += 1;
            Change::Stay
        }

        fn home(&mut self) {}
    }

    /// It goes on when something happens, and says no time for it.
    #[test]
    fn who_looks_at_work_in_the_dark_does_not_end_it() {
        for is_awaited in [false, true] {
            let ticking = Ticking { is_awaited, turns: 0, shows: Shows::Title, presses: 0, stops: 0, holds: 0 };
            let mut shell = Shell::new(ticking, shell(Screen::Home).settings);
            for now in (0..40_000).step_by(10) {
                shell.tick(now);
            }
            assert_eq!(shell.is_lit(), is_awaited);
            for key in [Key::Ok, Key::Right] {
                shell.lit = None;
                shell.down(key, shell.now);
                shell.up(key, shell.now);
                assert!(shell.is_lit() && (shell.app.holds, shell.app.presses) == (0, 0), "{key:?}");
            }
            shell.down(Key::Ok, shell.now);
            shell.up(Key::Ok, shell.now);
            assert_eq!(shell.app.holds, 1);
            shell.lit = None;
            shell.down(Key::Back, shell.now);
            shell.up(Key::Back, shell.now);
            assert_eq!(shell.app.stops, 1);
        }
    }

    #[test]
    fn what_changes_again_and_again_does_not_take_a_key_away() {
        const ALL: [Shows; 4] = [Shows::Graph, Shows::Value, Shows::Row, Shows::Title];
        for (turn, shows) in Turn::ALL.into_iter().flat_map(|turn| ALL.map(|shows| (turn, shows))) {
            let settings = Settings {
                language: Language::English,
                turn,
                sideways: turn,
                sound: None,
                code: None,
                lock_after: None,
            };
            let mut shell =
                Shell::new(Ticking { is_awaited: false, turns: 0, shows, presses: 0, stops: 0, holds: 0 }, settings);
            let mut press = |key, length: u32| {
                for time in (0..length + 170).step_by(10) {
                    let now = shell.now + 10;
                    match time {
                        0 => shell.down(key, now),
                        _ if time == length => shell.up(key, now),
                        _ => shell.tick(now),
                    }
                    if now.is_multiple_of(100) {
                        shell.went_on(|app| {
                            app.turns += 1;
                            match shows {
                                // None of them is about what OK is held on.
                                Shows::Row => {
                                    [Change::Stay, Change::Progress, Change::Heard(Signal::Done)][app.turns % 3]
                                }
                                _ => Change::Moved,
                            }
                        });
                    }
                    shell.picture();
                }
            };
            for _ in 0..20 {
                press(Key::Back, 60);
                press(Key::Down, 60);
                press(Key::Ok, 60);
                press(Key::Ok, 600);
            }
            let app = shell.app();
            // What is sent has to rest first. A short press only shows how a held one is done.
            let holds = match shows {
                Shows::Graph | Shows::Value => 0,
                Shows::Row => 20,
                Shows::Title => 40,
            };
            assert_eq!((app.stops, app.presses, app.holds), (20, 20, holds), "{turn:?} {shows:?}");
        }
    }

    /// A badge in use, or a script that waits for the computer.
    #[test]
    fn what_is_sent_without_an_end_goes_on_in_the_dark() {
        let mut shell = shell(Screen::Gate);
        shell.settings.lock_after = Some(2 * LIT);
        hold(&mut shell, Key::Ok);
        shell.app = Screen::Typing;
        shell.allowed = Some(shell.app.nature().says);
        wait(&mut shell, 60 * LIT);
        assert!(shell.may_send() && !shell.is_lit() && !shell.is_locked());
        // It got further, so there is something to see.
        happen(&mut shell, |_| Change::Progress);
        assert!(shell.is_lit() && shell.may_send());
    }

    #[test]
    fn a_long_name_that_comes_later_goes_by_from_its_beginning() {
        // How long it takes until the hold is there, and it is the same after a while on the same screen.
        let waits = [0, 20_000].map(|before| {
            let mut shell = shell(Screen::Typing);
            wait(&mut shell, before);
            happen(&mut shell, |app| {
                *app = Screen::Named;
                Change::Heard(Signal::Done)
            });
            let from = shell.now;
            while !shell.draw().offers(Touch::Hold(Key::Ok)) {
                wait(&mut shell, 10);
            }
            shell.now - from
        });
        assert!(waits[0] > 1000 && waits[0] == waits[1], "{waits:?}");
    }

    #[test]
    fn the_mark_of_a_hold_blinks_after_a_tap() {
        let mut shell = shell(Screen::Gate);
        let before = shell.draw();
        press(&mut shell, Key::Ok);
        assert!(shell.draw() != before && shell.draw().offers(Touch::Hold(Key::Ok)));
        wait(&mut shell, 1000);
        assert!(shell.draw() == before);
    }

    /// A remote with nothing but the keys that send, and how many of them it heard.
    struct Remote(u32);

    impl App for Remote {
        fn nature(&self) -> Nature {
            Nature::STILL
        }

        fn draw(&self, canvas: &mut Canvas<'_>, _: &Settings) {
            let pad = Pad {
                vertical: Axis::Adjust("Volume"),
                horizontal: Axis::Adjust("Channel"),
                center: Action::press("OK").sends(),
                pressed: None,
            };
            View::new(Name("TV"), Content::Pad(pad)).draw(canvas);
        }

        fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Settings, _: u32) -> Change {
            if !is_ok && !matches!(touch, Touch::Press(_) | Touch::Repeat(_)) {
                return Change::Stay;
            }
            self.0 += 1;
            Change::Sent
        }

        fn end(&mut self) -> Change {
            Change::Stay
        }

        fn stop(&mut self) -> Change {
            Change::Stay
        }

        fn home(&mut self) {}
    }

    /// Whoever sends asks after each key and each tick, and gets one command for each key that the remote heard.
    #[test]
    fn keys_that_overlap_send_all_that_they_did() {
        use Key::{Down, Ok, Up};
        let orders: [&[Key]; 6] = [
            &[Ok, Up, Ok, Up],
            &[Ok, Up, Up, Ok],
            &[Up, Ok, Up, Ok],
            &[Up, Ok, Ok, Up],
            &[Ok, Down, Down, Up, Up, Ok],
            &[Ok, Up, Up, Up, Up, Ok],
        ];
        for (order, gap) in orders.into_iter().flat_map(|order| [0, 20, 60].map(|gap| (order, gap))) {
            let mut remote = Shell::new(Remote(0), shell(Screen::Home).settings);
            let (mut down, mut commands) = ([false; 6], 0);
            let mut wait = |remote: &mut Shell<Remote>, time| {
                for _ in 0..time / 10 {
                    remote.tick(remote.now + 10);
                    commands += u32::from(remote.command());
                }
                core::mem::take(&mut commands)
            };
            let mut all = wait(&mut remote, 1000);
            for key in order {
                let is_down = &mut down[*key as usize];
                if *is_down {
                    remote.up(*key, remote.now)
                } else {
                    remote.down(*key, remote.now)
                }
                *is_down = !*is_down;
                all += u32::from(remote.command()) + wait(&mut remote, gap);
            }
            all += wait(&mut remote, 200);
            assert_eq!((remote.app().0, all), (order.len() as u32 / 2, order.len() as u32 / 2), "{order:?} {gap}");
        }
    }

    /// More than anybody means to do under one tap. What counts of it is over when the last finger is gone.
    #[test]
    fn a_thumb_that_rolls_over_everything_leaves_nothing_going_on() {
        const RING: [Key; 4] = [Key::Up, Key::Right, Key::Down, Key::Left];
        for count in 1..=24 {
            let mut remote = Shell::new(Remote(0), shell(Screen::Home).settings);
            remote.tick(1000);
            remote.picture();
            let around = |place: usize| RING[place % RING.len()];
            remote.down(Key::Ok, remote.now);
            for place in 0..count {
                remote.down(around(place), remote.now);
                if place > 0 {
                    remote.up(around(place - 1), remote.now);
                }
                remote.tick(remote.now + 10);
            }
            remote.up(Key::Ok, remote.now);
            remote.up(around(count - 1), remote.now);
            (0..30).for_each(|_| remote.tick(remote.now + 10));
            let heard = remote.app().0;
            (0..200).for_each(|_| remote.tick(remote.now + 10));
            assert_eq!(remote.app().0, heard, "{count}");
        }
    }

    #[test]
    fn a_key_under_ok_is_not_for_what_came_by_itself() {
        let mut shell = shell(Screen::Home);
        wait(&mut shell, 1000);
        shell.down(Key::Ok, shell.now);
        shell.down(Key::Down, shell.now);
        open(&mut shell, Screen::Other);
        wait(&mut shell, SETTLE + 100);
        shell.up(Key::Ok, shell.now);
        wait(&mut shell, 100);
        assert_eq!(shell.app, Screen::Other);
    }

    /// The picture does not tell two files with the same name from each other, so the event has to.
    #[test]
    fn what_took_its_place_under_the_finger_is_not_what_the_person_meant() {
        let done = |change| {
            let mut shell = shell(Screen::NamedForGood);
            wait(&mut shell, 10_000);
            shell.down(Key::Ok, shell.now + 10);
            wait(&mut shell, 50);
            happen(&mut shell, |_| change);
            wait(&mut shell, 1000);
            shell.up(Key::Ok, shell.now + 10);
            *shell.app() == Screen::Allowed
        };
        assert!(done(Change::Stay) && !done(Change::Moved));
    }

    #[test]
    fn a_key_in_a_pocket_does_not_light_a_locked_device() {
        let mut shell = shell(Screen::Home);
        shell.lock();
        let mut brush = |key| {
            wait(&mut shell, LIT + 100);
            shell.down(key, shell.now + 10);
            wait(&mut shell, 700);
            shell.up(key, shell.now + 10);
            shell.is_lit()
        };
        assert!(!brush(Key::Down) && !brush(Key::Ok) && brush(Key::Back));

        // The held Back unlocked it.
        shell.lock();
        for keys in [[Key::Ok, Key::Up], [Key::Up, Key::Ok]] {
            wait(&mut shell, LIT + 100);
            for is_down in [true, false] {
                for key in keys {
                    if is_down {
                        shell.down(key, shell.now)
                    } else {
                        shell.up(key, shell.now)
                    }
                    wait(&mut shell, 100);
                    assert!(!shell.is_lit(), "{keys:?}");
                }
            }
        }
    }

    #[test]
    fn the_wait_for_a_key_ends_with_its_screen() {
        let mut shell = shell(Screen::Gate);
        happen(&mut shell, |app| {
            *app = Screen::Finished;
            Change::Moved
        });
        assert!(
            shell.fingers.guards.is_unsure(Key::Ok, shell.now) && !shell.fingers.guards.is_unsure(Key::Down, shell.now)
        );
        shell.follow(Change::Opened);
        assert!(!shell.fingers.guards.is_unsure(Key::Ok, shell.now));
    }

    #[test]
    fn what_keeps_coming_does_not_keep_it_open() {
        let mut shell = shell(Screen::Home);
        shell.settings.lock_after = Some(1000);
        for _ in 0..4 {
            wait(&mut shell, 500);
            happen(&mut shell, |_| Change::Moved);
        }
        assert!(shell.is_locked());
    }

    #[test]
    fn nothing_is_sent_under_what_came_over_it() {
        for screen in [Screen::QuestionOverSending, Screen::Alarm] {
            let mut shell = shell(Screen::Gate);
            shell.down(Key::Ok, 0);
            wait(&mut shell, 600);
            assert!(shell.may_send());
            open(&mut shell, screen);
            assert!(!shell.may_send());
            shell.lock();
            assert!(!shell.may_send());
        }
    }

    #[test]
    fn only_the_person_starts_to_send_and_letting_go_ends_it() {
        for sending in [Screen::Sending, Screen::Typing] {
            // An event has no say in it, neither before nor while the person does it.
            let mut idle = shell(Screen::Home);
            open(&mut idle, sending);
            assert!(!idle.may_send() && idle.light().is_none() && idle.app == Screen::Gate);
            let mut shell = shell(Screen::Gate);
            shell.down(Key::Ok, 0);
            wait(&mut shell, 600);
            open(&mut shell, sending);
            assert!(!shell.may_send() && shell.app == Screen::Gate);
        }
        let mut shell = shell(Screen::Gate);
        shell.down(Key::Ok, 0);
        wait(&mut shell, 600);
        happen(&mut shell, |_| Change::Progress);
        assert!(shell.may_send());
        // What the person allowed was one gate, for as long as the key is down.
        for replace in [
            |_: &mut Screen| Change::Moved,
            |app: &mut Screen| {
                *app = Screen::Typing;
                Change::Progress
            },
        ] {
            let mut shell = self::shell(Screen::Gate);
            shell.down(Key::Ok, 0);
            wait(&mut shell, 600);
            happen(&mut shell, replace);
            assert!(!shell.may_send() && shell.app == Screen::Gate);
        }
        // The screen never hears of the key.
        shell.now = 600;
        shell.settle();
        shell.up(Key::Ok, 700);
        assert!(!shell.may_send() && shell.app == Screen::Gate && shell.light().is_none());
    }

    #[test]
    fn a_back_from_before_does_not_close_what_just_opened() {
        let mut shell = shell(Screen::Home);
        open(&mut shell, Screen::Late);
        shell.down(Key::Back, 20);
        shell.up(Key::Back, 60);
        assert_eq!(shell.app, Screen::Late);
    }

    #[test]
    fn what_comes_again_and_again_calls_once() {
        for (screen, calls) in [(Screen::Home, 0), (Screen::Question, 1), (Screen::Alarm, 1)] {
            let mut shell = shell(Screen::Home);
            shell.lock();
            wait(&mut shell, LIT);
            let ask = |shell: &mut Shell<Screen>| {
                let mut called = 0;
                for _ in 0..12 {
                    open(shell, screen);
                    called += u32::from(shell.started().is_some());
                    wait(shell, 5000);
                }
                called
            };
            assert_eq!((ask(&mut shell), shell.is_lit()), (calls, false), "{screen:?}");
            // Nobody was there, and it still asks.
            wait(&mut shell, ALONE);
            assert_eq!(ask(&mut shell), calls, "{screen:?}");
            shell.down(Key::Back, shell.now);
            shell.up(Key::Back, shell.now);
            assert_eq!(ask(&mut shell), calls, "{screen:?}");
        }
    }

    #[test]
    fn what_wants_the_person_back_calls_through_the_lock() {
        let mut shell = shell(Screen::Home);
        shell.lock();
        open(&mut shell, Screen::Alarm);
        wait(&mut shell, 2900);
        assert_eq!((shell.light(), shell.is_waiting()), (Some(Color::Amber), true));
        shell.down(Key::Down, shell.now);
        assert_eq!((shell.light(), shell.is_waiting()), (None, true));
    }

    #[test]
    fn what_is_heard_is_said_over_the_work() {
        let mut shell = shell(Screen::Script);
        wait(&mut shell, 100);
        happen(&mut shell, |_| Change::Heard(Signal::Done));
        assert_eq!((shell.light(), shell.started()), (Some(Color::Green), Some(Signal::Done.pattern())));
        // Its light goes, that of the work is there again, and the work still ends in its time.
        wait(&mut shell, 600);
        assert_eq!(shell.light(), None);
        wait(&mut shell, 200);
        assert_eq!((shell.light(), shell.app), (None, Screen::Script));
        wait(&mut shell, 100);
        assert_eq!(shell.app, Screen::Finished);
    }

    #[test]
    fn an_ok_that_was_on_its_way_does_nothing_with_a_result() {
        for pressed_at in [60, 90, 120] {
            let mut shell = shell(Screen::Home);
            for now in (0..600).step_by(10) {
                shell.tick(now);
                if now == 100 {
                    open(&mut shell, Screen::Finished);
                }
                if now == pressed_at {
                    shell.down(Key::Ok, now);
                }
                if now == pressed_at + 50 {
                    shell.up(Key::Ok, now);
                }
            }
            assert_eq!(shell.app, Screen::Finished, "pressed at {pressed_at}");
        }
    }

    #[test]
    fn a_hold_is_not_for_what_changed_under_the_finger() {
        let mut shell = shell(Screen::Gate);
        shell.down(Key::Ok, 0);
        wait(&mut shell, 490);
        // The same gate by its name, with something else in it.
        open(&mut shell, Screen::Gate);
        wait(&mut shell, 1000);
        assert_eq!(shell.app, Screen::Gate);
    }

    #[test]
    fn a_hold_that_began_on_the_panel_is_not_for_what_is_behind_it() {
        let mut shell = shell(Screen::Gate);
        hold(&mut shell, Key::Back);
        // OK goes down before Back is up, which closes the panel.
        shell.down(Key::Back, 0);
        shell.down(Key::Ok, 60);
        shell.up(Key::Back, 90);
        wait(&mut shell, 1000);
        assert!(shell.panel.is_none() && shell.app == Screen::Gate);
    }

    #[test]
    fn a_question_ends_what_was_being_sent() {
        let mut shell = shell(Screen::Gate);
        shell.down(Key::Ok, 0);
        wait(&mut shell, 600);
        assert_eq!(shell.app, Screen::Sending);
        open(&mut shell, Screen::QuestionOverSending);
        shell.up(Key::Ok, 700);
        wait(&mut shell, 500);
        press(&mut shell, Key::Back);
        assert!(shell.app == Screen::Gate && shell.light().is_none());
    }

    #[test]
    fn a_hold_only_counts_from_when_the_picture_says_what_it_does() {
        let mut shell = shell(Screen::Late);
        wait(&mut shell, 800);
        shell.down(Key::Ok, 800);
        wait(&mut shell, 2000);
        assert_eq!(shell.app, Screen::Late);
        shell.up(Key::Ok, shell.now);
        shell.down(Key::Ok, shell.now);
        wait(&mut shell, 500);
        assert_eq!(shell.app, Screen::Sending);
    }

    #[test]
    fn what_wants_attention_is_quiet_after_any_key() {
        let mut shell = shell(Screen::Alarm);
        assert_eq!(shell.started(), Some(Signal::Attention.pattern()));
        assert_eq!((shell.started(), shell.light()), (None, Some(Color::Amber)));
        shell.down(Key::Back, 0);
        assert_eq!(shell.light(), None);
    }

    #[test]
    fn a_key_from_before_a_question_does_not_answer_it() {
        let mut shell = shell(Screen::Home);
        shell.down(Key::Ok, 0);
        wait(&mut shell, 490);
        open(&mut shell, Screen::Question);
        wait(&mut shell, 3000);
        assert_eq!(shell.app, Screen::Question);
        shell.up(Key::Ok, 3500);
        shell.down(Key::Ok, 4000);
        wait(&mut shell, 1000);
        assert_eq!(shell.app, Screen::Allowed);
    }

    #[test]
    fn the_mark_of_a_key_and_its_layer_stay_while_it_is_down() {
        let mut shell = shell(Screen::Layer);
        shell.down(Key::Up, 0);
        wait(&mut shell, 3000);
        assert_eq!(shell.app, Screen::Layer);
        shell.up(Key::Up, 3000);
        wait(&mut shell, 100);
        assert_eq!(shell.app, Screen::Other);
        // The next one was on its way to the layer that was there.
        for (at, after) in [(3150, Screen::Other), (3500, Screen::Pressed)] {
            shell.down(Key::Up, at);
            shell.up(Key::Up, at + 20);
            assert_eq!(shell.app, after);
        }
    }

    #[test]
    fn back_held_as_the_work_ends_still_opens_the_panel() {
        let mut shell = shell(Screen::Script);
        wait(&mut shell, 800);
        shell.down(Key::Back, 800);
        wait(&mut shell, 600);
        assert!(shell.app == Screen::Finished && shell.panel.is_some());
    }

    /// With real keys and a real settings row, which goes past the other hand on the way to portrait.
    #[test]
    fn turning_it_back_keeps_the_hand_that_holds_it() {
        fn tap(shell: &mut Shell<crate::System>, key: Key, length: u32) {
            let wait = |shell: &mut Shell<_>, time| (0..time).step_by(10).for_each(|_| shell.tick(shell.now + 10));
            wait(shell, 400);
            // Even the end of the key is for the way the picture was as it went down.
            let key = shell.settings.turn.pressed(key);
            shell.down(key, shell.now);
            wait(shell, length);
            shell.up(key, shell.now);
        }
        let turn = |shell: &mut Shell<crate::System>| {
            tap(shell, Key::Back, 600);
            tap(shell, Key::Down, 50);
            tap(shell, Key::Ok, 50);
            shell.settings.turn
        };
        // A key that stays down for long is still only one step.
        for (hand, key, steps, length) in [
            (Turn::Landscape, Key::Ok, 2, 50),
            (Turn::Landscape, Key::Right, 2, 900),
            (Turn::Landscape, Key::Left, 1, 50),
            (Turn::LeftHanded, Key::Ok, 1, 50),
            (Turn::LeftHanded, Key::Left, 2, 900),
        ] {
            let settings = Settings {
                language: Language::English,
                turn: hand,
                sideways: hand,
                sound: None,
                code: None,
                lock_after: None,
            };
            let mut shell = Shell::new(crate::System::new(), settings);
            tap(&mut shell, Key::Ok, 50);
            tap(&mut shell, Key::Down, 50);
            (0..steps).for_each(|_| tap(&mut shell, key, length));
            assert!(shell.settings.turn == Turn::Portrait, "{key:?} {steps}");
            let turns = [turn(&mut shell), turn(&mut shell), turn(&mut shell)];
            assert_eq!(turns, [hand, Turn::Portrait, hand], "{key:?} {steps}");
        }
    }
}
