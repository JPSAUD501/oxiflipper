// SPDX-License-Identifier: GPL-3.0-only

extern crate std;

use std::boxed::Box;

use oxiflipper_design::{
    Axis, Graph, HOLD, Line, Message, Name, Pad, Picture, Progress, STEP, Value, Way, step, system::ASKING,
};
use oxiflipper_protocol::oxi::{ProblemCode, Request, TagUse};

use super::*;
use crate::{
    Code, Language, Needs,
    app::Nature,
    arrows::AtHome,
    settings::LockAfter,
    work::{Ending, NoWork},
};

mod pace;

/// What any of them sends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Sending;

impl Work for Sending {
    fn effect(&self) -> Effect {
        Effect::Sends
    }

    fn name(&self) -> &str {
        "test.send"
    }

    fn needs(&self) -> Needs {
        Needs::NOTHING
    }
}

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
    /// Somebody's own program.
    Mod,
}

impl App for Screen {
    type Work = Sending;
    type Found = NoWork;
    type Picture = &'static mut LentPicture;
    type Home = Box<AtHome>;

    fn at_home(&mut self) -> Box<AtHome> {
        Box::default()
    }

    fn work(&self) -> Option<Sending> {
        Some(Sending)
    }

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
        Nature { says, end, is_awaited: *self == Self::Script, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, _: &Settings, _: &Favorites) {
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
            return to.view("test", &View { action, ..View::new(name, Content::Message(message)) });
        }
        if *self == Self::Late {
            let draw = |canvas: &mut Canvas<'_>| {
                let send = Some(Action::hold("Send").sends().harmless());
                let action = if canvas.moment().age >= 1000 { send } else { None };
                let message = Message { picture: Picture::Icon(Icon::Card), heading: "", body: "", progress: None };
                View { action, ..View::new(Name("Test"), Content::Message(message)) }.draw(canvas);
            };
            return to.view("test", &View::new("", Content::Drawing(&draw)));
        }
        let action = match self {
            Self::Gate | Self::Sent => Action::hold("Send").sends().harmless(),
            Self::Question | Self::QuestionOverSending => Action::hold("Allow"),
            Self::Finished => Action::press("Save"),
            _ => Action::press("Open"),
        };
        let row = |_: usize, show: &mut dyn FnMut(Row<'_>)| show(Row::of(action));
        let list = List { count: 1, selected: 0, row: &row, empty: None };
        to.view("test", &View::new(Name("Test"), Content::Menu(list)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Device<'_>) -> Change {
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

    fn end(&mut self, _: &mut Device<'_>) -> Change {
        let change = if *self == Self::Layer { Change::Keys } else { Change::Opened };
        *self = match *self {
            Self::Sent => Self::Gate,
            Self::Script => Self::Finished,
            Self::Layer => Self::Other,
            screen => screen,
        };
        change
    }

    fn stop(&mut self, _: &mut Device<'_>) -> Change {
        *self = match *self {
            Self::QuestionOverSending => Self::Sending,
            Self::Sending | Self::Typing => Self::Gate,
            Self::Script => Self::Finished,
            _ => Self::Home,
        };
        Change::Returned
    }

    fn home(&mut self, _: &mut Device<'_>) {
        *self = Self::Home;
    }

    fn has_mod(&self) -> bool {
        *self == Self::Mod
    }

    fn close_mod(&mut self, _: &mut Device<'_>) {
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

/// It does not lock by itself.
fn settings(turn: Turn) -> Settings {
    let mut settings = Settings::new(Language::English, turn);
    settings.lock.after = LockAfter::Never;
    settings
}

fn shell(screen: Screen) -> Shell<Screen> {
    Shell::new(screen, Settings { sound: Some(true), ..settings(Turn::Landscape) })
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
    wait(&mut shell, SETTLE + STEP);
    let end = shell.draw();
    wait(&mut shell, 500);
    assert!(shell.draw() == end);
    wait(&mut shell, 200);
    // On one line it then rests with both of its ends.
    assert!(shell.draw() != end);
}

#[test]
fn a_mod_is_closed_from_the_panel_and_nothing_else_is() {
    for screen in [Screen::Mod, Screen::Other] {
        let mut shell = shell(screen);
        let before = shell.quick().count();
        hold(&mut shell, Key::Back);
        // It is the last row on a device that cannot turn itself off.
        press(&mut shell, Key::Up);
        press(&mut shell, Key::Ok);
        let is_closed = !shell.is_covered() && shell.app == Screen::Home;
        assert_eq!((is_closed, before), if screen == Screen::Mod { (true, 4) } else { (false, 3) }, "{screen:?}");
    }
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
    shell.settings.lock.after = LockAfter::Seconds10;
    // The work takes a second.
    wait(&mut shell, 10_900);
    assert!(shell.app == Screen::Finished && !shell.is_locked());
    shell.down(Key::Down, 10_900);
    wait(&mut shell, 1000);
    shell.up(Key::Down, 11_900);
    wait(&mut shell, 9900);
    assert!(!shell.is_locked());
    wait(&mut shell, 100);
    assert!(shell.is_locked() && shell.app == Screen::Finished);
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
    shell.settings.lock.after = LockAfter::Seconds10;
    wait(&mut shell, 9900);
    open(&mut shell, Screen::Question);
    // It came just before, and the person has all of the time to see it.
    wait(&mut shell, 600);
    assert!(!shell.is_locked() && shell.light() == Some(Color::White));
    wait(&mut shell, 10_300);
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
        shell.settings.vibration.ticks = false;
        hold(&mut shell, Key::Back);
        open(&mut shell, Screen::Question);
        assert!(shell.light().is_none() && shell.started().is_none());
        if is_locked_by_hand {
            press(&mut shell, Key::Ok);
        } else {
            shell.settings.lock.after = LockAfter::Seconds10;
            wait(&mut shell, 10_100);
        }
        assert!(shell.is_locked() && shell.started().is_some() && shell.light() == Some(Color::White));
    }
}

#[test]
fn the_display_goes_dark_before_it_locks_and_not_during_work() {
    let mut shell = shell(Screen::Home);
    shell.settings.lock.after = LockAfter::Minute;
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

#[test]
fn a_screen_that_comes_when_its_time_does_lights_the_display() {
    let mut shell = shell(Screen::Sent);
    shell.lit = None;
    wait(&mut shell, 1200);
    assert!(shell.app == Screen::Sent && !shell.is_lit());
    wait(&mut shell, 200);
    assert!(shell.app == Screen::Gate && shell.is_lit());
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
    type Work = Sending;
    type Found = NoWork;
    type Picture = &'static mut LentPicture;
    type Home = Box<AtHome>;

    fn at_home(&mut self) -> Box<AtHome> {
        Box::default()
    }

    fn work(&self) -> Option<Sending> {
        Some(Sending)
    }

    fn nature(&self) -> Nature {
        Nature { says: Says::Signal(Signal::Working), is_awaited: self.is_awaited, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, _: &Settings, _: &Favorites) {
        let number = Line::from_format(format_args!("{}.92", 300 + self.turns));
        let number = number.as_str();
        let action = Some(Action::press("Send").sends());
        let title = match self.shows {
            Shows::Graph => {
                let graph = Graph { number, unit: "MHz", samples: &[], threshold: 45, marks: None };
                return to.view("test", &View { action, ..View::new(Name("Room"), Content::Graph(graph)) });
            }
            Shows::Value => {
                let value = Value { number, facts: &[], state: "", is_off: false, sends: true, pressed: None };
                return to.view("test", &View { action, ..View::new(Name("Room"), Content::Value(value)) });
            }
            Shows::Title => {
                let message =
                    Message { picture: Picture::Icon(Icon::Card), heading: "Playing", body: "", progress: None };
                let action = Some(Action::press("Save"));
                return to.view("test", &View { action, ..View::new(number, Content::Message(message)) });
            }
            Shows::Row => "Near",
        };
        let row = |_: usize, show: &mut dyn FnMut(Row<'_>)| {
            let delete = Action::hold("Delete");
            show(Row::new(Name("Keyboard"), delete).detail(Detail::News(number.into())));
        };
        to.view("test", &View::new(title, Content::List(List { count: 1, selected: 0, row: &row, empty: None })));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Device<'_>) -> Change {
        self.presses += usize::from(matches!(touch, Touch::Press(key) if key != Key::Ok));
        self.holds += usize::from(is_ok);
        Change::Stay
    }

    fn end(&mut self, _: &mut Device<'_>) -> Change {
        Change::Stay
    }

    fn stop(&mut self, _: &mut Device<'_>) -> Change {
        self.stops += 1;
        Change::Stay
    }

    fn home(&mut self, _: &mut Device<'_>) {}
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
        let mut shell =
            Shell::new(Ticking { is_awaited: false, turns: 0, shows, presses: 0, stops: 0, holds: 0 }, settings(turn));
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
                            Shows::Row => [Change::Stay, Change::Progress, Change::Heard(Signal::Done)][app.turns % 3],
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
    shell.settings.lock.after = LockAfter::Minute;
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
    type Work = Sending;
    type Found = NoWork;
    type Picture = &'static mut LentPicture;
    type Home = Box<AtHome>;

    fn at_home(&mut self) -> Box<AtHome> {
        Box::default()
    }

    fn work(&self) -> Option<Sending> {
        Some(Sending)
    }

    fn nature(&self) -> Nature {
        Nature::STILL
    }

    fn show(&self, to: &mut Shown<'_>, _: &Settings, _: &Favorites) {
        let pad = Pad {
            vertical: Axis::Adjust("Volume"),
            horizontal: Axis::Adjust("Channel"),
            center: Action::press("OK").sends(),
            pressed: None,
        };
        to.view("test", &View::new(Name("TV"), Content::Pad(pad)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Device<'_>) -> Change {
        if !is_ok && !matches!(touch, Touch::Press(_) | Touch::Repeat(_)) {
            return Change::Stay;
        }
        self.0 += 1;
        Change::Sent
    }

    fn end(&mut self, _: &mut Device<'_>) -> Change {
        Change::Stay
    }

    fn stop(&mut self, _: &mut Device<'_>) -> Change {
        Change::Stay
    }

    fn home(&mut self, _: &mut Device<'_>) {}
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
                commands += u32::from(remote.order(|_| Some(1)).is_some());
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
            all += u32::from(remote.order(|_| Some(1)).is_some()) + wait(&mut remote, gap);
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
    shell.settings.lock.after = LockAfter::Seconds10;
    for _ in 0..4 {
        wait(&mut shell, 5000);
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
    wait(&mut shell, 3000);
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
    assert_eq!(shell.light(), Some(Color::Blue));
    wait(&mut shell, 200);
    assert_eq!((shell.light(), shell.app), (Some(Color::Blue), Screen::Script));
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

/// Who may send, and how each one is told apart afterwards.
#[test]
fn the_permit_comes_from_whoever_did_it() {
    let by =
        |shell: &mut Shell<Screen>| shell.order(|_| Some(1)).and_then(|order| order.permit).map(|permit| permit.by());
    let mut held = shell(Screen::Gate);
    held.down(Key::Ok, 0);
    assert_eq!(by(&mut held), None);
    wait(&mut held, 600);
    assert_eq!(by(&mut held), Some(By::Person));
    // It is one for each time that somebody does it.
    assert_eq!(by(&mut held), None);
    assert!(held.wants(1));
    held.up(Key::Ok, held.now);
    assert!(!held.wants(1));

    let mut chosen = shell(Screen::Gate);
    let revision = chosen.revision();
    assert_eq!(chosen.choose(revision, 1), Ok(()));
    assert_eq!(by(&mut chosen), Some(By::Agent));

    // An event is nobody.
    let mut idle = shell(Screen::Gate);
    happen(&mut idle, |_| Change::Sent);
    assert_eq!(by(&mut idle), None);
}

#[test]
fn a_command_that_nobody_took_is_not_sent_later() {
    let mut remote = Shell::new(Remote(0), shell(Screen::Home).settings);
    remote.tick(1000);
    remote.down(Key::Up, 1000);
    assert!(remote.order(|_| Some(1)).is_some_and(|order| order.permit.is_some()));
    remote.up(Key::Up, 1050);
    remote.tick(2000);
    remote.down(Key::Up, 2000);
    happen(&mut remote, |_| Change::Moved);
    assert!(remote.order(|_| Some(1)).is_none());
}

/// The one before still goes out. The next key is not lost by that, nor by how it ends.
#[test]
fn a_command_waits_for_the_one_before() {
    let mut remote = Shell::new(Remote(0), shell(Screen::Home).settings);
    // Whoever runs it asks after every key, and has room for this one when `number` is there.
    let press = |remote: &mut Shell<Remote>, key, number| {
        remote.tick(remote.now + 1000);
        remote.down(key, remote.now);
        let is_given = remote.order(|_| number).is_some();
        remote.up(key, remote.now + 50);
        is_given
    };
    assert!(press(&mut remote, Key::Up, Some(1)));
    assert!(!press(&mut remote, Key::Down, None));
    remote.tick(remote.now + 10);
    assert!(remote.order(|_| None).is_none());
    assert!(remote.tell(1, Told::Over(Ending::Done)));
    assert!(remote.order(|_| Some(2)).is_some_and(|order| order.number == 2 && order.permit.is_some()));
    // It is over, whatever is said of it.
    assert!(!remote.tell(1, Told::Over(Ending::Done)));
}

/// It writes a tag when somebody presses OK, for as long as that takes.
struct Writer {
    is_writing: bool,
    /// What its screen says while it writes.
    says: Says,
}

impl Writer {
    const fn new(says: Says) -> Self {
        Self { is_writing: false, says }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Writing;

impl Work for Writing {
    fn effect(&self) -> Effect {
        Effect::WritesTag
    }

    fn name(&self) -> &str {
        "test.write"
    }

    fn needs(&self) -> Needs {
        Needs::NOTHING
    }
}

impl App for Writer {
    type Work = Writing;
    type Found = NoWork;
    type Picture = &'static mut LentPicture;
    type Home = Box<AtHome>;

    fn at_home(&mut self) -> Box<AtHome> {
        Box::default()
    }

    fn work(&self) -> Option<Writing> {
        self.is_writing.then_some(Writing)
    }

    fn nature(&self) -> Nature {
        let says = if self.is_writing { self.says } else { Says::Nothing };
        Nature { says, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, _: &Settings, _: &Favorites) {
        let action = if self.is_writing { Action::press("Look") } else { Action::press("Write").commits() };
        let row = |_: usize, show: &mut dyn FnMut(Row<'_>)| show(Row::of(action));
        to.view("test", &View::new("Tag", Content::Menu(List { count: 1, selected: 0, row: &row, empty: None })));
    }

    fn touch(&mut self, _: Touch, is_ok: bool, _: &mut Device<'_>) -> Change {
        if self.is_writing || !is_ok {
            return Change::Moved;
        }
        self.is_writing = true;
        Change::Opened
    }

    fn end(&mut self, _: &mut Device<'_>) -> Change {
        Change::Stay
    }

    fn stop(&mut self, _: &mut Device<'_>) -> Change {
        self.is_writing = false;
        Change::Returned
    }

    fn home(&mut self, _: &mut Device<'_>) {
        self.is_writing = false;
    }
}

/// The job before may take long to end, and the person goes on using the keys.
#[test]
fn a_screen_that_says_it_writes_does_or_ends() {
    for key in Key::ALL {
        let mut writer = Shell::new(Writer::new(Says::Signal(Signal::Working)), shell(Screen::Home).settings);
        writer.tick(1000);
        for key in [Key::Ok, key] {
            writer.down(key, writer.now);
            assert!(writer.order(|_| None).is_none());
            writer.up(key, writer.now + 50);
            writer.tick(writer.now + 1000);
        }
        let is_begun = writer.order(|_| Some(1)).is_some_and(|order| order.permit.is_some());
        assert_eq!((is_begun, writer.app().is_writing), (key != Key::Back, key != Key::Back), "{key:?}");
    }
    // No touch began this one.
    let mut writer = Shell::new(Writer::new(Says::Signal(Signal::Working)), shell(Screen::Home).settings);
    happen(&mut writer, |app| {
        app.is_writing = true;
        Change::Opened
    });
    writer.tick(10);
    assert_eq!((writer.order(|_| Some(1)).is_none(), writer.app().is_writing), (true, false));
}

/// A saved card. One work opens its file, and the next one is the card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Saved {
    Closed,
    Wants(Step),
    Broken,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    Open,
    Use,
    /// It is stronger than what anybody asked for.
    Write,
}

impl Work for Step {
    fn effect(&self) -> Effect {
        match self {
            Self::Open => Effect::Reads,
            Self::Use => Effect::Sends,
            Self::Write => Effect::WritesTag,
        }
    }

    fn name(&self) -> &str {
        "test.step"
    }

    fn needs(&self) -> Needs {
        Needs::NOTHING
    }
}

impl App for Saved {
    type Work = Step;
    /// What comes after the file is open.
    type Found = Step;
    type Picture = &'static mut LentPicture;
    type Home = Box<AtHome>;

    fn at_home(&mut self) -> Box<AtHome> {
        Box::default()
    }

    fn work(&self) -> Option<Step> {
        if let Self::Wants(step) = *self { Some(step) } else { None }
    }

    fn nature(&self) -> Nature {
        let is_at_work = self.work().is_some();
        let says = if is_at_work { Says::Signal(Signal::Sending) } else { Says::Nothing };
        Nature { says, is_one_job: is_at_work, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, _: &Settings, _: &Favorites) {
        let action = if *self == Self::Closed { Action::press("Use").sends() } else { Action::press("Look") };
        let row = |_: usize, show: &mut dyn FnMut(Row<'_>)| show(Row::of(action));
        to.view("test", &View::new(Name("Fox"), Content::Menu(List { count: 1, selected: 0, row: &row, empty: None })));
    }

    fn touch(&mut self, _: Touch, is_ok: bool, _: &mut Device<'_>) -> Change {
        if *self != Self::Closed || !is_ok {
            return Change::Stay;
        }
        *self = Self::Wants(Step::Open);
        Change::Opened
    }

    fn end(&mut self, _: &mut Device<'_>) -> Change {
        Change::Stay
    }

    fn stop(&mut self, _: &mut Device<'_>) -> Change {
        *self = Self::Closed;
        Change::Returned
    }

    fn home(&mut self, _: &mut Device<'_>) {
        *self = Self::Closed;
    }

    fn heard(&mut self, _: &Step, told: Told<Step>, _: &mut Device<'_>) -> Change {
        *self = match told {
            Told::Found(next) => Self::Wants(next),
            Told::Over(Ending::Failed(_)) => Self::Broken,
            _ => return Change::Stay,
        };
        Change::Opened
    }

    fn ask(&mut self, _: &Request<'_>, _: &mut Device<'_>) -> Result<Change, ProblemCode> {
        *self = Self::Wants(Step::Open);
        Ok(Change::Opened)
    }
}

/// A saved card that a key or a program wants to use, with the work that opens it. The first number is 1.
fn opened(is_by_name: bool) -> Shell<Saved> {
    let mut saved = Shell::new(Saved::Closed, shell(Screen::Home).settings);
    saved.tick(10);
    saved.tick(1000);
    let order = if is_by_name {
        let request = Request::TagUse(TagUse { path: "/ext/nfc/Fox.nfc", ..TagUse::default() });
        saved.ask(1, &request, None).ok()
    } else {
        saved.down(Key::Ok, 1000);
        saved.up(Key::Ok, 1050);
        saved.order(|_| Some(1))
    };
    let order = order.expect("it opens the file first");
    assert_eq!((order.number, order.work, order.permit.is_some()), (1, Step::Open, false));
    saved
}

#[test]
fn what_was_asked_for_goes_on_after_the_file_is_open() {
    for is_by_name in [false, true] {
        let mut saved = opened(is_by_name);
        assert!(saved.is_unfinished(1));
        saved.tell(1, Told::Found(Step::Use));
        saved.tell(1, Told::Over(Ending::Done));
        assert_eq!(saved.is_unfinished(1), is_by_name, "only a program waits for the end of it all");
        saved.tick(1100);
        // Whoever runs it has a new number for it, and to a program it is still what it asked for.
        let order = saved.order(|_| Some(2)).expect("the card is used");
        assert_eq!((order.number, order.work, order.permit.is_some()), (2 - u32::from(is_by_name), Step::Use, true));
        saved.tell(order.number, Told::Over(Ending::Done));
        saved.tick(1200);
        assert!(!saved.is_unfinished(order.number));
        assert!(saved.order(|_| Some(3)).is_none(), "it is used once");
    }
}

#[test]
fn nothing_stronger_than_what_was_asked_for_comes_after_it() {
    for is_by_name in [false, true] {
        let mut saved = opened(is_by_name);
        saved.tell(1, Told::Found(Step::Write));
        saved.tell(1, Told::Over(Ending::Done));
        saved.tick(1100);
        assert!(saved.order(|_| Some(2)).is_none_or(|order| order.permit.is_none()));
    }
}

#[test]
fn what_comes_after_the_file_does_not_begin_when_it_is_broken_or_after_back() {
    for is_by_name in [false, true] {
        let mut saved = opened(is_by_name);
        saved.tell(1, Told::Over(Ending::Failed(ProblemCode::Damaged)));
        assert!(!saved.is_unfinished(1));
        assert!(saved.order(|_| Some(2)).is_none());

        let mut saved = opened(is_by_name);
        saved.tell(1, Told::Found(Step::Use));
        saved.tell(1, Told::Over(Ending::Done));
        saved.down(Key::Back, 1100);
        saved.up(Key::Back, 1150);
        assert!(saved.order(|_| Some(2)).is_none());
        assert_eq!((*saved.app(), saved.is_unfinished(1)), (Saved::Closed, false));
    }
}

/// What breaks when it stops halfway does not break when it never began.
#[test]
fn what_cannot_be_stopped_does_not_begin_after_back() {
    let mut writer = Shell::new(Writer::new(Says::Critical), shell(Screen::Home).settings);
    writer.tick(1000);
    assert_eq!(writer.press_key(0, Key::Ok, false), Ok(()));
    assert!(writer.order(|_| None).is_none());
    writer.down(Key::Back, 1100);
    assert_eq!((writer.order(|_| Some(1)).is_none(), writer.app().is_writing), (true, false));
}

/// A list that is longer than what a program reads at once.
struct Rows {
    names: [&'static str; 40],
    selected: usize,
}

impl App for Rows {
    type Work = NoWork;
    type Found = NoWork;
    type Picture = &'static mut LentPicture;
    type Home = Box<AtHome>;

    fn at_home(&mut self) -> Box<AtHome> {
        Box::default()
    }

    fn work(&self) -> Option<NoWork> {
        None
    }

    fn nature(&self) -> Nature {
        Nature::STILL
    }

    fn show(&self, to: &mut Shown<'_>, _: &Settings, _: &Favorites) {
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| show(Row::new(self.names[at], Action::press("Open")));
        let list = List { count: self.names.len(), selected: self.selected, row: &row, empty: None };
        to.view("test", &View::new("Rows", Content::List(list)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Device<'_>) -> Change {
        if is_ok {
            self.names[self.selected] = "Opened";
            return Change::Opened;
        }
        self.selected = step(self.selected, self.names.len(), touch);
        Change::Moved
    }

    fn end(&mut self, _: &mut Device<'_>) -> Change {
        Change::Stay
    }

    fn stop(&mut self, _: &mut Device<'_>) -> Change {
        Change::Stay
    }

    fn home(&mut self, _: &mut Device<'_>) {}
}

#[test]
fn a_program_chooses_nothing_that_changed_since_it_read_it() {
    let rows = || Shell::new(Rows { names: ["Same"; 40], selected: 20 }, shell(Screen::Home).settings);
    let mut same = rows();
    let revision = same.look(0).revision();
    assert_eq!(same.look(30).revision(), revision, "to read further down makes it no other screen");
    assert_eq!(same.choose(revision, 3), Ok(()));
    assert_eq!(same.app.names[2], "Opened");

    // It is neither on the part that was read last nor the selected one.
    let mut other = rows();
    let revision = other.look(0).revision();
    other.look(30);
    happen(&mut other, |rows| {
        rows.names[2] = "Other";
        Change::Stay
    });
    assert_eq!(other.choose(revision, 3), Err(ProblemCode::Changed));
}

#[test]
fn a_person_comes_before_a_program() {
    let press = |shell: &mut Shell<Screen>, revision| shell.press_key(revision, Key::Ok, true);
    let mut free = shell(Screen::Gate);
    let revision = free.revision();

    let mut locked = shell(Screen::Gate);
    locked.lock();
    assert_eq!(press(&mut locked, 0), Err(ProblemCode::Locked));

    // The answer is the person's, also when the program says that it read the question.
    let mut asked = shell(Screen::Question);
    let question = asked.revision();
    assert_eq!(press(&mut asked, question), Err(ProblemCode::Refused));
    assert_eq!(asked.app, Screen::Question);

    let mut busy = shell(Screen::Gate);
    busy.down(Key::Up, 0);
    assert_eq!(press(&mut busy, 0), Err(ProblemCode::Busy));
    busy.up(Key::Up, 100);
    assert_eq!(press(&mut busy, 0), Ok(()));

    // What it read is not there any more.
    open(&mut free, Screen::Home);
    assert_eq!(press(&mut free, revision), Err(ProblemCode::Changed));
}

#[test]
fn back_stops_the_program_and_keeps_it_out_for_a_while() {
    let mut shell = shell(Screen::Gate);
    assert_eq!(shell.press_key(0, Key::Ok, true), Ok(()));
    assert!(shell.order(|_| Some(1)).is_some());
    press(&mut shell, Key::Back);
    assert!(!shell.wants(1));
    assert_eq!(shell.press_key(0, Key::Ok, true), Err(ProblemCode::StoppedByPerson));
    wait(&mut shell, 9_000);
    assert_eq!(shell.press_key(0, Key::Down, false), Err(ProblemCode::StoppedByPerson));
    // Nobody has to do anything for it to go on.
    wait(&mut shell, 1_500);
    assert_eq!(shell.press_key(0, Key::Down, false), Ok(()));
}

/// A program that locks the device does not take the key of the lock away.
#[test]
fn a_program_that_locks_the_device_leaves_back_to_the_person() {
    let mut shell = shell(Screen::Home);
    shell.settings.code = Code::new(&[Key::Up, Key::Down, Key::Up, Key::Down]);
    assert_eq!(shell.press_key(0, Key::Back, true), Ok(()));
    // The first row of the panel is the lock.
    assert_eq!(shell.press_key(0, Key::Ok, false), Ok(()));
    assert!(shell.is_locked());
    [Key::Back, Key::Up, Key::Down, Key::Up, Key::Down].into_iter().for_each(|key| press(&mut shell, key));
    assert!(!shell.is_locked());
}

#[test]
fn what_a_computer_types_counts_as_use_until_back_stops_the_program() {
    let mut shell = shell(Screen::Home);
    shell.settings.lock.after = LockAfter::Minute;
    wait(&mut shell, 40_000);
    assert!(!shell.is_lit());
    assert_eq!(shell.press_key(0, Key::Down, false), Ok(()));
    assert!(shell.is_lit() && shell.unused_for() == 0);
    wait(&mut shell, 40_000);
    let now = shell.now;
    shell.typed(now);
    assert!(shell.is_lit());
    wait(&mut shell, 40_000);
    assert!(!shell.is_locked());

    assert_eq!(shell.press_key(0, Key::Down, false), Ok(()));
    press(&mut shell, Key::Back);
    wait(&mut shell, 1000);
    let (now, unused_for) = (shell.now, shell.unused_for());
    shell.typed(now);
    assert_eq!(shell.unused_for(), unused_for);
}

/// A program that reads the screen again and again has to know when it says something new, and only then.
#[test]
fn a_screen_has_a_new_number_when_it_says_something_else() {
    let mut shell = shell(Screen::Named);
    let first = shell.look(0).revision();
    // The name goes by, and says the same.
    wait(&mut shell, 5000);
    assert_eq!(shell.revision(), first);
    open(&mut shell, Screen::Gate);
    let second = shell.revision();
    assert!(second > first);
    // To go back to it is one more change.
    open(&mut shell, Screen::Named);
    assert!(shell.revision() > second);
}

/// Two people do the same at the same time, and only one of them wants to see how a picture becomes the next.
#[test]
fn a_key_does_the_same_whatever_is_moving() {
    const SCREENS: [Screen; 7] = [
        Screen::Home,
        Screen::Gate,
        Screen::Script,
        Screen::Question,
        Screen::Finished,
        Screen::Named,
        Screen::NamedForGood,
    ];
    let mut seed = 1_u32;
    let mut below = move |most: u32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) % most
    };
    let (mut moved, mut turned) = (0, 0);
    for round in 0..400 {
        let mut shells = [Motion::Full, Motion::Less].map(|motion| {
            let mut settings = settings(Turn::ALL[round % Turn::ALL.len()]);
            settings.display.motion = motion;
            settings.code = Code::new(&[Key::Up; Code::SHORTEST]).filter(|_| round % 2 == 0);
            let mut shell = Shell::new(SCREENS[round % SCREENS.len()], settings);
            shell.has = Has { turn_off: false, volume: true, light: true, bluetooth: true };
            shell.start_up(0);
            shell
        });
        let mut shown = [None, None];
        for _ in 0..40 {
            let (does, key, pause) = (below(12), Key::ALL[below(6) as usize], below(20) * 10);
            let down_for = if does < 3 { HOLD } else { below(8) * 10 };
            for (shell, shown) in shells.iter_mut().zip(&mut shown) {
                let mut wait = |shell: &mut Shell<Screen>, milliseconds: u32| {
                    for _ in 0..milliseconds / 10 {
                        *shown = shell.picture().cloned().or(shown.take());
                        shell.tick(shell.now + 10);
                    }
                };
                match does {
                    0 => {
                        _ = shell.happened(|app| {
                            *app = SCREENS[key as usize];
                            Change::Opened
                        })
                    }
                    1 => shell.lock(),
                    _ => {
                        // Who holds a key wants the panel.
                        let key = if does == 2 { Key::Back } else { key };
                        shell.down(key, shell.now);
                        wait(shell, down_for);
                        shell.up(key, shell.now);
                    }
                }
                // The state is compared on the way, and the picture at its end.
                wait(shell, pause);
            }
            let [full, less] = &shells;
            let state = |shell: &Shell<Screen>| {
                (shell.app, shell.panel, shell.is_locked(), shell.settings.turn, shell.light(), shell.revision)
            };
            assert_eq!(state(full), state(less), "{round}");
            assert!(full.meanings() == less.meanings(), "{round}");
            moved += u32::from(shown[0] != shown[1]);
            turned += u32::from(full.settings.turn != Turn::ALL[round % Turn::ALL.len()]);
        }
        for (shell, shown) in shells.iter_mut().zip(&mut shown) {
            // The longest name went by, and a passcode is taken again.
            for _ in 0..20_000 {
                *shown = shell.picture().cloned().or(shown.take());
                if shell.next_picture().is_none() {
                    break;
                }
                shell.tick(shell.now + 10);
            }
            assert!(shell.next_picture().is_none(), "{round}: the display is left alone at the end");
            assert!(*shown == Some(shell.draw()), "{round}: the last picture is the one at rest");
        }
        assert!(shown[0] == shown[1], "{round}");
    }
    assert!(moved > 1000 && turned > 0, "{moved} and {turned}: most keys came while something moved");
}

/// The light goes with the cover, unless something else wants it.
#[test]
fn the_light_goes_off_once_the_cover_is_down() {
    let covered = |slides: bool| {
        let mut shell = shell(Screen::Home);
        (shell.settings.display.motion, shell.settings.lock_shows.slides) = (Motion::Full, slides);
        wait(&mut shell, 100);
        shell.lock();
        shell
    };
    let mut down = covered(true);
    assert!(down.is_locked() && down.is_lit());
    wait(&mut down, Way::Shut.lasts() + 10);
    assert!(!down.is_lit());
    down.down(Key::Back, down.now + 10);
    assert!(down.is_lit());

    // It is there at once for who wants that.
    assert!(!covered(false).is_lit());

    // Something that calls the person keeps the light.
    let mut called = covered(true);
    open(&mut called, Screen::Question);
    wait(&mut called, 1000);
    assert!(called.is_locked() && called.is_lit());

    // One that locks in the dark does not light for it.
    let mut dark = shell(Screen::Home);
    wait(&mut dark, LIT + 100);
    dark.lock();
    assert!(!dark.is_lit());
}
