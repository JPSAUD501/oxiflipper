// SPDX-License-Identifier: GPL-3.0-only

//! Whole talks of a phone with the device, message by message. The link, the shell and the areas are what runs on the
//! device, and what the messages look like comes from the crate that a computer uses. Only the work is made up: it finds
//! what the test says that is on the card.

use oxiflipper_area_ibutton as ibutton;
use oxiflipper_area_infrared::{self as infrared, State, What};
use oxiflipper_area_nfc as nfc;
use oxiflipper_area_subghz as subghz;
use oxiflipper_catalog::{Found, Work};
use oxiflipper_client::{
    pb::{CommandStatus, Empty, Main, main::Content},
    pb_app::{self as app, AppState},
};
use oxiflipper_design::{Key, Line, Text, Turn};
use oxiflipper_files::Place;
use oxiflipper_ibutton::{Dallas, Rom};
use oxiflipper_led::{Led, Step};
use oxiflipper_link::{Area, Areas, Decision, End, Link, MOST_PAIRINGS, Manners, SessionId, Todo};
use oxiflipper_ports::{
    Barred,
    codes::{Code, Extra, Pace, Protocol, Secret},
};
use oxiflipper_pretend::Heap;
use oxiflipper_protocol::oxi::{ActorWay, ProblemCode};
use oxiflipper_storage::Stamp;
use oxiflipper_subghz::Engine;
use oxiflipper_ui::{Condition, Ending, Language, Order, Settings, Shell, Told, Work as _};
use oxiflipper_ultralight::Model;
use prost::Message as _;

type System = oxiflipper_catalog::System<Heap>;

const TV: &str = "/ext/infrared/TV.ir";
const GATE: &str = "/ext/subghz/Gate.sub";
const DOOR: &str = "/ext/ibutton/Door.ibtn";
const BADGE: &str = "/ext/nfc/Badge.nfc";
/// The device cannot be this one.
const BANK: &str = "/ext/nfc/Bank.nfc";
const OK: &str = "OK";
const REFUSED: &str = "ERROR_APP_CMD_ERROR";
const NOT_RUNNING: &str = "ERROR_APP_NOT_RUNNING";

struct Flipper {
    link: Link<'static, 2>,
    shell: Shell<System>,
    led: Led,
    now: u64,
    /// The work that goes on.
    going: Option<Order<Work>>,
    /// What is on the air or on the pins now, and all that was.
    acts: Option<String>,
    acted: Vec<String>,
    /// The question that waits for the person.
    question: Option<u32>,
    /// The next one that sends is refused like this.
    barred: Option<Barred>,
    /// The file is there, and what the next one that sends finds in it is no signal.
    is_damaged: bool,
    /// One that sends once takes this long, in milliseconds.
    takes: u64,
    until: u64,
}

impl Flipper {
    fn new() -> Self {
        let areas = Areas::NONE.with(Area::Apps);
        let mut shell = Shell::of_scene(System::default(), Settings::new(Language::English, Turn::Landscape));
        shell.condition = Some(Condition { time: Text::of("14:32"), battery: Some(78), ..Condition::default() });
        Self {
            link: Link::new(Box::leak(Box::default()), areas, [None; MOST_PAIRINGS], 7),
            shell,
            led: Led::new(),
            now: 0,
            going: None,
            acts: None,
            acted: Vec::new(),
            question: None,
            barred: None,
            is_damaged: false,
            takes: 0,
            until: 0,
        }
    }

    fn connect(&mut self) -> SessionId {
        self.link.open(ActorWay::Usb, Manners { asks: true, works_locked: false }).expect("a free place")
    }

    /// With a phone that the person let in.
    fn with_phone() -> (Self, SessionId) {
        let mut flipper = Self::new();
        let phone = flipper.connect();
        assert!(flipper.say(phone, status()).is_empty(), "the person is asked first");
        flipper.decide(Decision::Yes([7; 16]));
        assert_eq!(flipper.heard(phone), ["free"]);
        (flipper, phone)
    }

    fn decide(&mut self, decision: Decision) {
        self.link.decide(self.question.take().expect("it asks"), decision);
        self.wait(100);
    }

    /// Sends it, and gives all that comes back in the next half second.
    fn say(&mut self, id: SessionId, content: Content) -> Vec<String> {
        let main = Main { command_id: 5, content: Some(content), ..Main::default() };
        let bytes = main.encode_length_delimited_to_vec();
        assert_eq!(self.link.feed(id, &bytes), bytes.len());
        self.wait(500);
        self.heard(id)
    }

    fn heard(&mut self, id: SessionId) -> Vec<String> {
        let (mut bytes, mut packet) = (Vec::new(), [0; 64]);
        loop {
            let length = self.link.take(id, &mut packet);
            bytes.extend_from_slice(&packet[..length]);
            if length == 0 {
                break;
            }
            self.run();
        }
        let (mut rest, mut heard) = (bytes.as_slice(), Vec::new());
        while !rest.is_empty() {
            let main = Main::decode_length_delimited(&mut rest).expect("a message");
            let status = main.command_status();
            let is_answer = main.command_id == 5;
            heard.push(match main.content {
                Some(Content::Empty(Empty {})) if is_answer => status.as_str_name().to_owned(),
                Some(Content::AppStateResponse(state)) if !is_answer => match state.state() {
                    AppState::AppStarted => "started".into(),
                    AppState::AppClosed => "closed".into(),
                },
                Some(Content::AppLockStatusResponse(status)) => if status.locked { "locked" } else { "free" }.into(),
                Some(Content::AppGetErrorResponse(error)) => format!("{} {}", error.code, error.text),
                other => panic!("{status:?} {other:?}"),
            });
            assert!(status == CommandStatus::Ok || is_answer);
        }
        heard
    }

    fn wait(&mut self, milliseconds: u64) {
        for _ in 0..milliseconds / 10 {
            self.now += 10;
            self.shell.tick(self.now as u32);
            self.run();
        }
    }

    /// A Back that stopped a program did what it was there for.
    fn press(&mut self, key: Key) {
        if key != Key::Back || !self.link.stop(self.now) {
            self.shell.down(key, self.now as u32);
            self.run();
            self.shell.up(key, self.now as u32);
        }
        self.wait(500);
    }

    /// Does all that there is to do now, as whoever joins them on the device does.
    fn run(&mut self) {
        self.link.set_locked(self.shell.is_locked());
        loop {
            loop {
                match self.link.next(self.now) {
                    Todo::Nothing => break,
                    Todo::Do => {
                        let step = Step::of(&self.link.heard()).expect("nothing else is asked for");
                        let ticket = self.link.ticket();
                        self.link.done();
                        self.led.hear(ticket, step, self.now, &mut self.link, &mut self.shell);
                    }
                    Todo::Stop(_) => _ = self.shell.stop(self.link.number()),
                    Todo::LeaveApp => self.led.leave(&mut self.link, &mut self.shell),
                    Todo::Ask => self.question = Some(self.link.question().number),
                    Todo::AskNoMore => self.question = None,
                    Todo::Close => {}
                    other => panic!("nobody asked for this: {other:?}"),
                }
            }
            if let Some(order) = self.going.take_if(|order| !self.shell.wants(order.number)) {
                self.end(&order, Ending::Stopped);
            }
            if self.acts.is_some()
                && self.until <= self.now
                && let Some(order) = self.going.take()
            {
                self.end(&order, Ending::Done);
            }
            if self.going.is_some() {
                return;
            }
            let order = self.led.order(self.now, &mut self.link, &mut self.shell);
            let Some(order) = order.and_then(|order| self.shell.whole(order).ok()) else { return };
            match self.begin(&order) {
                Some(ending) => self.end(&order, ending),
                None => self.going = Some(order),
            }
        }
    }

    fn end(&mut self, order: &Order<Work>, ending: Ending) {
        self.acts = None;
        self.shell.tell(order.number, Told::Over(ending));
        if self.shell.is_unfinished(order.number) {
            return;
        }
        let end = match ending {
            Ending::Done => End::Done,
            Ending::Stopped => End::Stopped,
            Ending::Failed(code) => End::Failed(code),
        };
        self.link.end(order.number, end, &self.shell.found());
        self.led.told(order.number, Some(ending), self.now, &mut self.link, &mut self.shell);
    }

    /// Goes on with what sends or is a key, until nobody wants it or until its time.
    fn act(&mut self, order: &Order<Work>, what: String, takes: Option<u64>) -> Option<Ending> {
        assert!(order.permit.is_some(), "nothing goes out without it");
        self.acted.push(what.clone());
        (self.acts, self.until) = (Some(what), takes.map_or(u64::MAX, |takes| self.now + takes));
        self.shell.tell(order.number, Told::Progress { done: 0, total: 0 });
        self.link.progress(order.number, 0, 0);
        self.led.told(order.number, None, self.now, &mut self.link, &mut self.shell);
        None
    }

    /// Gives how it ended, when it is over at once.
    fn begin(&mut self, order: &Order<Work>) -> Option<Ending> {
        let missing = Some(Ending::Failed(ProblemCode::NotFound));
        let Self { shell, .. } = self;
        let mut tell = |found| _ = shell.tell(order.number, Told::Found(found));
        match &order.work {
            Work::Home(oxiflipper_area_home::Work::Things) => {
                tell(Found::Home(oxiflipper_area_home::Found::Things(false)));
            }
            Work::Home(_) => tell(Found::Home(oxiflipper_area_home::Found::Row(oxiflipper_area_home::Seen::Count(0)))),
            Work::Infrared(infrared::Work::Open { path }) => {
                if path.as_str() != TV {
                    return missing;
                }
                for name in ["Power", "Mute"] {
                    let (name, place) = (Line::of(name), Place::START);
                    tell(Found::Infrared(infrared::Found::Key { name, place, state: State::Known }));
                }
            }
            Work::Infrared(infrared::Work::Send { what: What::Named { path, name }, how, .. }) => {
                assert_eq!(path.as_str(), TV);
                let button = match name.as_str() {
                    "Power" | "#1" => "Power",
                    "Mute" | "#2" => "Mute",
                    _ => return missing,
                };
                if core::mem::take(&mut self.is_damaged) {
                    return Some(Ending::Failed(ProblemCode::Damaged));
                }
                let is_held = *how == infrared::How::Held;
                return self.act(order, format!("{button} {how:?}"), (!is_held).then_some(self.takes));
            }
            Work::Subghz(subghz::Work::Open { what: subghz::What::File(path) }) => {
                if path.as_str() != GATE {
                    return missing;
                }
                tell(Found::Subghz(subghz::Found::Opened(gate())));
            }
            Work::Subghz(subghz::Work::Send(sending)) => {
                assert_eq!(sending.what, subghz::What::File(Line::of(GATE)));
                if let Some(barred) = self.barred.take() {
                    tell(Found::Subghz(subghz::Found::Barred(barred)));
                    return Some(Ending::Failed(ProblemCode::Region));
                }
                if core::mem::take(&mut self.is_damaged) {
                    return Some(Ending::Failed(ProblemCode::Damaged));
                }
                let is_held = sending.how == subghz::How::Held;
                return self.act(order, format!("Gate {:?}", sending.how), (!is_held).then_some(self.takes));
            }
            Work::Ibutton(ibutton::Work::Open { path }) => {
                if path.as_str() != DOOR {
                    return missing;
                }
                tell(Found::Ibutton(ibutton::Found::Opened { key: door(), revision: 1 }));
            }
            Work::Ibutton(ibutton::Work::Use { seconds: 0, .. }) => {
                return self.act(order, "Door".into(), None);
            }
            Work::Nfc(nfc::Work::Begin | nfc::Work::Know { .. }) => {}
            Work::Nfc(nfc::Work::Open { path, .. }) => {
                let Some(card) = card(path) else { return missing };
                tell(Found::Nfc(nfc::Found::Card(card)));
            }
            Work::Nfc(nfc::Work::Use { of: nfc::Source::File(path), seconds: 0, .. }) => {
                let card = card(path).expect("it was opened");
                if card.kind == nfc::Kind::Bank {
                    return Some(Ending::Failed(ProblemCode::Unsupported));
                }
                tell(Found::Nfc(nfc::Found::Card(card)));
                return self.act(order, "Badge".into(), None);
            }
            other => panic!("nobody asked for this: {}", other.name()),
        }
        Some(Ending::Done)
    }
}

fn gate() -> subghz::Opened {
    let pace = Extra::Pace(Pace { pulse: 400, guard: None });
    let code = Code::new(Protocol::Princeton, 24, 0x5C_3F01).expect("it fits").with(pace);
    let means = subghz::Meaning::read(&Engine::default(), &code, &Secret::None);
    let kind = subghz::Kind::Code { code, means, mode: 0 };
    let modulation = Some(subghz::Modulation::Am650);
    subghz::Opened { frequency: 433_920_000, modulation, place: None, kind, when: Stamp::EARLIEST }
}

fn door() -> oxiflipper_ibutton::Key {
    oxiflipper_ibutton::Key::Dallas(Dallas::of(Rom([0x01, 0x2F, 0x3A, 0x4B, 0x5C, 0x00, 0x00, 0x22])))
}

fn card(path: &Line) -> Option<nfc::InHand> {
    let kind = match path.as_str() {
        BADGE => nfc::Kind::Ultralight { model: Model::Ntag215, is_large: false },
        BANK => nfc::Kind::Bank,
        _ => return None,
    };
    let uid = nfc::Uid::new(&[0x04, 0x3C, 0x11, 0x52, 0x6A, 0x71, 0x80]);
    Some(nfc::InHand { path: Some(path.clone()), revision: 1, ..nfc::InHand::new(kind, uid) })
}

fn start(name: &str) -> Content {
    start_with(name, "RPC")
}

fn start_with(name: &str, args: &str) -> Content {
    Content::AppStartRequest(app::StartRequest { name: name.into(), args: args.into() })
}

fn load(path: &str) -> Content {
    Content::AppLoadFileRequest(app::AppLoadFileRequest { path: path.into() })
}

fn press(name: &str, index: i32) -> Content {
    Content::AppButtonPressRequest(app::AppButtonPressRequest { args: name.into(), index })
}

fn tap(name: &str, index: i32) -> Content {
    Content::AppButtonPressReleaseRequest(app::AppButtonPressReleaseRequest { args: name.into(), index })
}

fn release() -> Content {
    Content::AppButtonReleaseRequest(app::AppButtonReleaseRequest {})
}

fn exit() -> Content {
    Content::AppExitRequest(app::AppExitRequest {})
}

fn error() -> Content {
    Content::AppGetErrorRequest(app::GetErrorRequest {})
}

fn status() -> Content {
    Content::AppLockStatusRequest(app::LockStatusRequest {})
}

fn data() -> Content {
    Content::AppDataExchangeRequest(app::DataExchangeRequest { data: vec![1] })
}

#[test]
fn a_phone_uses_a_remote_by_the_names_and_the_places_of_its_buttons() {
    let (mut flipper, phone) = Flipper::with_phone();
    assert_eq!(flipper.say(phone, start("Infrared")), [OK, "started"]);
    assert_eq!(flipper.say(phone, status()), ["locked"]);
    assert_eq!(flipper.say(phone, start("Sub-GHz")), ["ERROR_APP_SYSTEM_LOCKED"], "one at a time");
    assert_eq!(flipper.say(phone, press("Power", 0)), [REFUSED], "there is no file yet");
    assert_eq!(flipper.say(phone, load("/ext/infrared/None.ir")), [REFUSED]);
    assert_eq!(flipper.say(phone, error()), ["1 Failed to load the file"]);
    assert_eq!(flipper.say(phone, load(TV)), [OK]);
    assert_eq!(flipper.shell.look(0).name(), "infrared.remote");
    assert!(flipper.acted.is_empty(), "to open it sends nothing");

    assert_eq!(flipper.say(phone, press("Power", 0)), [OK]);
    flipper.wait(3_000);
    assert_eq!(flipper.acts.as_deref(), Some("Power Held"), "the button is still down");
    assert_eq!(flipper.say(phone, press("Mute", 0)), [REFUSED], "and another one has to wait");
    assert_eq!(flipper.say(phone, tap("Mute", 0)), [REFUSED]);
    assert_eq!(flipper.say(phone, release()), [OK]);
    assert_eq!(flipper.acts, None);
    assert_eq!(flipper.say(phone, release()), [REFUSED], "nothing is down");

    // The first place is 0 there. The name wins over it.
    assert_eq!(flipper.say(phone, press("", 1)), [OK]);
    assert_eq!(flipper.say(phone, release()), [OK]);
    flipper.takes = 100;
    assert_eq!(flipper.say(phone, tap("", 0)), [OK]);
    assert_eq!(flipper.say(phone, tap("Mute", 0)), [OK]);
    assert_eq!(flipper.acted, ["Power Held", "Mute Held", "Power Times(1)", "Mute Times(1)"]);

    for unknown in [press("Netflix", 0), press("", 2), press("", -1), tap("Netflix", 0), tap("", i32::MIN)] {
        assert_eq!(flipper.say(phone, unknown), [REFUSED]);
        assert_eq!(flipper.say(phone, error()), ["0 "], "nothing is wrong with the file");
    }
    for press in [press, tap] {
        flipper.is_damaged = true;
        assert_eq!(flipper.say(phone, press("Power", 0)), [REFUSED]);
        assert_eq!(flipper.say(phone, error()), ["3 Cannot load button data"]);
    }
    assert_eq!(flipper.say(phone, load(TV)), [REFUSED], "a second file");
    assert_eq!(flipper.say(phone, data()), [REFUSED]);
    assert_eq!(flipper.say(phone, press("Mute", 0)), [OK], "and it goes on after all of that");
    assert_eq!(flipper.say(phone, exit()), [OK, "closed"]);
    assert_eq!(flipper.acts, None, "the button went up with it");
    assert_eq!(flipper.shell.look(0).name(), "home.read");
    assert_eq!(flipper.say(phone, release()), [NOT_RUNNING]);
    assert_eq!(flipper.say(phone, status()), ["free"]);
}

/// Flipper's app for Android opens and closes the app for each button (**Read**). It goes on as soon as it has its
/// answer, and does not try again when it hears that another app is open.
#[test]
fn a_phone_does_all_of_it_again_for_the_next_button() {
    let (mut flipper, phone) = Flipper::with_phone();
    flipper.takes = 100;
    let mut at_once = |content, last: &str| {
        let main = Main { command_id: 5, content: Some(content), ..Main::default() };
        flipper.link.feed(phone, &main.encode_length_delimited_to_vec());
        let mut heard = Vec::new();
        for _ in 0..100 {
            flipper.wait(10);
            heard.extend(flipper.heard(phone));
            if heard.last().is_some_and(|heard| heard == last) {
                return heard;
            }
        }
        panic!("it only heard {heard:?}")
    };
    for place in [0, 1, 0] {
        assert_eq!(at_once(start("Infrared"), "started"), [OK, "started"]);
        assert_eq!(at_once(load(TV), OK), [OK]);
        assert_eq!(at_once(tap("", place), OK), [OK]);
        assert_eq!(at_once(exit(), "closed"), [OK, "closed"]);
    }
    for _ in 0..2 {
        assert_eq!(at_once(start("Sub-GHz"), "started"), [OK, "started"]);
        assert_eq!(at_once(load(GATE), OK), [OK]);
        assert_eq!(at_once(press("", 0), OK), [OK]);
        assert_eq!(at_once(release(), OK), [OK]);
        assert_eq!(at_once(exit(), "closed"), [OK, "closed"]);
    }
    assert_eq!(flipper.acted, ["Power Times(1)", "Mute Times(1)", "Power Times(1)", "Gate Held", "Gate Held"]);
}

#[test]
fn a_phone_sends_a_saved_signal_while_its_button_is_down() {
    let (mut flipper, phone) = Flipper::with_phone();
    assert_eq!(flipper.say(phone, start("Sub-GHz")), [OK, "started"]);
    assert_eq!(flipper.say(phone, load("/ext/subghz/None.sub")), [REFUSED]);
    assert_eq!(flipper.say(phone, error()), ["1 Cannot parse file"]);
    assert_eq!(flipper.say(phone, error()), ["1 Cannot parse file"], "to ask does not take it away");
    assert_eq!(flipper.say(phone, load(GATE)), [OK], "another file may still be right");
    assert_eq!(flipper.say(phone, error()), ["0 "]);
    assert_eq!(flipper.say(phone, load(GATE)), [REFUSED], "a second file before the first was sent");

    // The phone says no button, and there is none to choose.
    assert_eq!(flipper.say(phone, press("", 0)), [OK]);
    assert_eq!(flipper.acts.as_deref(), Some("Gate Held"));
    assert_eq!(flipper.say(phone, load(GATE)), [REFUSED]);
    assert_eq!(flipper.say(phone, release()), [OK]);
    assert_eq!(flipper.acts, None);
    // It may press again, and it may load again first, as it has to with upstream.
    assert_eq!(flipper.say(phone, press("", 0)), [OK]);
    assert_eq!(flipper.say(phone, release()), [OK]);
    assert_eq!(flipper.say(phone, load(GATE)), [OK]);
    assert_eq!(flipper.say(phone, press("Button", 3)), [OK]);
    assert_eq!(flipper.say(phone, release()), [OK]);

    flipper.barred = Some(Barred::Region);
    assert_eq!(flipper.say(phone, press("", 0)), [REFUSED]);
    assert_eq!(flipper.say(phone, error()), ["2 Transmission on this frequency is restricted in your region"]);

    flipper.is_damaged = true;
    assert_eq!(flipper.say(phone, press("", 0)), [REFUSED]);
    assert_eq!(flipper.say(phone, error()), ["3 Error in protocol parameters description"]);

    // One that sends once is on its way when it is answered, and the same message stops it.
    flipper.takes = 2_000;
    assert_eq!(flipper.say(phone, tap("", 0)), [OK]);
    assert_eq!(flipper.acts.as_deref(), Some("Gate Times(1)"));
    assert_eq!(flipper.say(phone, tap("", 0)), [OK]);
    assert_eq!(flipper.acts, None);
    assert_eq!(flipper.say(phone, tap("", 0)), [OK]);
    flipper.wait(3_000);
    assert_eq!(flipper.acts, None);
    assert_eq!(flipper.say(phone, release()), [REFUSED]);
    assert_eq!(flipper.say(phone, exit()), [OK, "closed"]);
}

#[test]
fn the_device_is_the_key_that_a_phone_chose() {
    for (app, none, file, acts, screen) in [
        ("iButton", "/ext/ibutton/None.ibtn", DOOR, "Door", "ibutton.use"),
        ("NFC", "/ext/nfc/None.nfc", BADGE, "Badge", "nfc.use"),
    ] {
        let (mut flipper, phone) = Flipper::with_phone();
        assert_eq!(flipper.say(phone, start(app)), [OK, "started"]);
        assert_eq!(flipper.say(phone, load(none)), [REFUSED]);
        assert_eq!(flipper.say(phone, error()), ["1 Cannot load key file"]);
        assert_eq!(flipper.say(phone, load(file)), [OK]);
        flipper.wait(120_000);
        assert_eq!(flipper.acts.as_deref(), Some(acts), "for as long as the phone wants");
        assert_eq!(flipper.shell.look(0).name(), screen);
        assert_eq!(flipper.say(phone, load(file)), [REFUSED]);
        assert_eq!(flipper.say(phone, error()), ["0 "], "nothing is wrong with the file");
        for other in [press("", 0), tap("", 0), release(), data()] {
            assert_eq!(flipper.say(phone, other), [REFUSED]);
        }
        assert_eq!(flipper.acts.as_deref(), Some(acts), "what it refuses changes nothing");
        assert_eq!(flipper.say(phone, exit()), [OK, "closed"]);
        assert_eq!((flipper.acts.take(), flipper.shell.look(0).name()), (None, "home.read"));
    }
}

#[test]
fn a_card_that_the_device_cannot_be_closes_the_app_and_says_why() {
    let (mut flipper, phone) = Flipper::with_phone();
    assert_eq!(flipper.say(phone, start("NFC")), [OK, "started"]);
    assert_eq!(flipper.say(phone, load(BANK)), [OK, "closed"]);
    assert_eq!(flipper.say(phone, error()), ["1 Cannot load key file"]);
    assert!(flipper.acted.is_empty());
    assert_eq!(flipper.say(phone, status()), ["free"]);
}

/// As much as upstream takes in one message (**Read** in its `application.options`).
#[test]
fn a_name_and_an_argument_as_long_as_they_can_be_are_heard_whole() {
    let (mut flipper, phone) = Flipper::with_phone();
    let long = "a".repeat(512);
    assert_eq!(flipper.say(phone, start_with(&long, &long)), ["ERROR_INVALID_PARAMETERS"]);
    assert_eq!(flipper.say(phone, start_with("infrared", TV)), [OK], "and it goes on after that");
}

#[test]
fn what_a_phone_holds_ends_with_the_connection_with_the_lock_and_with_back() {
    let hold = || {
        let (mut flipper, phone) = Flipper::with_phone();
        assert_eq!(flipper.say(phone, start("Sub-GHz")), [OK, "started"]);
        assert_eq!(flipper.say(phone, load(GATE)), [OK]);
        assert_eq!(flipper.say(phone, press("", 0)), [OK]);
        assert!(flipper.acts.is_some());
        (flipper, phone)
    };
    for (name, path) in [("Sub-GHz", GATE), ("Infrared", TV), ("iButton", DOOR), ("NFC", BADGE)] {
        let (mut flipper, phone) = Flipper::with_phone();
        assert_eq!(flipper.say(phone, start(name)), [OK, "started"]);
        assert_eq!(flipper.say(phone, load(path)), [OK]);
        // A card and a key have no button, and are there already.
        flipper.say(phone, press("", 0));
        assert!(flipper.acts.is_some());
        flipper.link.close(phone);
        flipper.run();
        assert_eq!(flipper.acts, None, "at once, and not after a while");
        flipper.wait(500);
        assert_eq!(flipper.shell.look(0).name(), "home.read");
        let phone = flipper.connect();
        assert_eq!(flipper.say(phone, release()), [NOT_RUNNING]);
        assert_eq!(flipper.say(phone, status()), ["free"]);
    }

    let (mut flipper, _) = hold();
    flipper.shell.lock();
    flipper.run();
    assert_eq!(flipper.acts, None);

    let (mut flipper, phone) = hold();
    flipper.shell.down(Key::Back, flipper.now as u32);
    flipper.run();
    assert_eq!(flipper.acts, None, "the key is still down");
    flipper.shell.up(Key::Back, flipper.now as u32);
    flipper.wait(500);
    // The phone does not know yet. The button is up for it as well, and the next one is refused.
    assert_eq!(flipper.say(phone, release()), [REFUSED]);
    assert_eq!(flipper.say(phone, press("", 0)), [REFUSED]);
    assert_eq!(flipper.acted.len(), 1);
}

#[test]
fn an_app_closes_when_the_person_leaves_its_screen() {
    let (mut flipper, phone) = Flipper::with_phone();
    assert_eq!(flipper.say(phone, start("Infrared")), [OK, "started"]);
    assert_eq!(flipper.say(phone, load(TV)), [OK]);
    flipper.wait(5_000);
    flipper.press(Key::Back);
    assert_eq!(flipper.heard(phone), ["closed"]);
    assert_eq!(flipper.say(phone, press("Power", 0)), [NOT_RUNNING]);
    assert!(flipper.acted.is_empty());

    let (mut flipper, phone) = Flipper::with_phone();
    assert_eq!(flipper.say(phone, start("iButton")), [OK, "started"]);
    assert_eq!(flipper.say(phone, load(DOOR)), [OK]);
    flipper.press(Key::Back);
    assert_eq!((flipper.acts.take(), flipper.heard(phone)), (None, vec!["closed".to_owned()]));
}

#[test]
fn only_what_the_device_has_starts_and_only_for_who_was_let_in() {
    let mut flipper = Flipper::new();
    let phone = flipper.connect();
    assert!(flipper.say(phone, start("Infrared")).is_empty(), "the person is asked first");
    flipper.decide(Decision::Yes([7; 16]));
    assert_eq!(flipper.heard(phone), [OK, "started"]);
    assert_eq!(flipper.say(phone, exit()), [OK, "closed"]);

    assert_eq!(flipper.say(phone, start("Tetris")), ["ERROR_INVALID_PARAMETERS"]);
    assert_eq!(flipper.say(phone, status()), ["free"]);
    // It opens, and nobody leads it.
    assert_eq!(flipper.say(phone, start_with("infrared", TV)), [OK]);
    assert_eq!(flipper.shell.look(0).name(), "infrared.remote");
    assert_eq!(flipper.say(phone, press("Power", 0)), [NOT_RUNNING]);
    assert_eq!(flipper.say(phone, start("U2F")), ["ERROR_APP_CANT_START"], "it has nothing to lead");

    let mut flipper = Flipper::new();
    let phone = flipper.connect();
    flipper.say(phone, start("Infrared"));
    flipper.decide(Decision::No);
    assert!(!flipper.heard(phone).contains(&"started".to_owned()));
}
