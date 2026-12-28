// SPDX-License-Identifier: GPL-3.0-only

//! Badges and key fobs at 125 kHz: a card is read, saved, used in the place of the real one, and copied to a blank. Most
//! of its screens are those that every card, tag and contact key has, and are in `oxiflipper-tags`.
//!
//! Its code is three parts, of which the device has one at a time. The first reads, saves, uses and shows a card,
//! `copying` writes to one, and `tools` has the lists of tools, the numbers that are typed and the recordings. What the
//! area knows is in one place for all of them.
//!
//! It is begun and not finished, so the device does not show it yet: nothing in the firmware has the antenna.

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_design::{Alphabet, Icon, Key, Keyboard, Line, Scroll, Signal, Text, Touch, step};
use oxiflipper_protocol::oxi::{JobFound, Operation, ProblemCode, Request, TagCopyResultEnd, TagReadTechnology};
use oxiflipper_rfid::{Card as Badge, Protocol, t5577};
use oxiflipper_tags::{
    Broken, Chosen, Copied, Copying, Doors, Hearing, Menu, Menus, Naming, Pressed, Reader, Ready, Tag, There, Wanted,
    Wrong, needs_another,
};
use oxiflipper_ui::{
    Answer, Area, Around, At, Both, Card, CardTrouble, Change, Door, End, Ending, Entry, Errand, Kinds, Lead, Nature,
    NewNames, Pick, Returned, Route, Says, Shown, Sight, Spot, Stays, Step, Target, Thing, Title, To, Told, Whole,
    options,
};

mod asked;
mod card;
mod copying;
mod job;
mod kinds;
mod rest;
mod scenes;
mod screen;
mod tools;
mod view;
mod waiting;
mod work;

use card::{Does, folder, numbers};
pub use card::{InHand, Kind};
pub use job::{
    Ports, work, work_act_commands, work_commands, work_copying, work_raw_commands, work_tools, work_write_commands,
};
use rest::Rest;
use screen::{Hand, Part, Place, Recordings, Screen, Then, Way};
pub use waiting::Draft;
use waiting::Waiting;
pub use work::{
    Done, First, Found, Half, Listen, Looked, Raw, Recording, Saved, Stem, Unlocked, Ways, What, Work, Written,
};

options! {
    pub struct Options {
        /// The type of the last card that was typed in.
        pub kind: Kind = Kind(Protocol::Em4100) => Both("New card", "Cartão novo"),
        /// Eight digits, or nothing.
        pub password: Text<8> = Text::default() => Both("Last password", "Última senha"),
    }
}

/// Where cards are saved, here and in Momentum.
const FOLDER: &str = "/ext/lfrfid";
const WHICH: Both = Both("Which card", "Qual cartão");

/// The rows of the first screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
enum Home {
    /// A card that was read or typed and not saved. OK opens it again.
    Waiting,
    Read,
    Saved,
    New,
    Unlock,
    Recordings,
}

impl Home {
    /// The one that waits is before all others, and only while there is one.
    const WITH_ONE: [Self; 6] = [Self::Waiting, Self::Read, Self::Saved, Self::New, Self::Unlock, Self::Recordings];

    const fn rows(waits: bool) -> &'static [Self] {
        const ALL: &[Home] = &Home::WITH_ONE;
        if waits { ALL } else { ALL.split_at(1).1 }
    }

    /// Where this row is.
    fn at(self, waits: bool) -> usize {
        Self::rows(waits).iter().position(|row| *row == self).unwrap_or(0)
    }

    /// Without one that waits.
    fn of(row: usize) -> Self {
        Self::rows(false).get(row).copied().unwrap_or(Self::Read)
    }
}

#[derive(Stays)]
pub struct Rfid {
    hand: Hand,
    screen: Screen,
    way: Way,
    /// Only for this reading. The next one looks for anything again.
    listen: Listen,
    /// The password that the blank has, as far as the person knows.
    old: t5577::Password,
    /// The one that it gets.
    new: t5577::Password,
    waiting: Waiting,
    /// A card whose numbers are being typed.
    draft: Option<Badge>,
    /// How the person wants what is new to be called.
    names: NewNames,
    /// What a paired program asked for here, until the person does something. None is the person.
    asked: Option<Operation>,
    /// The number of a card that was read, as a program gets it: "04A1B2C3".
    id: Text<24>,
    /// What the asked operation measured, read once it is over.
    done: Done,
    /// The four bytes of the password that an `rfid.unlock` opened a card with, to lend in its result.
    opened: Option<[u8; 4]>,
    /// Where the file is wrong, until its work says that it failed.
    fault: Option<Wrong>,
}

impl Default for Rfid {
    fn default() -> Self {
        Self::new(Hand::Nothing, Screen::At(Place::Home(Home::Read)))
    }
}

impl Rfid {
    fn new(hand: Hand, screen: Screen) -> Self {
        let (way, listen, names) = (Way::START, Listen::Turns, NewNames::START);
        Self {
            hand,
            screen,
            way,
            listen,
            old: None,
            new: None,
            waiting: Waiting::default(),
            draft: None,
            names,
            asked: None,
            id: Text::EMPTY,
            done: Done::Nothing,
            opened: None,
            fault: None,
        }
    }

    fn begin_file(&mut self, path: Line, screen: Screen) {
        (self.hand, self.screen) = (Hand::File(path), screen);
    }

    /// The screen of a place, as it is when somebody gets there.
    fn enter(&mut self, place: Place) {
        self.screen = match place {
            Place::Read => Screen::Read { hearing: Hearing::Nothing },
            Place::Naming => Screen::Naming { naming: Naming::default(), is_known: false, saving: None },
            Place::Details => Screen::Details { scroll: Scroll::default(), is_asking: true },
            Place::Locks => Screen::Locks { selected: 0, offered: None },
            Place::CopyReady => self.copy_ready(There::Silent),
            Place::Numbers(selected) => match self.draft {
                // Nothing of it is printed, so there is only one thing to type.
                Some(card) if numbers(&card).next().is_none() && selected == 0 => bytes_of(&card),
                _ => Screen::Numbers { selected, is_saving: false },
            },
            Place::UnlockReady => Screen::UnlockReady { heard: None, is_looking: true },
            Place::Recordings(selected) => Screen::Recordings(Recordings::on_row(selected)),
            // The one that waited may be saved or gone by now.
            Place::Home(Home::Waiting) if !self.waits() => Screen::At(Place::Home(Home::Read)),
            place => Screen::At(place),
        };
    }

    /// One step further, from where Back returns.
    fn go(&mut self, place: Place) -> Step {
        self.leave_behind();
        self.enter(place);
        Change::Opened.into()
    }

    fn open_screen(&mut self, screen: Screen) -> Step {
        self.leave_behind();
        self.screen = screen;
        Change::Opened.into()
    }

    fn leave_behind(&mut self) {
        if let Some(place) = self.screen.place() {
            self.way.push(place);
        }
    }

    /// The same step in the place of the one that is on, so that Back does not come through here again.
    fn turn(&mut self, place: Place) -> Step {
        self.enter(place);
        Change::Opened.into()
    }

    fn back(&mut self) -> Step {
        let Some(place) = self.way.pop() else { return Step::Leave };
        self.enter(place);
        Change::Returned.into()
    }

    /// The thing is gone, and so are its screens.
    fn drop_thing(&mut self) -> Step {
        self.way.cut(Place::is_of_thing);
        self.hand = Hand::Nothing;
        self.back()
    }

    fn copy_ready(&self, there: There) -> Screen {
        let locks = self.new.is_some();
        let is_possible =
            self.hand.card().is_some_and(|hand| hand.card.t5577().is_some() || hand.card.em4305().is_some());
        if is_possible {
            Screen::CopyReady { ready: Ready { there, locks }, heard: None, is_looking: true }
        } else {
            Screen::Copying { copying: Copying::Over(Copied::Never), there: None }
        }
    }

    fn fail(&mut self, broken: Broken) -> Step {
        self.screen = Screen::Broken { broken, details: None, part: self.screen.part(&self.hand) };
        Change::Opened.into()
    }

    /// When the SD card is in the way the shell says so, over this screen. What goes on here stays as it is, so that it
    /// begins again from there.
    fn card_trouble(&self, code: ProblemCode) -> Option<Step> {
        let trouble = CardTrouble::of(code)?;
        let name = self.hand.name();
        Some(Step::Card(if name.as_str().is_empty() { trouble } else { trouble.titled(Title::Theirs(name)) }))
    }

    fn did_not(&mut self, code: ProblemCode) -> Step {
        let broken = self.fault.take().map_or(Broken::Outside(code), Broken::Inside);
        self.fail(broken)
    }

    /// Whether a copy or an unlock of a program is over and what is on the back is not as it was wanted.
    fn has_failed(&self) -> bool {
        let is_as_wanted = |end| matches!(end, TagCopyResultEnd::Copied | TagCopyResultEnd::Same);
        matches!(self.done, Done::Written(written) if !is_as_wanted(written.end))
    }

    /// What was read or typed, with nothing but the first screens under it.
    fn found(&mut self, card: InHand) -> Step {
        self.remember_id(&card.card);
        self.waiting.put(Draft { card: card.card, password: card.password }, self.asked.is_some());
        self.hand = Hand::Card(card);
        self.way.cut(|place| !matches!(place, Place::Home(_) | Place::Doors(Doors::Tools, _) | Place::Recording(_)));
        self.enter(Place::Found(0));
        Change::Opened.into()
    }

    fn thing(&self) -> Option<Thing> {
        let (path, ends): (Line, &[&str]) = match &self.hand {
            Hand::Card(InHand { path: Some(path), .. }) => (path.clone(), &[".rfid", ".shd"]),
            Hand::Recording(recording) => (recording.file(recording.half()?), &[".ask.raw", ".psk.raw"]),
            _ => return None,
        };
        Some(Thing { path, name: self.hand.name(), parts: Kinds::of(ends) })
    }

    fn wanted(&self, names: NewNames) -> Wanted {
        let kind = self.hand.card().map(InHand::kind).unwrap_or_default();
        Wanted { sort: InHand::SORT, kind: Text::of(kind.as_str()), names }
    }

    fn touch_menu(&mut self, chosen: Chosen<Does>, around: &mut Around<'_, '_, Options>) -> Step {
        match chosen {
            Chosen::Area(Does::Copy) => {
                (self.old, self.new) = (None, None);
                self.go(Place::CopyReady)
            }
            Chosen::Area(Does::CopyLocked) => {
                self.old = None;
                self.go(Place::Locks)
            }
            Chosen::Area(Does::LetGo) => {
                self.waiting.let_go();
                self.drop_thing()
            }
            Chosen::Area(Does::Numbers) => {
                self.draft = self.hand.card().map(|hand| hand.card);
                self.go(Place::Numbers(0))
            }
            Chosen::Details => self.go(Place::Details),
            Chosen::ReadAgain => {
                self.way.cut(|place| matches!(place, Place::Found(_)));
                self.listen = Listen::Turns;
                self.turn(Place::Read)
            }
            chosen => self.touch_file(chosen, around),
        }
    }

    /// The rows that every file has.
    fn touch_file<D>(&mut self, chosen: Chosen<D>, around: &mut Around<'_, '_, Options>) -> Step {
        let Some(thing) = self.thing() else { return Change::Stay.into() };
        Step::Go(Route::Errand(match chosen {
            Chosen::Rename => Errand::Name(thing),
            Chosen::Place => Errand::Place(thing),
            Chosen::Delete => Errand::Delete(thing),
            Chosen::Details => Errand::Details(thing),
            Chosen::Favorite => {
                let target = Target::Thing(thing.path);
                let is_there = around.favorites().row(&target).is_some();
                let done = match is_there {
                    true => around.favorites().remove(&target).map(drop),
                    false => around.favorites().add(target, None).map(drop),
                };
                return if done.is_ok() { Change::Moved } else { Change::Heard(Signal::Failed) }.into();
            }
            Chosen::Area(_) | Chosen::ReadAgain => return Change::Stay.into(),
        }))
    }

    fn touch_ok(&mut self, place: Place, around: &mut Around<'_, '_, Options>) -> Step {
        match place {
            Place::Home(row) => match row {
                Home::Waiting => {
                    let Some(Draft { card, password }) = self.waiting.draft() else { return Change::Stay.into() };
                    self.hand = Hand::Card(InHand { password, ..InHand::new(card) });
                    self.go(Place::Found(0))
                }
                Home::Read => {
                    self.listen = Listen::Turns;
                    self.go(Place::Read)
                }
                Home::Saved => pick_card(),
                Home::New => self.go(Place::types(around.options.kind)),
                Home::Unlock => {
                    self.old = None;
                    self.go(Place::UnlockReady)
                }
                Home::Recordings => self.go(Place::Recordings(0)),
            },
            Place::Found(0) => self.go(Place::Naming),
            Place::Found(1) | Place::Ready => {
                let Some(hand) = self.hand.card() else { return Change::Stay.into() };
                let what = What::Card(hand.card);
                self.open_screen(Screen::Use { what, reader: Reader::Unknown, ends_after: 0 })
            }
            Place::Found(_) => self.go(Place::More(0)),
            Place::More(row) | Place::Edit(row) => {
                let menu = if matches!(place, Place::More(_)) { Menu::Found } else { Menu::Saved };
                match self.hand.card().and_then(|hand| Menus::of(hand, menu).at(row)) {
                    Some(chosen) => self.touch_menu(chosen, around),
                    None => Change::Stay.into(),
                }
            }
            _ => Change::Stay.into(),
        }
    }

    /// Back, and the keys of what went wrong, which are the same wherever it did.
    fn touch_any(&mut self, touch: Touch, is_ok: bool) -> Option<Step> {
        let is_back = touch == Touch::Press(Key::Back);
        Some(match &mut self.screen {
            Screen::Broken { details: details @ Some(_), .. } if is_back => {
                *details = None;
                Change::Returned.into()
            }
            _ if is_back => self.back(),
            Screen::Broken { details, .. } if is_ok => {
                *details = Some(Scroll::default());
                Change::Opened.into()
            }
            Screen::Broken { details: Some(scroll), .. } if matches!(touch, Touch::Press(_) | Touch::Repeat(_)) => {
                scroll.touch(touch);
                Change::Moved.into()
            }
            _ => return None,
        })
    }

    /// Once the person does anything, this is their screen, not the one a program asked for.
    fn is_touched(&mut self, touch: Touch, around: &Around<'_, '_, Options>) {
        self.names = NewNames::of(around.settings());
        if touch != Touch::Press(Key::Back) {
            self.asked = None;
        }
    }

    /// Another row of a place that has rows.
    fn select(&self, place: Place, touch: Touch) -> Option<Place> {
        let menu = |menu| self.hand.card().map_or(0, |hand| Menus::of(hand, menu).count());
        Some(match place {
            Place::Home(row) => {
                let rows = Home::rows(self.waits());
                Place::Home(*rows.get(step(row.at(self.waits()), rows.len(), touch))?)
            }
            Place::Found(row) => Place::Found(step(row, 3, touch)),
            Place::More(row) => Place::More(step(row, menu(Menu::Found), touch)),
            Place::Edit(row) => Place::Edit(step(row, menu(Menu::Saved), touch)),
            _ => return None,
        })
    }

    /// Whether the numbers of the draft go into a file at once.
    fn is_saved(&self) -> bool {
        self.hand.card().is_some_and(|hand| hand.path.is_some())
    }

    /// Whether a card was read or typed and not saved, so it is the first row of the first screen.
    fn waits(&self) -> bool {
        self.waiting.draft().is_some()
    }

    /// What went wrong, wherever it did.
    fn hear_trouble(&mut self, work: &Work, told: &Told<Found>) -> Option<Step> {
        match told {
            Told::Found(Found::Broken(error)) => {
                self.fault = Some(error.clone());
                Some(Change::Stay.into())
            }
            // Without its name a country still has its number.
            Told::Over(Ending::Failed(code)) if !matches!(work, Work::Country { .. }) => self.card_trouble(*code),
            _ => None,
        }
    }

    /// Whether a program's write, send or read runs on a screen of its own. Each fact that it is told becomes part of the
    /// result, and a stopped job keeps what it got until then.
    fn is_measured(&self) -> bool {
        matches!(self.screen, Screen::Running { .. } | Screen::Kinds { .. })
    }

    fn measured(&mut self, work: &Work, told: Told<Found>) -> Step {
        match (work, &told) {
            (Work::Save { card, .. }, Told::Found(Found::Saved(path))) => {
                self.waiting.is_saved(card);
                if let Hand::Card(hand) = &mut self.hand {
                    hand.path = Some(path.clone());
                }
            }
            (Work::Edit { path, .. }, Told::Found(Found::Card { card, password })) => {
                self.hand = Hand::Card(InHand { password: *password, path: Some(path.clone()), ..InHand::new(*card) });
            }
            (Work::Use { .. }, Told::Found(Found::Reader(true))) => {
                let felt = if let Done::Used { felt } = self.done { felt } else { 0 };
                self.done = Done::Used { felt: felt + 1 };
            }
            (Work::Tell, Told::Over(_)) => return self.turn(Place::Details),
            _ => {}
        }
        self.goes_on(told)
    }

    /// The facts are kept, and only what comes of its end is left.
    fn goes_on(&mut self, told: Told<Found>) -> Step {
        if let Told::Over(Ending::Failed(code)) = told {
            return self.did_not(code);
        }
        if matches!(told, Told::Over(_)) {
            match &mut self.screen {
                Screen::Running { done, .. } => *done = true,
                Screen::Kinds { is_over, .. } => *is_over = true,
                _ => {}
            }
            return Change::Opened.into();
        }
        Change::Progress.into()
    }

    /// What the screen that is on wants done, where it is of the first part.
    fn work_of_screen(&self) -> Option<Work> {
        let hand = self.hand.card();
        Some(match &self.screen {
            Screen::Opening { .. } => {
                let Hand::File(path) = &self.hand else { return None };
                Work::Open { path: path.clone() }
            }
            Screen::Read { .. } => Work::Listen { way: self.listen },
            Screen::Use { what, .. } => Work::Use { what: what.clone(), seconds: 0 },
            Screen::Naming { saving: Some(name), .. } => {
                Work::Save { name: name.clone(), card: hand?.card, password: hand?.password, by: Saved::Person }
            }
            Screen::Naming { is_known: false, .. } => Work::Names { wanted: self.wanted(self.names) },
            Screen::Details { is_asking: true, .. } => {
                let hand = hand.filter(|hand| hand.country.as_str().is_empty())?;
                Work::Country { code: hand.country_code()? }
            }
            Screen::Running { work, done: false, .. } => work.clone(),
            _ => return None,
        })
    }

    /// What there is to do for the card that waits, while the screen has nothing to do. The first part does it, and what a
    /// program gets from here is read first.
    fn work_of_waiting(&self) -> Option<Work> {
        let is_first = matches!(self.screen, Screen::At(Place::Home(_)));
        let is_free = !matches!(self.screen, Screen::Opening { .. } | Screen::Running { .. });
        self.waiting.work(is_first).filter(|_| is_free)
    }

    /// Nobody asked for it, so nobody hears of what goes wrong: the card is still in memory then.
    fn waited(&mut self, work: &Work, told: Told<Found>) -> Step {
        match told {
            Told::Found(Found::Card { card, password }) => {
                self.waiting.found(Draft { card, password });
                Change::Corrected.into()
            }
            Told::Over(ending) => {
                self.waiting.is_over(work, ending);
                Change::Stay.into()
            }
            _ => Change::Stay.into(),
        }
    }

    fn is_at_waiting(&self) -> bool {
        let is_first = self.screen.part(&self.hand) == Part::Reading;
        is_first && self.work_of_screen().is_none() && self.work_of_waiting().is_some()
    }
}

/// The person picks a card that is saved.
fn pick_card() -> Step {
    let pick = Pick::new(Title::ours(WHICH), Kinds::of(&[".rfid"]), Line::of(FOLDER));
    Step::Go(Route::Errand(Errand::Pick(pick)))
}

/// The bytes of a card, on the keyboard.
fn bytes_of(card: &Badge) -> Screen {
    let text = card::bytes(card);
    let mut digits = Line::default();
    text.as_str().split(' ').flat_map(str::chars).for_each(|digit| _ = digits.push(digit));
    typed_in_hex(digits.as_str(), None)
}

/// As many digits as it has now.
fn typed_in_hex(digits: &str, of: Option<usize>) -> Screen {
    /// Two digits for each byte of the types that there are.
    const LENGTHS: [usize; 13] = [0, 2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24];
    let size = digits.len() / 2;
    let keyboard = Keyboard::new(Alphabet::Hex, 2 * size).with_lengths(LENGTHS.get(size..=size).unwrap_or_default());
    Screen::Bytes { keyboard: keyboard.clone().with_text(digits).unwrap_or(keyboard), of }
}

const OWN: [(Lead, u8); 15] = [
    (Lead::Tag(TagReadTechnology::Rfid), Part::Reading as u8),
    (Lead::Entry("tools"), Part::Tools as u8),
    (Lead::Entry("new"), Part::Tools as u8),
    (Lead::Entry("add.type"), Part::Tools as u8),
    (Lead::Entry("unlock.list"), Part::Tools as u8),
    (Lead::Entry("unlock.ready"), Part::Copying as u8),
    (Lead::Entry("recordings"), Part::Tools as u8),
    (Lead::File(".ask.raw"), Part::Tools as u8),
    (Lead::File(".psk.raw"), Part::Tools as u8),
    (Lead::Operation(Operation::TagCopy), Part::Copying as u8),
    (Lead::Operation(Operation::RfidKinds), Part::Tools as u8),
    (Lead::Operation(Operation::RfidUnlock), Part::Copying as u8),
    (Lead::Operation(Operation::RfidRecord), Part::Tools as u8),
    (Lead::Operation(Operation::RfidSend), Part::Tools as u8),
    (Lead::Operation(Operation::RfidAnalyze), Part::Tools as u8),
];

/// What leads here, with the kinds of card that are ours.
const LEADS: [(Lead, u8); OWN.len() + Protocol::ALL.len()] = {
    let mut leads = [OWN[0]; _];
    let mut at = 0;
    while at < leads.len() {
        leads[at] = match at.checked_sub(OWN.len()) {
            None => OWN[at],
            Some(kind) => (Lead::Kind(Protocol::ALL[kind].name()), Part::Reading as u8),
        };
        at += 1;
    }
    leads
};

impl Area for Rfid {
    const CARD: Card = Card {
        name: "rfid",
        title: Both("125 kHz", "125 kHz"),
        icon: Icon::Badge,
        is_in_menu: true,
        entries: &[
            Entry { name: "read", words: Both("Read a card", "Ler cartão") },
            Entry { name: "tools", words: Both("Card tools", "Mais para cartões") },
            Entry { name: "new", words: Both("New card or key", "Novo cartão ou chave") },
            Entry { name: "add.type", words: Both("New 125 kHz card", "Novo cartão 125 kHz") },
            Entry { name: "unlock.list", words: Both("Unlock a card", "Destravar cartão") },
            Entry { name: "unlock.ready", words: Both("Unlock a T5577", "Destravar T5577") },
            Entry { name: "recordings", words: Both("Recordings", "Gravações") },
        ],
        files: &[".rfid", ".ask.raw", ".psk.raw"],
        operations: &[
            Operation::TagRead,
            Operation::TagFacts,
            Operation::TagSave,
            Operation::TagEdit,
            Operation::TagUse,
            Operation::TagCopy,
            Operation::RfidKinds,
            Operation::RfidUnlock,
            Operation::RfidRecord,
            Operation::RfidSend,
            Operation::RfidAnalyze,
        ],
        guests: &[],
    };
    const PARTS: u8 = 3;
    const LEADS: &'static [(Lead, u8)] = &LEADS;
    type Options = Options;
    type Work = Work;
    type Found = Found;
    type Held = ();

    fn part(&self) -> u8 {
        self.screen.part(&self.hand) as u8
    }

    /// The methods below are of the first part. What does the same for every screen is short, and the other parts call it.
    fn code(part: u8) -> &'static dyn Door<Self> {
        const COPYING: u8 = Part::Copying as u8;
        const TOOLS: u8 = Part::Tools as u8;
        match part {
            COPYING => &Rest(copying::Copying),
            TOOLS => &Rest(tools::Tools),
            _ => &Whole,
        }
    }

    fn open(&mut self, to: To<'_>, around: &mut Around<'_, '_, Options>) -> Option<()> {
        match to {
            // What folded with a file in hand is there again as the one that it is.
            To::File(path) | To::Screen(At { entry: "", about: path, .. }) if !path.is_empty() => {
                self.begin_file(Line::whole(path)?, Screen::Opening { then: Then::Open });
            }
            // A recording has more than one thing to send, so none is meant. Its file does not lead here.
            To::Use(path) => {
                let path = Line::whole(path)?;
                let ends_after = around.settings().files.closes_after.get().unsigned_abs() * 1000;
                let what = What::File(path.clone());
                self.begin_file(path, Screen::Use { what, reader: Reader::Unknown, ends_after });
            }
            To::Screen(At { entry: "", row, .. }) => {
                self.enter(Place::Home(Home::of(row.unwrap_or(0))));
            }
            To::Screen(At { entry: "read", .. }) => self.enter(Place::Read),
            _ => return None,
        }
        Some(())
    }

    fn nature(&self) -> Nature {
        let signal = Says::Signal;
        let says = match &self.screen {
            Screen::Read { .. }
            | Screen::Copying { copying: Copying::Going, .. }
            | Screen::Unlocking { .. }
            | Screen::Record { .. }
            | Screen::Analyzing => signal(Signal::Working),
            Screen::Use { .. } | Screen::Sending { .. } => signal(Signal::Sending),
            Screen::At(Place::Found(_))
            | Screen::Saved { problem: None, .. }
            | Screen::Recorded { problem: None }
            | Screen::Copying { copying: Copying::Over(Copied::Done { .. }), .. }
            | Screen::Unlocked(Unlocked::Opened { .. } | Unlocked::Already) => signal(Signal::Done),
            Screen::Copying {
                copying: Copying::Over(Copied::NoChange | Copied::Locked | Copied::WriteDown { .. } | Copied::NoneThere),
                ..
            }
            | Screen::CopyReady { ready: Ready { there: There::Another, .. }, .. }
            | Screen::Unlocked(Unlocked::NoneThere | Unlocked::Another)
            | Screen::NoCard => signal(Signal::Attention),
            Screen::Saved { .. }
            | Screen::Recorded { .. }
            | Screen::Broken { details: None, .. }
            | Screen::Copying { copying: Copying::Over(Copied::Never), .. }
            | Screen::Unlocked(Unlocked::NoneOpened) => signal(Signal::Failed),
            Screen::Running { work: Work::Use { .. } | Work::Send { .. }, done: false } => signal(Signal::Sending),
            Screen::Running { done: false, .. } => signal(Signal::Working),
            Screen::Running { done: true, .. } if self.has_failed() => signal(Signal::Attention),
            Screen::Running { done: true, .. } => signal(Signal::Done),
            _ => Says::Nothing,
        };
        let end = match self.screen {
            Screen::Saved { problem: None, .. } | Screen::Recorded { problem: None } => Some(End::Screen(1500)),
            Screen::Use { ends_after, .. } if ends_after > 0 => Some(End::Screen(ends_after)),
            // The result of a program's work stays for a moment, so the program can read it before the screen goes.
            Screen::Running { done: true, .. } => Some(End::Screen(1000)),
            Screen::Kinds { is_over: true, .. } => Some(End::Screen(1000)),
            _ => None,
        };
        let is_awaited = matches!(
            self.screen,
            Screen::Read { .. }
                | Screen::Copying { copying: Copying::Going, .. }
                | Screen::Unlocking { .. }
                | Screen::Record { .. }
                | Screen::Analyzing
                | Screen::Running { done: false, .. }
        );
        Nature { says, end, is_awaited, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        view::show(self, to, sight);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        let (turn, now) = (around.settings().turn, around.now);
        self.is_touched(touch, around);
        // Whoever types a name has a Back of their own.
        let wanted = self.wanted(self.names);
        if let Screen::Naming { naming, saving, .. } = &mut self.screen {
            return match naming.touch(&wanted, touch, is_ok, turn, now) {
                Pressed::Here(change) => change.into(),
                Pressed::Save(name) => {
                    *saving = Some(name);
                    Change::Moved.into()
                }
                Pressed::Left => self.back(),
            };
        }
        if let Some(step) = self.touch_any(touch, is_ok) {
            return step;
        }
        if is_ok {
            return match &self.screen {
                Screen::At(place) => self.touch_ok(*place, around),
                Screen::Ways { selected } => {
                    self.listen = view::WAYS.get(*selected).map_or(Listen::Turns, |(_, listen)| *listen);
                    self.back()
                }
                Screen::Saved { name, problem: Some(code) } if needs_another(*code) => {
                    let naming = Naming::typing(name.as_str());
                    self.screen = Screen::Naming { naming, is_known: false, saving: None };
                    Change::Opened.into()
                }
                Screen::Saved { name, problem: Some(_) } => {
                    let saving = Some(name.clone());
                    self.screen = Screen::Naming { naming: Naming::default(), is_known: true, saving };
                    Change::Moved.into()
                }
                Screen::Details { .. } if self.is_saved() => self.go(Place::Edit(0)),
                Screen::Details { .. } => self.go(Place::Naming),
                _ => Change::Stay.into(),
            };
        }
        // Down stops what goes on, and says more of it.
        if touch == Touch::Press(Key::Down) {
            match &self.screen {
                Screen::Read { .. } => {
                    let selected = view::WAYS.iter().position(|(_, way)| *way == self.listen).unwrap_or(0);
                    return self.open_screen(Screen::Ways { selected });
                }
                Screen::At(Place::Ready) => return self.go(Place::Details),
                _ => {}
            }
        }
        if !matches!(touch, Touch::Press(_) | Touch::Repeat(_)) {
            return Change::Stay.into();
        }
        if let Screen::At(place) = self.screen {
            let Some(place) = self.select(place, touch) else { return Change::Stay.into() };
            self.screen = Screen::At(place);
            return Change::Moved.into();
        }
        match &mut self.screen {
            Screen::Ways { selected } => *selected = step(*selected, view::WAYS.len(), touch),
            Screen::Details { scroll, .. } => {
                scroll.touch(touch);
            }
            _ => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    fn end(&mut self, _: &mut Around<'_, '_, Options>) -> Step {
        match self.screen {
            Screen::Saved { problem: None, .. } => {
                self.way.cut(Place::is_of_thing);
                self.turn(Place::Ready)
            }
            Screen::Recorded { problem: None } => {
                self.way.cut(|place| place == Place::RecordReady);
                self.turn(Place::Recording(0))
            }
            Screen::Use { .. } => self.back(),
            // It was read here, and has a file now.
            Screen::Running { work: Work::Save { .. }, .. } if !self.way.is_empty() && self.is_saved() => {
                self.way.cut(Place::is_of_thing);
                self.turn(Place::Ready)
            }
            // A program's work is over and its result has been read, so the screen it opened over goes.
            Screen::Running { .. } | Screen::Kinds { .. } => self.back(),
            _ => Change::Stay.into(),
        }
    }

    fn stop(&mut self, _: &mut Around<'_, '_, Options>) -> Step {
        if self.is_at_waiting() {
            self.waiting.is_over(&Work::Waits, Ending::Stopped);
            return Change::Stay.into();
        }
        match &mut self.screen {
            Screen::Naming { saving: saving @ Some(_), .. } => *saving = None,
            Screen::Naming { is_known, .. } => *is_known = true,
            Screen::Numbers { is_saving, .. } => *is_saving = false,
            Screen::CopyReady { is_looking, .. } | Screen::UnlockReady { is_looking, .. } => *is_looking = false,
            Screen::Recordings(recordings) => recordings.is_stopped = true,
            // The number of the country is there, which is what the chip says.
            Screen::Details { is_asking, .. } => *is_asking = false,
            _ => return self.back(),
        }
        Change::Moved.into()
    }

    fn work(&self) -> Option<Work> {
        self.work_of_screen().or_else(|| self.work_of_waiting())
    }

    fn begins(&mut self, work: &Work) {
        if matches!(work, Work::Waits | Work::Draft { .. }) {
            return;
        }
        (self.fault, self.done, self.opened) = (None, Done::Nothing, None);
        match (work, &mut self.screen) {
            (Work::Listen { .. }, Screen::Read { hearing }) => *hearing = Hearing::Nothing,
            (Work::Use { .. }, Screen::Use { reader, .. }) => *reader = Reader::Unknown,
            (Work::Send { .. }, Screen::Sending { skips, .. }) => *skips = false,
            (Work::Record { .. }, Screen::Record { percent, .. }) => *percent = 0,
            (Work::Unlock { .. }, Screen::Unlocking { done, total, .. }) => (*done, *total) = (0, 0),
            (Work::Recordings { first }, Screen::Recordings(recordings)) => recordings.window.begins(*first),
            _ => {}
        }
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, Options>) -> Step {
        if matches!(work, Work::Waits | Work::Draft { .. }) {
            return self.waited(work, told);
        }
        if let Some(step) = self.hear_trouble(work, &told) {
            return step;
        }
        if self.is_measured() {
            return self.measured(work, told);
        }
        match (work, told) {
            (
                Work::Open { path } | Work::Use { what: What::File(path), .. },
                Told::Found(Found::Card { card, password }),
            ) => {
                self.hand = Hand::Card(InHand { password, path: Some(path.clone()), ..InHand::new(card) });
                match self.screen {
                    Screen::Opening { .. } => self.turn(Place::Ready),
                    _ => Change::Stay.into(),
                }
            }
            (Work::Open { .. } | Work::Use { .. }, Told::Over(Ending::Failed(code))) => self.did_not(code),
            (Work::Use { .. }, Told::Found(Found::Reader(is_near))) => {
                if let Screen::Use { reader, .. } = &mut self.screen {
                    *reader = if is_near { Reader::Near } else { Reader::Unknown };
                }
                Change::Progress.into()
            }
            (Work::Country { .. }, Told::Found(Found::Country(name))) => {
                if let Hand::Card(hand) = &mut self.hand {
                    hand.country = name;
                }
                Change::Stay.into()
            }
            (Work::Listen { .. }, Told::Found(Found::Hearing(new))) => {
                if let Screen::Read { hearing } = &mut self.screen {
                    *hearing = new;
                }
                Change::Progress.into()
            }
            (Work::Listen { .. }, Told::Found(Found::Card { card, .. })) => self.found(InHand::new(card)),
            (Work::Listen { .. }, Told::Over(Ending::Failed(code))) => self.fail(Broken::Elsewhere(code)),
            (Work::Names { .. }, Told::Found(Found::Free(free))) => {
                if let Screen::Naming { naming, .. } = &mut self.screen {
                    naming.know(free);
                }
                Change::Corrected.into()
            }
            (Work::Names { .. }, Told::Over(_)) => {
                if let Screen::Naming { is_known, .. } = &mut self.screen {
                    *is_known = true;
                }
                Change::Stay.into()
            }
            (Work::Save { .. }, Told::Found(Found::Taken(free))) => {
                let Screen::Naming { naming, saving, .. } = &mut self.screen else {
                    let name = free.as_str().rsplit('/').next().unwrap_or_default();
                    around.is_free(Line::from_format(format_args!("{name}.rfid")).as_str());
                    return Change::Stay.into();
                };
                *saving = None;
                naming.is_taken(&free).into()
            }
            (Work::Save { name, card, .. }, Told::Found(Found::Saved(path))) => {
                self.waiting.is_saved(card);
                if let Hand::Card(hand) = &mut self.hand {
                    hand.path = Some(path);
                }
                self.screen = Screen::Saved { name: name.clone(), problem: None };
                Change::Opened.into()
            }
            (Work::Save { name, .. }, Told::Over(Ending::Failed(code))) => {
                self.screen = Screen::Saved { name: name.clone(), problem: Some(code) };
                Change::Opened.into()
            }
            _ => Change::Stay.into(),
        }
    }

    fn returned(&mut self, with: Returned<'_>, _: &mut Around<'_, '_, Options>) -> Step {
        // Another area was over it, so what was being saved may not have been. The person says it again.
        match &mut self.screen {
            Screen::Naming { is_known, .. } => *is_known = true,
            Screen::Numbers { is_saving, .. } => *is_saving = false,
            _ => {}
        }
        match with {
            Returned::Answer(Answer::Path(path)) => {
                match (&self.screen, &mut self.hand) {
                    (Screen::At(Place::Edit(_)), Hand::Card(hand)) => hand.path = Some(path.clone()),
                    (Screen::At(Place::Recording(_)), Hand::Recording(recording)) => {
                        if let Some(moved) = Recording::of(path.as_str()) {
                            recording.path = moved.path;
                        }
                    }
                    (Screen::Unlocked(_), _) => {
                        self.hand = Hand::File(path.clone());
                        return self.open_screen(Screen::Opening { then: Then::Copy });
                    }
                    _ => {
                        self.hand = Hand::File(path.clone());
                        return self.open_screen(Screen::Opening { then: Then::Open });
                    }
                }
                Change::Returned.into()
            }
            Returned::Answer(Answer::Trashed(_) | Answer::Deleted) => self.drop_thing(),
            Returned::Left | Returned::Answer(_) => Change::Returned.into(),
            Returned::NotOpened(code) => {
                self.leave_behind();
                self.fail(Broken::Elsewhere(code))
            }
        }
    }

    fn retreat(&mut self, _: &mut Around<'_, '_, Options>) -> bool {
        !matches!(self.back(), Step::Leave)
    }

    fn fold(&self) -> Option<Spot> {
        if !self.way.is_empty() {
            return None;
        }
        let path = match &self.hand {
            Hand::File(path) => Some(path),
            Hand::Card(hand) => hand.path.as_ref(),
            _ => None,
        };
        match &self.screen {
            Screen::At(Place::Home(row)) => Some(Spot::new("rfid").on_row(row.at(false))),
            Screen::At(Place::Doors(doors, row)) => {
                let name = match doors {
                    Doors::Tools => "rfid.tools",
                    Doors::New => "rfid.new",
                    Doors::Unlock => "rfid.unlock.list",
                };
                Some(Spot::new(name).on_row(*row))
            }
            Screen::Recordings(recordings) => Some(Spot::new("rfid.recordings").on_row(recordings.selected)),
            Screen::Opening { then: Then::Open } | Screen::At(Place::Ready) => {
                Some(Spot::new("rfid").about(path?.clone()))
            }
            _ => None,
        }
    }

    fn is_unsaved(&self) -> bool {
        self.waiting.is_only_here() || matches!(self.screen, Screen::Naming { .. })
    }

    fn is_meant(&self, request: &Request<'_>) -> bool {
        self.is_about_hand(request)
    }

    fn ask(&mut self, request: &Request<'_>, around: &mut Around<'_, '_, Options>) -> Result<(), ProblemCode> {
        if self.is_about_hand(request) {
            return self.go_on_with(request).map_err(|wrong| around.refuses(wrong));
        }
        (self.asked, self.names) = (request.operation(), NewNames::of(around.settings()));
        self.ask_reading(request).map_err(|wrong| around.refuses(wrong))
    }

    fn found(&self) -> JobFound<'_> {
        self.gives()
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        let _ = scenes::all(give);
    }
}

/// Whether it is in a folder of its own, which its details say.
pub(crate) fn folder_of(hand: &InHand) -> Option<&str> {
    hand.path.as_ref().map(|path| folder(path.as_str()))
}
