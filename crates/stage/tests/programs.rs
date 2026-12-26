// SPDX-License-Identifier: GPL-3.0-only

//! What a program on a computer does with an app: it types, leads it, asks its smart card, or controls the device through it.

mod common;
#[path = "common/plain.rs"]
mod plain;

use std::fmt::Write as _;

use oxiflipper_design::Key;
use oxiflipper_kit::{
    Ask, Ban, Button, Card, Change, Command, Ending, Lasts, Led, Missing, Mistake, News, Part, Refusal, Right, Rights,
    SmartCard, UsbRole, With, Word,
    ccid::{self, Atr, Status},
    infrared::{Message, Protocol, Signal},
    terminal::{Code, Color, Held, Key as Typed, Pressed},
};
use oxiflipper_stage::{Act, Slot, Stage};
use plain::{Does, Plain, stage};

fn acts<D: Does>(stage: &Stage<Plain<D>>, which: impl Fn(&Act) -> bool) -> Vec<Act> {
    stage.done().iter().map(|done| done.act.clone()).filter(|act| which(act)).collect()
}

/// Counts to a number, keeps a word, and asks before it forgets it.
#[derive(Default)]
struct Counter {
    left: u32,
    /// When it says the next number.
    next: u32,
    unsaid: String,
    is_asking: bool,
    keys: Vec<Pressed>,
}

impl Counter {
    fn print(&mut self, with: &mut With<'_>) {
        let count = with.hardware.terminal().print(&self.unsaid).expect("it may print");
        self.unsaid.drain(..count);
        if self.unsaid.is_empty() && self.left == 0 && !self.is_asking {
            with.hardware.terminal().done().expect("it may end it");
        }
    }
}

impl Does for Counter {
    const RIGHTS: Rights = Rights::NONE.with(Right::Terminal).with(Right::Radio);
    const COMMAND: Option<Command> = Some(Command::new("counter", "<what>", "Counts").with_parts(&[
        Word::new("to", "<number>", "Counts to it"),
        Word::new("keep", "<word>", "Keeps it"),
        Word::new("forget", "", "Forgets it"),
        Word::new("send", "", "Sends it"),
    ]));

    fn open(_with: &mut With<'_>) -> Self {
        Self::default()
    }

    fn key(&mut self, _key: Key, _with: &mut With<'_>) {}

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) {
        match news {
            News::Command(line) => match line.split_once(' ').unwrap_or((line, "")) {
                ("to", number) => (self.left, self.next) = (number.parse().unwrap_or(0), with.now),
                ("keep", word) => {
                    with.files.add("word.txt", word.as_bytes()).expect("there is room");
                    _ = write!(self.unsaid, "{}ok{}", Code::Text(Color::Green), Code::Plain);
                }
                ("forget", _) => {
                    (self.is_asking, self.unsaid) = (true, "Sure?".to_owned());
                    assert_eq!(with.hardware.terminal().take_keys(), Ok(()));
                }
                ("send", _) => {
                    let why = with
                        .hardware
                        .infrared()
                        .send(Signal::Known(power()), Lasts::Once)
                        .expect_err("nobody pressed a key");
                    self.unsaid = format!("{why:?}");
                }
                _ => self.unsaid = "?".to_owned(),
            },
            News::Key(pressed) => {
                self.keys.push(pressed);
                if pressed.key == Typed::Letter('y') {
                    with.files.delete("word.txt").expect("it is there");
                }
                self.is_asking = false;
            }
            News::Interrupted => {
                *self = Self::default();
                return;
            }
            News::Room(Part::Terminal, 0) => {}
            _ => return,
        }
        self.print(with);
    }

    fn wakes(&self) -> Option<u32> {
        (self.left > 0 && self.unsaid.is_empty()).then_some(self.next)
    }

    fn wake(&mut self, with: &mut With<'_>) {
        _ = write!(self.unsaid, "{} ", self.left);
        self.left -= 1;
        self.next = with.now;
        self.print(with);
    }
}

fn power() -> Message {
    Message::new(Protocol::Nec, 4, 8).expect("it is a button of NEC")
}

fn letter(letter: char) -> Pressed {
    Pressed { key: Typed::Letter(letter), held: Held::NOTHING }
}

#[test]
fn a_closed_app_answers_a_line_and_closes_again() {
    let answer = |card, line| Stage::<Plain<Counter>>::answer(Slot::new(card), line);
    let counted = answer(Card::In(&[]), "to 5");
    assert_eq!(counted.printed(), "5 4 3 2 1 ");
    assert!(counted.has_left());
    let kept = answer(Card::In(&[]), "keep door");
    assert_eq!(kept.printed(), "\u{1B}[32mok\u{1B}[0m");
    assert_eq!(kept.slot().text("word.txt"), Some("door"));
    assert!(kept.has_left());
    // There nobody presses a key.
    assert_eq!(answer(Card::In(&[]), "send").printed(), format!("{:?}", Refusal::NotAllowed(Ban::Key)));
}

#[test]
fn ctrl_c_and_the_lock_end_an_answer_and_the_next_line_is_taken() {
    let mut stage = stage::<Counter>();
    assert!(stage.news(News::Command("to 1000000")));
    assert!(!stage.news(News::Command("to 1")), "it still answers");
    stage.wait(100);
    assert!(stage.news(News::Interrupted));
    let printed = stage.printed();
    assert!(printed.starts_with("1000000 999999 "));
    stage.wait(100);
    assert_eq!(stage.printed(), printed);
    assert!(!stage.news(News::Interrupted), "there is nothing to end");
    assert!(stage.news(News::Command("to 1000000")));
    stage.lock();
    stage.wait(100);
    assert_eq!(stage.app().0.left, 0);
}

#[test]
fn what_does_not_fit_in_the_terminal_goes_on_when_there_is_room() {
    let mut stage = stage::<Counter>();
    stage.change_bench(|bench| bench.room = Some(3));
    assert!(stage.news(News::Command("no such thing")));
    assert!(stage.news(News::Command("to 100")));
    // "100 " has a letter more than there is room for, and the others do not.
    stage.wait(100);
    assert_eq!(stage.printed(), "?100");
    assert!(stage.news(News::Room(Part::Terminal, 0)));
    stage.wait(100);
    assert_eq!(stage.printed(), "?100 99 98 97 96 95 94 93 92 91 90 ");
}

#[test]
fn the_keys_of_the_terminal_are_for_the_app_until_its_answer_is_whole() {
    let mut stage = stage::<Counter>();
    assert!(stage.news(News::Command("keep door")));
    assert!(!stage.news(News::Key(letter('n'))), "nobody asked for it");
    assert!(stage.news(News::Command("forget")));
    assert!(stage.news(News::Key(letter('n'))));
    assert!(!stage.news(News::Key(letter('y'))), "it had its answer");
    assert_eq!(stage.app().0.keys, [letter('n')]);
}

/// Lets a program control the device over some wire: OK begins it.
#[derive(Default)]
struct Carrier {
    refused: Option<Refusal>,
    left: Vec<u8>,
    to_program: Vec<u8>,
    ended: Option<Ending>,
}

impl Carrier {
    fn give(&mut self, with: &mut With<'_>) {
        let count = with.hardware.session().feed(&self.left).expect("it is open");
        self.left.drain(..count);
    }
}

impl Does for Carrier {
    const RIGHTS: Rights = Rights::NONE.with(Right::Remote).with(Right::Pins);

    fn open(with: &mut With<'_>) -> Self {
        Self { refused: with.hardware.session().open().err(), ..Self::default() }
    }

    fn key(&mut self, _key: Key, with: &mut With<'_>) {
        assert_eq!(with.hardware.session().open(), Ok(()));
        // As if it came from the wire.
        self.left = b"hello".to_vec();
        self.give(with);
    }

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) {
        match news {
            News::Room(Part::Session, _) => self.give(with),
            News::Waiting => {
                let mut piece = [0; 4];
                loop {
                    let count = with.hardware.session().take(&mut piece).expect("it is open");
                    self.to_program.extend(&piece[..count]);
                    if count < piece.len() {
                        break;
                    }
                }
            }
            News::Ended(Part::Session, ending) => self.ended = Some(ending),
            _ => {}
        }
    }
}

#[test]
fn an_app_carries_the_remote_control_from_a_key_to_the_lock() {
    let mut stage = stage::<Carrier>();
    assert_eq!(stage.app().0.refused, Some(Refusal::NotAllowed(Ban::Key)));
    stage.change_bench(|bench| bench.room = Some(3));
    stage.press(Key::Ok);
    assert!(stage.news(News::Room(Part::Session, 0)));
    let fed = [Act::Feeds(b"hel".to_vec()), Act::Feeds(b"lo".to_vec())];
    assert_eq!(acts(&stage, |act| matches!(act, Act::Feeds(_))), fed);
    stage.change_bench(|bench| bench.for_program.extend(b"who are you"));
    assert!(stage.news(News::Waiting));
    assert_eq!(stage.app().0.to_program, b"who are you");
    stage.lock();
    stage.wait(100);
    assert_eq!(stage.app().0.ended, Some(Ending::Stopped));
    assert!(!stage.uses(Part::Session));
}

/// A smart card with a name in it, that says it after its code.
#[derive(Default)]
struct Ticket {
    is_open: bool,
}

impl Does for Ticket {
    const RIGHTS: Rights = Rights::NONE.with(Right::Accessory);

    fn open(_with: &mut With<'_>) -> Self {
        Self::default()
    }

    fn key(&mut self, key: Key, with: &mut With<'_>) {
        let card = SmartCard { reader: None, hello: Atr::SHORTEST };
        let usb = with.hardware.usb();
        let did = if key == Key::Ok { usb.be(UsbRole::SmartCard(&card)) } else { usb.put_card(key == Key::Up) };
        assert_eq!(did, Ok(()));
    }

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) {
        let (answer, status) = match news {
            News::CardOn => {
                self.is_open = false;
                return;
            }
            News::CardAsked(ccid::Command { instruction: 0x20, data, .. }) => {
                self.is_open = data == b"1234";
                (&b""[..], if self.is_open { Status::DONE } else { Status::WRONG_PARAMETERS })
            }
            News::CardAsked(ccid::Command { instruction: 0xCA, .. }) if self.is_open => (&b"Ana"[..], Status::DONE),
            News::CardAsked(_) => (&b""[..], Status::NO_SUCH_COMMAND),
            _ => return,
        };
        assert_eq!(with.hardware.usb().answer_card(answer, status), Ok(()));
    }
}

#[test]
fn an_app_is_a_smart_card_in_a_reader() {
    let mut stage = stage::<Ticket>();
    let ask = |instruction, data| {
        News::CardAsked(ccid::Command { class: 0, instruction, parameters: [0; 2], data, expects: Some(256) })
    };
    stage.press(Key::Ok);
    assert!(!stage.news(News::CardOn), "there is no computer yet");
    assert!(stage.news(News::Connected(Part::Usb, true)) && stage.news(News::CardOn));
    assert!(stage.news(ask(0xCA, b"")) && stage.news(ask(0x20, b"1234")) && stage.news(ask(0xCA, b"")));
    assert!(stage.news(News::CardOn) && stage.news(ask(0xCA, b"")));
    let says = |bytes: &[u8], status| Act::CardSays(bytes.to_vec(), status);
    let no = says(b"", Status::NO_SUCH_COMMAND);
    let said = [no.clone(), says(b"", Status::DONE), says(b"Ana", Status::DONE), no];
    assert_eq!(acts(&stage, |act| matches!(act, Act::CardSays(..))), said);
    stage.press(Key::Down);
    assert!(!stage.news(ask(0xCA, b"")), "the card is out");
    stage.press(Key::Up);
    assert!(stage.news(ask(0xCA, b"")));
}

/// A remote with one button, that a program can lead.
#[derive(Default)]
struct Remote {
    file: String,
    ended: Vec<Ending>,
    refused: Option<Refusal>,
}

impl Does for Remote {
    const RIGHTS: Rights = Rights::NONE.with(Right::Radio);
    const IS_LED: bool = true;

    fn open(with: &mut With<'_>) -> Self {
        Self { refused: with.hardware.leader().send(b"hello").err(), ..Self::default() }
    }

    fn key(&mut self, _key: Key, _with: &mut With<'_>) {}

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) {
        let led = match news {
            News::Led(led) => led,
            News::Ended(Part::Infrared, ending) => return self.ended.push(ending),
            _ => return,
        };
        let is_power = |button| matches!(button, Button::Named("Power") | Button::At(0));
        let answer = match led {
            Led::Open(file) => {
                let mut bytes = [0; 8];
                let count = with.files.read(file, 0, &mut bytes).expect("the program named it");
                self.file = String::from_utf8_lossy(&bytes[..count]).into_owned();
                Ok(())
            }
            Led::Press(button) if is_power(button) => with
                .hardware
                .infrared()
                .send(Signal::Known(power()), Lasts::WhileHeld)
                .map_err(|_| Mistake { code: 2, text: "busy" }),
            Led::Press(_) | Led::Tap(_) => Err(Mistake { code: 1, text: "no such button" }),
            Led::Release => Ok(()),
            Led::Bytes(bytes) => {
                // It was no key that brought them.
                let sent = with.hardware.infrared().send(Signal::Known(power()), Lasts::Once);
                assert_eq!(sent, Err(Refusal::NotAllowed(Ban::Key)));
                with.hardware.leader().send(bytes).map_err(|_| Mistake { code: 3, text: "too long" })
            }
        };
        assert_eq!(with.hardware.leader().answer(answer), Ok(()));
    }
}

#[test]
fn a_program_opens_a_file_and_holds_a_button() {
    let mut stage = stage::<Remote>();
    stage.change_slot(|slot| slot.put("/ext/infrared/TV.ir", b"Power"));
    assert_eq!(stage.app().0.refused, Some(Refusal::Missing(Missing::Computer)));
    assert!(stage.news(News::Led(Led::Open("/ext/infrared/TV.ir"))));
    assert_eq!(stage.app().0.file, "Power");
    assert!(stage.news(News::Led(Led::Press(Button::Named("Power")))));
    stage.wait(1_000);
    assert!(stage.app().0.ended.is_empty());
    assert!(stage.news(News::Led(Led::Release)));
    stage.wait(100);
    assert_eq!(stage.app().0.ended, [Ending::Whole]);
    // Back stops it at once, and the program for a while. The app is still there.
    assert!(stage.news(News::Led(Led::Press(Button::At(0)))));
    stage.wait(1_000);
    stage.press(Key::Back);
    assert_eq!(stage.app().0.ended, [Ending::Whole, Ending::Stopped]);
    assert!(!stage.news(News::Led(Led::Tap(Button::At(0)))));
    stage.wait(11_000);
    assert!(stage.news(News::Led(Led::Tap(Button::At(7)))) && stage.news(News::Led(Led::Bytes(&[1, 2]))));
    let told = acts(&stage, |act| matches!(act, Act::Tells(_) | Act::Gives(_)));
    let no_button = Act::Tells(Err((1, "no such button".to_owned())));
    let done = Act::Tells(Ok(()));
    assert_eq!(told, [done.clone(), done.clone(), done.clone(), done.clone(), no_button, Act::Gives(vec![1, 2]), done]);
}

#[test]
fn no_program_presses_a_button_of_a_locked_device() {
    let mut stage = stage::<Remote>();
    stage.lock();
    assert!(!stage.news(News::Led(Led::Press(Button::At(0)))));
    assert!(stage.done().is_empty());
}

#[test]
fn an_app_that_no_program_may_lead_hears_of_none() {
    assert!(!stage::<Ticket>().news(News::Led(Led::Release)));
}

/// Shows what is typed, and asks for a word on OK.
#[derive(Default)]
struct Notes {
    typed: String,
    word: String,
}

impl Does for Notes {
    const RIGHTS: Rights = Rights::NONE;

    fn open(_with: &mut With<'_>) -> Self {
        Self::default()
    }

    fn key(&mut self, _key: Key, _with: &mut With<'_>) {}

    fn asks(&mut self, key: Key) -> Option<Change> {
        let ask = Ask::Exact { title: "Word", longest: 8, text: Default::default() };
        (key == Key::Ok).then_some(Change::Ask(ask))
    }

    fn answered(&mut self, text: &str) {
        self.word = text.to_owned();
    }

    fn news(&mut self, news: News<'_>, _with: &mut With<'_>) {
        if let News::Typed(letter) = news {
            self.typed.push(letter);
        }
    }
}

#[test]
fn what_is_typed_on_a_computer_goes_to_the_keyboard_or_to_the_app() {
    let mut stage = stage::<Notes>();
    stage.type_on_computer("pão");
    stage.press(Key::Ok);
    stage.type_on_computer("de queijo");
    // From the first letter of the keyboard to its Save.
    for key in [Key::Up, Key::Up, Key::Left, Key::Ok] {
        stage.press(key);
    }
    let Notes { typed, word } = &stage.app().0;
    assert_eq!((typed.as_str(), word.as_str()), ("pão", "de queij"));
}

/// A serial port that says more than there is room for.
#[derive(Default)]
struct Bridge {
    left: usize,
    is_asleep: bool,
}

impl Bridge {
    fn give(&mut self, with: &mut With<'_>) {
        self.left -= with.hardware.usb().send(0, &vec![7; self.left]).expect("it is connected");
    }
}

impl Does for Bridge {
    const RIGHTS: Rights = Rights::NONE.with(Right::Accessory);

    fn open(_with: &mut With<'_>) -> Self {
        Self::default()
    }

    fn key(&mut self, _key: Key, with: &mut With<'_>) {
        assert_eq!(with.hardware.usb().be(UsbRole::Serial), Ok(()));
    }

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) {
        match news {
            News::Connected(Part::Usb, true) => {
                self.left = 150;
                self.give(with);
            }
            News::Room(Part::Usb, 0) => self.give(with),
            News::Asleep(Part::Usb, is_asleep) => self.is_asleep = is_asleep,
            _ => {}
        }
    }
}

#[test]
fn a_bridge_goes_on_when_the_computer_took_what_it_gave() {
    let mut stage = stage::<Bridge>();
    stage.change_bench(|bench| bench.room = Some(64));
    stage.press(Key::Ok);
    assert!(!stage.news(News::Asleep(Part::Usb, true)), "there is no computer yet");
    assert!(stage.news(News::Connected(Part::Usb, true)));
    assert_eq!(stage.app().0.left, 86);
    assert!(stage.news(News::Room(Part::Usb, 0)) && stage.news(News::Room(Part::Usb, 0)));
    assert_eq!(stage.app().0.left, 0);
    assert!(stage.news(News::Asleep(Part::Usb, true)));
    assert!(stage.app().0.is_asleep);
}
