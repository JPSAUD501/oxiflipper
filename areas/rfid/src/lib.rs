// SPDX-License-Identifier: GPL-3.0-only

//! Badges and key fobs at 125 kHz: a card is read, saved, used in the place of the real one, and copied to a blank. Most
//! of its screens are those that every card, tag and contact key has, and are in `oxiflipper-tags`.
//!
//! It is begun and not finished, so the device does not show it yet: nothing in the firmware has the antenna.

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_design::{Alphabet, Dial, Icon, Key, Keyboard, Line, Scroll, Signal, Text, Touch, Typing, leap, step};
use oxiflipper_protocol::oxi::{JobFound, Operation, ProblemCode, Request, TagCopyResultEnd, TagReadTechnology};
use oxiflipper_rfid::{Card as Badge, Protocol, t5577};
use oxiflipper_tags::{
    Broken, Chosen, Copied, Copying, Doors, Hearing, Menu, Menus, Naming, Pressed, Reader, Ready, Tag, There, Wanted,
    Wrong, needs_another,
};
use oxiflipper_ui::{
    Answer, Area, Around, At, Both, Card, CardTrouble, Change, Choice, End, Ending, Entry, Errand, Kinds, Language,
    Lead, Nature, Pick, Returned, Route, Says, Shown, Sight, Spot, Stays, Step, Target, Thing, Title, To, Told,
    options,
};

mod asked;
mod card;
mod job;
mod kinds;
mod scenes;
mod screen;
mod view;
mod waiting;
mod work;

use card::{Does, folder, numbers, with_number};
pub use card::{InHand, Kind};
pub use job::{Ports, work};
use screen::{Hand, Place, Purpose, Recordings, Screen, Then, Way};
pub use waiting::Draft;
use waiting::Waiting;
pub use work::{Done, First, Found, Half, Listen, Looked, Raw, Recording, Saved, Unlocked, Ways, What, Work, Written};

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

/// What a row of the menu of a recording does that only it has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Plays {
    Send(Half),
    WhichCard,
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
    /// The names that are offered are in it.
    language: Language,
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
        let (way, listen, language) = (Way::START, Listen::Turns, Language::English);
        Self {
            hand,
            screen,
            way,
            listen,
            old: None,
            new: None,
            waiting: Waiting::default(),
            draft: None,
            language,
            asked: None,
            id: Text::EMPTY,
            done: Done::Nothing,
            opened: None,
            fault: None,
        }
    }

    fn opening(path: Line, then: Then) -> Self {
        Self::new(Hand::File(path), Screen::Opening { then })
    }

    /// The screen of a place, as it is when somebody gets there.
    fn enter(&mut self, place: Place) {
        self.screen = match place {
            // The last row may be gone.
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

    /// To the question before a copy. From there Back leads to the menu of the card, and never to a list of passwords.
    fn ask_to_copy(&mut self) -> Step {
        self.way.cut(|place| matches!(place, Place::Locks | Place::CopyReady));
        self.turn(Place::CopyReady)
    }

    fn fail(&mut self, broken: Broken) -> Step {
        self.screen = Screen::Broken { broken, details: None };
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

    fn wanted(&self, language: Language) -> Wanted {
        let kind = self.hand.card().map(InHand::kind).unwrap_or_default();
        Wanted { sort: InHand::SORT, kind: Text::of(kind.as_str()), language }
    }

    /// What is typed is a type of card, whose numbers come next.
    fn begin_new(&mut self, kind: Kind) -> Step {
        self.draft = kind.blank();
        self.hand = Hand::Nothing;
        self.go(Place::Numbers(0))
    }

    /// The rows of [`Screen::Locks`]: the password that is offered, the last one, and the keyboard.
    fn locks(offered: Option<u32>, last: Option<u32>) -> [Option<(u32, bool)>; 2] {
        [offered.map(|password| (password, true)), last.map(|password| (password, false))]
    }

    fn lock_with(&mut self, password: u32, options: &mut Options) -> Step {
        options.password = Text::from_format(format_args!("{password:08X}"));
        self.new = Some(password);
        self.ask_to_copy()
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
            Place::Doors(doors, row) => {
                let door = doors.open(around.menu()).nth(row);
                match door.map(|door| (door.screen, door.about)) {
                    Some(("rfid.new", _)) => self.go(Place::Doors(Doors::New, 0)),
                    Some(("rfid.unlock.list", _)) => self.go(Place::Doors(Doors::Unlock, 0)),
                    Some(("rfid.recordings", _)) => self.go(Place::Recordings(0)),
                    Some(("rfid.add.type", _)) => self.go(Place::types(around.options.kind)),
                    Some(("rfid.unlock.ready", _)) => {
                        self.old = None;
                        self.go(Place::UnlockReady)
                    }
                    Some((screen, about)) => Step::Go(Route::Spot(Spot::new(screen).about(Line::of(about)))),
                    None => Change::Stay.into(),
                }
            }
            Place::Types(row) => {
                let Some(kind) = Kind::ALL.get(row).copied() else { return Change::Stay.into() };
                around.options.kind = kind;
                self.begin_new(kind)
            }
            Place::RecordReady => self.open_screen(Screen::Record { percent: 0 }),
            Place::Recording(row) => {
                let Some(recording) = self.hand.recording() else { return Change::Stay.into() };
                match recording_menu(recording).at(row) {
                    Some(Chosen::Area(Plays::Send(half))) => self.open_screen(Screen::Sending { half, skips: false }),
                    Some(Chosen::Area(Plays::WhichCard)) => self.open_screen(Screen::Analyzing),
                    Some(chosen) => self.touch_file(chosen, around),
                    None => Change::Stay.into(),
                }
            }
            _ => Change::Stay.into(),
        }
    }

    /// Another row of a place that has rows.
    fn select(&self, place: Place, touch: Touch, around: &Around<'_, '_, Options>) -> Option<Place> {
        let menu = |menu| self.hand.card().map_or(0, |hand| Menus::of(hand, menu).count());
        Some(match place {
            Place::Home(row) => {
                let rows = Home::rows(self.waits());
                Place::Home(*rows.get(step(row.at(self.waits()), rows.len(), touch))?)
            }
            Place::Found(row) => Place::Found(step(row, 3, touch)),
            Place::More(row) => Place::More(step(row, menu(Menu::Found), touch)),
            Place::Edit(row) => Place::Edit(step(row, menu(Menu::Saved), touch)),
            Place::Doors(doors, row) => Place::Doors(doors, step(row, doors.open(around.menu()).count(), touch)),
            Place::Types(row) => Place::Types(leap(row, Kind::ALL.len(), touch)),
            Place::Recording(row) => {
                let count = self.hand.recording().map_or(0, |recording| recording_menu(recording).count());
                Place::Recording(step(row, count, touch))
            }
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

    fn touch_numbers(&mut self, selected: usize) -> Step {
        let Some(draft) = self.draft else { return Change::Stay.into() };
        let rows = numbers(&draft).count();
        if let Some(number) = numbers(&draft).nth(selected) {
            if number.hex.is_some() {
                return self.open_screen(typed_in_hex(number.shown().as_str(), Some(selected)));
            }
            let digits = decimal(number.most).count();
            let text = Line::from_format(format_args!("{:0digits$}", number.value));
            return self.open_screen(Screen::Dial { dial: Dial::new(text.as_str()), at: selected });
        }
        match selected - rows {
            0 => self.open_screen(bytes_of(&draft)),
            _ if selected + 1 < number_rows(&draft) => Change::Stay.into(),
            _ if self.is_saved() => {
                self.screen = Screen::Numbers { selected, is_saving: true };
                Change::Moved.into()
            }
            _ => self.found(InHand::new(draft)),
        }
    }

    /// What was typed is the new draft, and its numbers are on again.
    fn take_draft(&mut self, card: Option<Badge>, selected: usize) -> Step {
        let Some(card) = card else { return Change::Stay.into() };
        self.draft = Some(card);
        self.way.cut(|place| matches!(place, Place::Numbers(_)));
        self.screen = Screen::Numbers { selected, is_saving: false };
        Change::Returned.into()
    }

    fn typed(&mut self, purpose: Purpose, password: u32, options: &mut Options) -> Step {
        match purpose {
            Purpose::Lock => self.lock_with(password, options),
            Purpose::Copy => {
                self.old = Some(password);
                self.ask_to_copy()
            }
            Purpose::Unlock => {
                self.old = Some(password);
                self.way.cut(|place| place == Place::UnlockReady);
                self.turn(Place::UnlockReady)
            }
        }
    }

    fn ask_password(&mut self, purpose: Purpose) -> Step {
        let keyboard = Keyboard::new(Alphabet::Hex, 8).with_lengths(&[8]);
        self.open_screen(Screen::Password { keyboard, purpose, is_warned: false })
    }

    /// The end of a copy.
    fn copied(&mut self, copied: Copied) -> Step {
        let password = match copied {
            Copied::Done { password, .. } => password,
            Copied::WriteDown { password, .. } => Some(password),
            _ => None,
        };
        if let (Some(_), Hand::Card(hand)) = (password, &mut self.hand) {
            hand.password = password;
            // What a program told us itself, it still has.
            if hand.path.is_none() && self.asked.is_none() {
                self.waiting.put(Draft { card: hand.card, password }, false);
            }
        }
        let Screen::Copying { there, .. } = self.screen else { return Change::Stay.into() };
        self.screen = Screen::Copying { copying: Copying::Over(copied), there };
        Change::Opened.into()
    }

    /// Something else is on the back now. What OK acts on is not the same any more, so no key from before counts.
    fn see(&mut self, card: Option<Badge>) -> Step {
        let wanted = self.hand.card().and_then(|hand| hand.card.as_written());
        match &mut self.screen {
            Screen::CopyReady { ready, heard, .. } if *heard != card || ready.there == There::Another => {
                *heard = card;
                ready.there = match card {
                    // It says so until there is one that can be named.
                    None if ready.there == There::Another => return Change::Stay.into(),
                    None => There::Silent,
                    card if card == wanted => There::Same,
                    Some(card) => There::One(Text::of(card.protocol().name())),
                };
            }
            Screen::UnlockReady { heard, .. } if *heard != card => *heard = card,
            _ => return Change::Stay.into(),
        }
        Change::Corrected.into()
    }

    /// A program's write, send or read runs on [`Screen::Running`] (or [`Screen::Kinds`]), and each fact it is told
    /// becomes part of the result. A stopped job keeps what it got until then.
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
            (Work::Copy { .. }, Told::Found(found)) => self.copied_fact(found),
            (Work::Unlock { .. }, Told::Found(found)) => self.unlocked_fact(found),
            (Work::Record { .. }, Told::Found(Found::Pulses(pulses))) => self.done = Done::Recorded { pulses: *pulses },
            (Work::Record { .. }, Told::Found(Found::Recording(recording))) => {
                self.hand = Hand::Recording(recording.clone());
            }
            (Work::Send { .. }, Told::Found(Found::Played { ms, holes })) => {
                self.done = Done::Sent { played: *ms, holes: *holes };
            }
            (Work::Analyze { .. }, Told::Found(Found::Looked(looked))) => self.done = Done::Looked(*looked),
            (Work::Use { .. }, Told::Found(Found::Reader(true))) => {
                let felt = if let Done::Used { felt } = self.done { felt } else { 0 };
                self.done = Done::Used { felt: felt + 1 };
            }
            _ => {}
        }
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

    /// What the screen that is on wants done.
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
            Screen::Naming { is_known: false, .. } => Work::Names { wanted: self.wanted(self.language) },
            Screen::Details { is_asking: true, .. } => {
                let hand = hand.filter(|hand| hand.country.as_str().is_empty())?;
                Work::Country { code: hand.country_code()? }
            }
            Screen::Locks { offered: None, .. } => Work::Suggest,
            Screen::CopyReady { is_looking: true, .. } | Screen::UnlockReady { is_looking: true, .. } => Work::Look,
            Screen::Copying { copying: Copying::Going, there } => {
                let InHand { card, path, .. } = hand?.clone();
                Work::Copy { card, there: *there, old: self.old, new: self.new, path, from: None }
            }
            Screen::Numbers { is_saving: true, .. } => Work::Keep { path: hand?.path.clone()?, card: self.draft? },
            Screen::Unlocking { there, last, .. } => {
                let first = First::of([self.old, *last].into_iter().flatten());
                Work::Unlock { there: *there, first, and_known: true }
            }
            Screen::Recordings(recordings) => Work::Recordings { first: recordings.wants()? },
            Screen::Record { .. } => Work::Record { stem: None, seconds: 0, ways: Ways::Both },
            Screen::Sending { half, .. } => Work::Send { path: self.hand.recording()?.file(*half), seconds: 0 },
            Screen::Analyzing => Work::Analyze { recording: self.hand.recording()?.clone() },
            Screen::Running { work, done: false } => work.clone(),
            Screen::Kinds { is_over: false, .. } => Work::Kinds,
            _ => return None,
        })
    }

    /// What there is to do for the card that waits, while the screen has nothing to do. What a program gets from here
    /// is read first.
    fn work_of_waiting(&self) -> Option<Work> {
        let is_first = matches!(self.screen, Screen::At(Place::Home(_)));
        let is_free = !matches!(self.screen, Screen::Opening { .. } | Screen::Running { .. } | Screen::Kinds { .. });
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
        self.work_of_screen().is_none() && self.work_of_waiting().is_some()
    }

    fn written(&self) -> Written {
        if let Done::Written(written) = self.done { written } else { Written::default() }
    }

    fn copied_fact(&mut self, found: &Found) {
        let mut written = self.written();
        match *found {
            Found::Had(card) => written.had = card,
            Found::Another => written.end = TagCopyResultEnd::OtherCard,
            Found::Copied(Copied::Done { chip, password }) => {
                (written.end, written.blank, written.password) = (TagCopyResultEnd::Copied, Some(chip), password);
            }
            Found::Copied(Copied::WriteDown { chip, password }) => {
                (written.end, written.blank, written.password) = (TagCopyResultEnd::Copied, Some(chip), Some(password));
            }
            Found::Copied(Copied::Same) => written.end = TagCopyResultEnd::Same,
            Found::Copied(Copied::NoChange | Copied::Locked) => written.end = TagCopyResultEnd::NoChange,
            Found::Copied(Copied::NoneThere) => written.end = TagCopyResultEnd::NoCardThere,
            Found::Copied(Copied::Never) => written.end = TagCopyResultEnd::OtherKind,
            _ => return,
        }
        self.done = Done::Written(written);
    }

    fn unlocked_fact(&mut self, found: &Found) {
        let mut written = self.written();
        match *found {
            Found::Passed(skipped) => written.skipped = skipped,
            Found::Unlocked(Unlocked::Opened { password, is_empty }) => {
                written.end = TagCopyResultEnd::Copied;
                written.kept_number = !is_empty;
                written.password = Some(password);
                self.opened = Some(password.to_be_bytes());
            }
            Found::Unlocked(Unlocked::Already) => {
                (written.end, written.kept_number) = (TagCopyResultEnd::Same, true);
            }
            Found::Unlocked(Unlocked::NoneThere) => written.end = TagCopyResultEnd::NoCardThere,
            Found::Unlocked(Unlocked::Another) => written.end = TagCopyResultEnd::OtherCard,
            Found::Unlocked(Unlocked::NoneOpened) => written.end = TagCopyResultEnd::NoChange,
            _ => return,
        }
        self.done = Done::Written(written);
    }
}

/// The person picks a card that is saved.
fn pick_card() -> Step {
    let files = Kinds::of(&[".rfid"]);
    let pick = Pick { title: Title::ours(WHICH), files, takes_folder: false, folder: Line::of(FOLDER) };
    Step::Go(Route::Errand(Errand::Pick(pick)))
}

/// The digits of a number, one by one.
fn decimal(number: u64) -> impl Iterator<Item = u64> {
    core::iter::successors(Some(number), |left| Some(left / 10).filter(|left| *left > 0))
}

/// The numbers, the bytes, what looks wrong and Done.
fn number_rows(card: &Badge) -> usize {
    numbers(card).count() + 2 + usize::from(card::wrong(card).is_some())
}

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

/// What was typed, with the type that the card has.
fn card_of(old: &Badge, digits: &str) -> Option<Badge> {
    let mut bytes = [0; 12];
    let bytes = bytes.get_mut(..old.data().len())?;
    for (at, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(digits.get(2 * at..2 * at + 2)?, 16).ok()?;
    }
    Badge::new(old.protocol(), bytes)
}

fn password_of(text: &str) -> Option<u32> {
    (text.len() == 8).then(|| u32::from_str_radix(text, 16).ok()).flatten()
}

fn recording_menu(recording: &Recording) -> Menus<Plays> {
    use oxiflipper_tags::Extra;

    const FIRST: Extra<Plays> =
        Extra { words: Both("Send ASK", "Enviar ASK"), note: "", sends: true, does: Plays::Send(Half::First) };
    const SECOND: Extra<Plays> =
        Extra { words: Both("Send PSK", "Enviar PSK"), note: "", sends: true, does: Plays::Send(Half::Second) };
    const WHICH: Extra<Plays> =
        Extra { words: Both("Which card?", "Qual cartão?"), note: "", sends: false, does: Plays::WhichCard };
    let extra: &'static [Extra<Plays>] = match recording.has {
        [true, true] => &[FIRST, SECOND, WHICH],
        [true, false] => &[FIRST, WHICH],
        [false, true] => &[SECOND, WHICH],
        [false, false] => &[],
    };
    Menus::new(Menu::File, extra)
}

/// What leads here, with the kinds of card that are ours.
const LEADS: [(Lead, u8); 1 + Protocol::ALL.len()] = {
    let mut leads = [(Lead::Tag(TagReadTechnology::Rfid), 0); _];
    let mut at = 0;
    while at < Protocol::ALL.len() {
        leads[1 + at] = (Lead::Kind(Protocol::ALL[at].name()), 0);
        at += 1;
    }
    leads
};

impl Area for Rfid {
    const CARD: Card = Card {
        name: "rfid",
        title: Both("125 kHz", "125 kHz"),
        icon: Icon::Card,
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
    const LEADS: &'static [(Lead, u8)] = &LEADS;
    type Options = Options;
    type Work = Work;
    type Found = Found;
    type Held = ();

    fn open(&mut self, to: To<'_>, around: &mut Around<'_, '_, Options>) -> Option<()> {
        let place = match to {
            To::File(path) | To::Screen(At { entry: "", about: path, .. }) if !path.is_empty() => {
                self.hand = Hand::File(Line::whole(path)?);
                self.screen = Screen::Opening { then: Then::Open };
                return Some(());
            }
            To::Use(path) => {
                // A recording has more than one thing to send, so none is meant.
                if Recording::of(path).is_some() {
                    return None;
                }
                let path = Line::whole(path)?;
                let ends_after = around.settings().files.closes_after.get().unsigned_abs() * 1000;
                let what = What::File(path.clone());
                self.hand = Hand::File(path);
                self.screen = Screen::Use { what, reader: Reader::Unknown, ends_after };
                return Some(());
            }
            To::Screen(At { entry, row, .. }) => {
                let row = row.unwrap_or(0);
                match entry {
                    "" => Place::Home(Home::of(row)),
                    "read" => Place::Read,
                    "tools" => Place::Doors(Doors::Tools, row),
                    "new" => Place::Doors(Doors::New, row),
                    "unlock.list" => Place::Doors(Doors::Unlock, row),
                    "add.type" => Place::types(around.options.kind),
                    "unlock.ready" => Place::UnlockReady,
                    "recordings" => Place::Recordings(row),
                    _ => return None,
                }
            }
            To::File(_) | To::Errand(_) => return None,
        };
        self.enter(place);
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
        let last = password_of(around.options.password.as_str());
        self.language = around.settings().language;
        let wanted = self.wanted(self.language);
        let is_down = touch == Touch::Press(Key::Down);
        // Once the person does anything, this is their screen, not the one a program asked for.
        if touch != Touch::Press(Key::Back) {
            self.asked = None;
        }
        // Those that type have a Back of their own.
        match &mut self.screen {
            Screen::Naming { naming, saving, .. } => {
                return match naming.touch(&wanted, touch, is_ok, turn, now) {
                    Pressed::Here(change) => change.into(),
                    Pressed::Save(name) => {
                        *saving = Some(name);
                        Change::Moved.into()
                    }
                    Pressed::Left => self.back(),
                };
            }
            Screen::Password { keyboard, purpose, is_warned } => {
                let purpose = *purpose;
                return match keyboard.touch(touch, is_ok, turn, now) {
                    Typing::Going => Change::Moved.into(),
                    Typing::Left => self.back(),
                    Typing::Saved => {
                        let Some(password) = password_of(keyboard.text()) else { return Change::Stay.into() };
                        if purpose == Purpose::Lock && !*is_warned && t5577::PASSWORDS.contains(&password) {
                            *is_warned = true;
                            let typed = Line::of(keyboard.text());
                            keyboard.offer(typed.as_str());
                            return Change::Corrected.into();
                        }
                        self.typed(purpose, password, around.options)
                    }
                };
            }
            Screen::Bytes { keyboard, of } => {
                return match keyboard.touch(touch, is_ok, turn, now) {
                    Typing::Going => Change::Moved.into(),
                    Typing::Left => self.back(),
                    Typing::Saved if let Some(at) = *of => {
                        let number = u64::from_str_radix(keyboard.text(), 16).ok();
                        let card = self.draft.zip(number).and_then(|(card, number)| with_number(&card, at, number));
                        self.take_draft(card, at)
                    }
                    Typing::Saved => {
                        let card = self.draft.and_then(|old| card_of(&old, keyboard.text()));
                        let row = card.map_or(0, |card| numbers(&card).count());
                        // On "Done", as nothing is left to type.
                        let last = card.map_or(row, |card| number_rows(&card) - 1);
                        self.take_draft(card, last)
                    }
                };
            }
            _ => {}
        }
        if touch == Touch::Press(Key::Back) {
            return match &mut self.screen {
                Screen::Broken { details: details @ Some(_), .. } => {
                    *details = None;
                    Change::Returned.into()
                }
                _ => self.back(),
            };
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
                Screen::Locks { selected, offered } => {
                    let row = Self::locks(*offered, last).into_iter().flatten().nth(*selected);
                    match row {
                        Some((password, _)) => self.lock_with(password, around.options),
                        None => self.ask_password(Purpose::Lock),
                    }
                }
                Screen::CopyReady { ready, heard, .. } if ready.may(InHand::SORT) => {
                    let there = *heard;
                    self.screen = Screen::Copying { copying: Copying::Going, there };
                    Change::Opened.into()
                }
                Screen::Copying { copying: Copying::Over(copied), .. } => {
                    if matches!(copied, Copied::Done { .. } | Copied::WriteDown { .. }) {
                        self.old = None;
                    }
                    self.ask_to_copy()
                }
                Screen::Numbers { selected, .. } => {
                    let selected = *selected;
                    self.touch_numbers(selected)
                }
                Screen::Dial { dial, at } => {
                    let (at, number) = (*at, dial.text().parse().ok());
                    let card = self.draft.zip(number).and_then(|(card, number)| with_number(&card, at, number));
                    self.take_draft(card, at)
                }
                Screen::UnlockReady { heard, .. } => {
                    let there = *heard;
                    self.way.cut(|place| place == Place::UnlockReady);
                    self.screen = Screen::Unlocking { there, last, done: 0, total: 0 };
                    Change::Opened.into()
                }
                Screen::Unlocked(Unlocked::Opened { .. } | Unlocked::Already) => pick_card(),
                Screen::Unlocked(Unlocked::NoneOpened) => self.ask_password(Purpose::Unlock),
                Screen::Unlocked(_) => self.turn(Place::UnlockReady),
                Screen::Recordings(recordings) => match recordings.selected.checked_sub(1) {
                    None => self.go(Place::RecordReady),
                    Some(at) => {
                        let Some(recording) = recordings.window.get(at).cloned() else { return Change::Stay.into() };
                        self.leave_behind();
                        self.hand = Hand::Recording(recording);
                        self.turn(Place::Recording(0))
                    }
                },
                Screen::NoCard => match self.hand.recording().and_then(Recording::half) {
                    Some(half) => self.open_screen(Screen::Sending { half, skips: false }),
                    None => Change::Stay.into(),
                },
                Screen::Recorded { problem: Some(_) } => {
                    self.screen = Screen::Record { percent: 0 };
                    Change::Opened.into()
                }
                Screen::Broken { broken, .. } => {
                    self.screen = Screen::Broken { broken: broken.clone(), details: Some(Scroll::default()) };
                    Change::Opened.into()
                }
                _ => Change::Stay.into(),
            };
        }
        // Down stops what goes on, and says more of it.
        if is_down {
            match &self.screen {
                Screen::Read { .. } => {
                    let selected = view::WAYS.iter().position(|(_, way)| *way == self.listen).unwrap_or(0);
                    return self.open_screen(Screen::Ways { selected });
                }
                Screen::At(Place::Ready) => return self.go(Place::Details),
                Screen::Copying { copying: Copying::Over(Copied::NoChange | Copied::Locked), .. } => {
                    return self.ask_password(Purpose::Copy);
                }
                Screen::UnlockReady { .. } => return self.ask_password(Purpose::Unlock),
                _ => {}
            }
        }
        if !matches!(touch, Touch::Press(_) | Touch::Repeat(_)) {
            return Change::Stay.into();
        }
        if let Screen::At(place) = self.screen {
            let Some(place) = self.select(place, touch, around) else { return Change::Stay.into() };
            self.screen = Screen::At(place);
            return Change::Moved.into();
        }
        match &mut self.screen {
            Screen::Ways { selected } => *selected = step(*selected, view::WAYS.len(), touch),
            Screen::Details { scroll, .. } | Screen::Broken { details: Some(scroll), .. } => {
                scroll.touch(touch);
            }
            Screen::Locks { selected, offered } => {
                let count = Self::locks(*offered, last).iter().flatten().count() + 1;
                *selected = step(*selected, count, touch);
            }
            Screen::Numbers { selected, .. } => {
                let count = self.draft.as_ref().map_or(0, number_rows);
                *selected = step(*selected, count, touch);
            }
            Screen::Dial { dial, .. } => {
                if let Touch::Press(key) | Touch::Repeat(key) = touch {
                    dial.press(key);
                }
            }
            Screen::Recordings(recordings) => {
                recordings.select(leap(recordings.selected, recordings.rows(), touch));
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
            // In the order of `work`.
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
            (Work::Record { .. }, Screen::Record { percent }) => *percent = 0,
            (Work::Unlock { .. }, Screen::Unlocking { done, total, .. }) => (*done, *total) = (0, 0),
            (Work::Recordings { first }, Screen::Recordings(recordings)) => recordings.window.begins(*first),
            _ => {}
        }
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, _: &mut Around<'_, '_, Options>) -> Step {
        if matches!(work, Work::Waits | Work::Draft { .. }) {
            return self.waited(work, told);
        }
        match &told {
            Told::Found(Found::Broken(error)) => {
                self.fault = Some(error.clone());
                return Change::Stay.into();
            }
            // Without its name a country still has its number.
            Told::Over(Ending::Failed(code)) if !matches!(work, Work::Country { .. }) => {
                if let Some(step) = self.card_trouble(*code) {
                    return step;
                }
            }
            _ => {}
        }
        // A write, send or read that a program asked for runs on its own screen, and its facts become the result.
        if matches!(self.screen, Screen::Running { .. } | Screen::Kinds { .. }) {
            return self.measured(work, told);
        }
        match (work, told) {
            (
                Work::Open { path } | Work::Use { what: What::File(path), .. },
                Told::Found(Found::Card { card, password }),
            ) => {
                self.hand = Hand::Card(InHand { password, path: Some(path.clone()), ..InHand::new(card) });
                match self.screen {
                    Screen::Opening { then: Then::Open } => self.turn(Place::Ready),
                    Screen::Opening { then: Then::Copy } => {
                        (self.old, self.new) = (None, None);
                        self.turn(Place::CopyReady)
                    }
                    _ => Change::Stay.into(),
                }
            }
            (Work::Open { .. }, Told::Found(Found::Recording(recording))) => {
                self.hand = Hand::Recording(recording);
                self.turn(Place::Recording(0))
            }
            (
                Work::Open { .. }
                | Work::Use { .. }
                | Work::Send { .. }
                | Work::Copy { .. }
                | Work::Unlock { .. }
                | Work::Recordings { .. }
                | Work::Analyze { .. },
                Told::Over(Ending::Failed(code)),
            ) => self.did_not(code),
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
            (Work::Listen { .. } | Work::Look, Told::Over(Ending::Failed(code))) => self.fail(Broken::Elsewhere(code)),
            (Work::Look, Told::Found(Found::There(card))) => self.see(card),
            (Work::Names { .. }, Told::Found(Found::Free(free))) => {
                if let Screen::Naming { naming, is_known, .. } = &mut self.screen {
                    naming.know(free);
                    *is_known = true;
                }
                Change::Corrected.into()
            }
            (Work::Names { .. }, Told::Over(Ending::Failed(_))) => {
                if let Screen::Naming { is_known, .. } = &mut self.screen {
                    *is_known = true;
                }
                Change::Stay.into()
            }
            (Work::Save { .. }, Told::Found(Found::Taken(number))) => {
                let Screen::Naming { naming, saving, .. } = &mut self.screen else { return Change::Stay.into() };
                *saving = None;
                naming.is_taken(number).into()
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
            (Work::Keep { card, .. }, Told::Over(Ending::Done)) => {
                if let Hand::Card(hand) = &mut self.hand {
                    (hand.card, hand.country) = (*card, Text::default());
                }
                self.back()
            }
            (Work::Keep { .. }, Told::Over(Ending::Failed(code))) => {
                if let Screen::Numbers { is_saving, .. } = &mut self.screen {
                    *is_saving = false;
                }
                self.leave_behind();
                self.did_not(code)
            }
            (Work::Suggest, Told::Found(Found::Password(password))) => {
                if let Screen::Locks { offered, .. } = &mut self.screen {
                    *offered = Some(password);
                }
                Change::Corrected.into()
            }
            (Work::Copy { .. }, Told::Found(Found::Copied(copied))) => self.copied(copied),
            (Work::Copy { .. }, Told::Found(Found::Another)) => {
                self.screen = self.copy_ready(There::Another);
                Change::Opened.into()
            }
            (Work::Unlock { .. }, Told::Progress { done: now, total: all }) => {
                if let Screen::Unlocking { done, total, .. } = &mut self.screen {
                    (*done, *total) = (now, all);
                }
                Change::Progress.into()
            }
            (Work::Unlock { .. }, Told::Found(Found::Unlocked(unlocked))) => {
                self.screen = Screen::Unlocked(unlocked);
                Change::Opened.into()
            }
            (Work::Recordings { .. }, Told::Found(Found::Row { at, recording })) => {
                if let Screen::Recordings(recordings) = &mut self.screen {
                    recordings.window.put(at, recording);
                }
                Change::Stay.into()
            }
            (Work::Recordings { .. }, Told::Found(Found::Count(count))) => {
                if let Screen::Recordings(recordings) = &mut self.screen {
                    recordings.window.ends(count);
                    recordings.selected = recordings.selected.min(count.into());
                }
                Change::Keys.into()
            }
            (Work::Record { .. }, Told::Progress { done, total }) => {
                if let Screen::Record { percent } = &mut self.screen {
                    *percent = (u64::from(done) * 100 / u64::from(total.max(1))).min(100) as u8;
                }
                Change::Progress.into()
            }
            (Work::Record { .. }, Told::Found(Found::Recording(recording))) => {
                self.hand = Hand::Recording(recording);
                self.screen = Screen::Recorded { problem: None };
                Change::Opened.into()
            }
            (Work::Record { .. }, Told::Over(Ending::Failed(code))) => {
                self.screen = Screen::Recorded { problem: Some(code) };
                Change::Opened.into()
            }
            (Work::Send { .. }, Told::Found(Found::Skips)) => {
                if let Screen::Sending { skips, .. } = &mut self.screen {
                    *skips = true;
                }
                Change::Progress.into()
            }
            (Work::Analyze { .. }, Told::Found(Found::Card { card, .. })) => self.found(InHand::new(card)),
            (Work::Analyze { .. }, Told::Found(Found::NoCard)) => {
                self.screen = Screen::NoCard;
                Change::Opened.into()
            }
            _ => Change::Stay.into(),
        }
    }

    fn returned(&mut self, with: Returned<'_>, _: &mut Around<'_, '_, Options>) -> Step {
        // Another area was over it, so what was being saved may not have been. The person says it again.
        match &mut self.screen {
            Screen::Naming { saving, .. } => *saving = None,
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
        let is_typing = match &self.screen {
            Screen::Naming { .. } | Screen::Password { .. } | Screen::Dial { .. } | Screen::Bytes { .. } => true,
            Screen::Numbers { .. } => self.draft.is_some_and(|draft| {
                let before = self.hand.card().map(|hand| hand.card).or_else(|| Kind(draft.protocol()).blank());
                before != Some(draft)
            }),
            _ => false,
        };
        self.waiting.is_only_here() || is_typing
    }

    fn ask(&mut self, request: &Request<'_>, _: &mut Around<'_, '_, Options>) -> Result<(), ProblemCode> {
        *self = Self::asked(request)?;
        Ok(())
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
