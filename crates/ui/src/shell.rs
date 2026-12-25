// SPDX-License-Identifier: GPL-3.0-only

//! What is the same on every screen: what Back does when it is held, the quick panel, the lock, the signals, and which
//! touches count. A screen cannot forget any of it, because it does not do it: it says what it is like, in a
//! [`Nature`](crate::Nature), and only gets the touches that are meant for it. What each rule is for is in
//! docs/design/shell.md.

use oxiflipper_design::{
    Action, Begins, Canvas, Color, Content, Detail, Frame, Icon, Key, Line, List, Meaning, Moment, NamesRead, Needs,
    Pattern, Row, Signal, Status, Takes, Touch, Turn, View, step,
    system::{self, CLOSING, COMMAND, START},
};

use crate::{
    app::{App, Change, End, Says},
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

pub struct Settings {
    pub language: Language,
    pub turn: Turn,
    /// It was last used sideways with the keys on the left, to go back to that from portrait. It is saved with the
    /// others, so that a restart in portrait does not forget the hand.
    pub is_left_handed: bool,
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
    /// be taken back waits, too: see [`Guards::wake`](crate::guards::Guards::wake).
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

    /// Call it a hundred times a second while a key is down or a light is on, and never less than ten, with a clock
    /// that may go round.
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
        // The clock goes round, and no light comes back with it.
        self.lit = self.lit.filter(|_| self.is_lit());
        let is_on = |(pattern, since): &(Pattern, u32)| now.wrapping_sub(*since) < pattern.length();
        self.once = self.once.filter(is_on);
        self.saying = self.saying.filter(|saying| saying.0.lasts() || is_on(saying));
        let is_late = self.settings.lock_after.is_some_and(|after| now.wrapping_sub(self.used) >= after);
        if let Some(locked) = &mut self.locked {
            locked.tick(now);
        } else if is_late {
            self.lock_by_itself();
        }
    }

    /// Whether [`Shell::picture`] could have another one. Whoever has to wait for the display asks this before, and goes
    /// on with the keys meanwhile.
    pub fn is_due(&self) -> bool {
        self.is_new || self.is_old()
    }

    /// Whether what is there may no longer be so.
    fn is_old(&self) -> bool {
        // A locked device has little to say, until somebody gives the passcode.
        let is_idle = self.scene.is_none()
            && !self.fingers.keys.is_down()
            && self.locked.as_ref().is_some_and(|lock| !lock.is_asking());
        let pause = if is_idle { 10 * PAUSE } else { PAUSE };
        self.is_stale || self.now.wrapping_sub(self.drawn) >= pause || self.marks() != self.marked
    }

    /// The picture, when there is another one for the display.
    pub fn picture(&mut self) -> Option<&Frame> {
        self.is_stale |= self.is_old();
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
    /// as anything covers that screen, something happens to it that is not about the same work, or the key that it
    /// needs is up. Back takes it away as it goes down: who sees the wrong thing being typed does not wait for the key
    /// to come up.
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

    /// What OK does, and each arrow that sends or `commits`. In the order of [`Key::ALL`].
    fn meanings(&self) -> [Option<Meaning>; 6] {
        Key::ALL.map(|key| self.shown.as_ref().and_then(|shown| shown.meaning(key)))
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
        if matches!(change, Change::Opened | Change::Progress | Change::Heard(_)) {
            self.lit = Some(self.now);
        }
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
            Key::ALL
                .into_iter()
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
            self.settings.is_left_handed = turn == Turn::LeftHanded;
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
                    Turn::Portrait if self.settings.is_left_handed => Turn::LeftHanded,
                    Turn::Portrait => Turn::Landscape,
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
        let named = Key::ALL.map(|key| is_named(&key).then_some(key));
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
        (Key::ALL.map(|key| self.fingers.guards.is_too_early(key, self.now)), self.fingers.keys.armed())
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

#[cfg(test)]
mod tests;
