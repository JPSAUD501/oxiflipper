// SPDX-License-Identifier: GPL-3.0-only

//! Cards and tags at 13.56 MHz: one is read, saved, used in the place of the real one, copied to another tag, unlocked,
//! and looked into. What every card, tag and contact key has on its screens is in `oxiflipper-tags`.
//!
//! It is begun and not finished, so the device does not show it yet. The firmware can give its jobs the antenna, and no
//! task there starts one.

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_design::{Alphabet, Icon, Key, Keyboard, Line, Scroll, Signal, Text, Touch, Typing, leap, step};
use oxiflipper_protocol::oxi::{JobFound, NfcLogResult, Operation, ProblemCode, Reply, Request, TagReadTechnology};
use oxiflipper_tags::{Broken, Chosen, Doors, Hearing, Menu, Menus, Naming, Pressed, Reader, Tag, Wanted};
use oxiflipper_ui::{
    Answer, Area, Around, At, Both, Card, CardTrouble, Change, Door, End, Ending, Entry, Errand, Kinds, Language, Lead,
    Nature, NewNames, NoOptions, Pick, Returned, Route, Says, SdCard, Shown, Sight, Spot, Stays, Step, Target, Thing,
    Title, To, Told, Whole,
};
use oxiflipper_ultralight::Outcome;

mod asked;
mod card;
mod facts;
mod held;
mod job;
mod known;
mod said;
mod scenes;
mod screen;
mod terms;
mod view;
mod work;

use asked::{Asked, name_of};
use card::{Acts, Does, Felica, Find, Lacks, Second, Secrets, folder};
pub use card::{Classic, InHand, Kind, New, Number, Numbers, Plus, Uid, Unread};
pub use facts::{Fact, Style, Value, What, Word};
pub use held::Held;
use job::raw::PATIENCE;
pub use job::{Ports, converse, typed, work};

/// Between a command that asks a card one thing at a time and the job that has it.
pub mod line {
    pub use crate::job::line::{Answer, Choose, Chosen, Line, Question};
}

pub use known::{About, Called, Known, Missing};
use screen::{Hand, Place, Purpose, Rows, SaveLog, Screen, Then, Undoing, Way};
pub use terms::{Name, Term};
pub use work::{
    Answers, As, Chip, Commands, Copied, Data, Edit, Entry as Row, Exchange, Found, How, Level, Lines, LogWindow,
    Method, Note, Opening, Opens, Paged, Part, Place as Where, Risk, Room, Secret, Source, Talked, There,
    Told as Facts, Unlocked, Wants, Window, Work, Written,
};

/// Where cards are saved, here and in Momentum.
const FOLDER: &str = "/ext/nfc";
/// The last card that the person read and did not save yet. It is a file like any other, so it is still there after the
/// device was off.
const DRAFT: &str = "/ext/nfc/.draft.nfc";
const WHICH: Both = Both("Which card", "Qual cartão");

/// Whether the [`DRAFT`] has the card in hand.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Kept {
    /// It is not for the draft: it has a file, was made here, or was read by a program.
    Never,
    /// It gets there as soon as all of the card is in hand.
    Wanted,
    There,
    /// The SD card did not take it. The next one may.
    Out,
}

/// The rows of the first screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
enum Home {
    /// The card in hand, for as long as it is nowhere else. Whoever comes back comes for it.
    Waiting,
    Read,
    Saved,
    New,
    Unlock,
}

impl Home {
    const ALL: &[Self] = &[Self::Waiting, Self::Read, Self::Saved, Self::New, Self::Unlock];
    /// Those that are always there.
    const STAY: &[Self] = &[Self::Read, Self::Saved, Self::New, Self::Unlock];
}

/// The rows of [`Place::Inside`] that a card can have.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Inside {
    Known,
    Tickets,
    History,
    Contents,
    Keys,
    Passwords,
    Technical,
    Log,
    Undo,
    AnyPassword,
    OtherType,
}

/// The ways to open a tag, in the order of [`Place::Open`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum Opener {
    ItsReader,
    Amiibo,
    Xiaomi,
    Toniebox,
    TypeKey,
    TypeIt,
}

#[derive(Stays)]
pub struct Nfc {
    hand: Hand,
    screen: Screen,
    way: Way,
    /// Only for this reading. The next one takes a card for what gives most again.
    ways: As,
    wants: Wants,
    method: Method,
    /// The password of the tag that gets a copy, when the person typed it.
    password: Option<[u8; 4]>,
    /// The numbers that are being typed.
    draft: Option<Numbers>,
    kept: Kept,
    /// The person said that the card in the draft may go, and it did not go yet.
    is_throwing: bool,
    /// The card just came, and did not wait to be saved.
    is_news: bool,
    /// How many frames a reader and this card said since it was opened.
    frames: u32,
    style: Style,
    /// How the person wants what is new to be called.
    names: NewNames,
    /// A program opened it, for this.
    asked: Option<Asked>,
}

impl Default for Nfc {
    fn default() -> Self {
        Self::new(Hand::Nothing, Screen::At(Place::Home(Home::Read)), Style::plain(Language::English))
    }
}

impl Nfc {
    const fn new(hand: Hand, screen: Screen, style: Style) -> Self {
        Self {
            hand,
            screen,
            way: Way::START,
            ways: As::Best,
            wants: Wants::Hand,
            method: Method::Amiibo,
            password: None,
            draft: None,
            kept: Kept::Never,
            is_throwing: false,
            is_news: true,
            frames: 0,
            style,
            names: NewNames::START,
            asked: None,
        }
    }

    /// Begins with a file that nobody read yet.
    fn begin_file(&mut self, path: &str, screen: Screen) -> Option<()> {
        (self.hand, self.screen) = (Hand::File(Line::whole(path)?), screen);
        Some(())
    }

    /// The screen of a place, as it is when somebody gets there.
    fn enter(&mut self, place: Place) {
        self.settle_draft();
        self.screen = match place {
            Place::Read => Screen::Read { hearing: Hearing::Nothing },
            Place::Naming => Screen::Naming { naming: Naming::default(), is_known: false, saving: None },
            Place::Details => Screen::Details { scroll: Scroll::default() },
            Place::Inside(selected) => Screen::Inside { selected, is_saving: false },
            Place::Part(part) => Screen::Part { part, lines: None, scroll: Scroll::default() },
            Place::Contents(level, selected) => Screen::Contents(Rows::on_row(level, selected)),
            Place::Data(data) => Screen::Data { data, window: None, scroll: Scroll::default(), is_text: false },
            Place::Log => Screen::Log { window: None, scroll: Scroll::end() },
            Place::Numbers(selected) => Screen::Numbers { selected, is_saving: false },
            Place::CopyReady => {
                let is_looking = self.hand.card().is_some_and(InHand::is_whole);
                Screen::CopyReady { there: None, is_looking }
            }
            Place::OpenReady => Screen::OpenReady { prepared: None, is_asking: true },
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

    fn turn_screen(&mut self, screen: Screen) -> Step {
        self.screen = screen;
        Change::Opened.into()
    }

    /// A card that is nowhere else is not lost by it: the first screen shows that it waits, and only there Back leaves.
    /// One that is in the draft too waits there, so whoever did not come through the first screen does not go out by it.
    fn back(&mut self) -> Step {
        let is_home = matches!(self.screen, Screen::At(Place::Home(_)));
        let place = match self.way.pop() {
            None if self.kept == Kept::There => return Step::Leave,
            Some(Place::Home(_)) | None if self.is_waiting() && !is_home => Place::Home(Home::Waiting),
            Some(Place::Home(Home::Waiting)) => Place::Home(Home::Read),
            Some(place) => place,
            None => return Step::Leave,
        };
        self.enter(place);
        Change::Returned.into()
    }

    /// Whether the card in hand has something that no file has. One of a program is not here, and nor is a tag that was only
    /// read to be opened.
    fn is_waiting(&self) -> bool {
        let is_own = self.asked.as_ref().is_some_and(Asked::is_its_own);
        let is_wanted = self.wants == Wants::Hand || matches!(&self.screen, Screen::Unlocked(how) if how.is_open());
        let hand = self.hand.card();
        !is_own && is_wanted && hand.is_some_and(|hand| hand.kind.is_supported() && hand.is_unsaved())
    }

    /// The card in hand is another than before, and so is the draft to be.
    fn keep_again(&mut self) {
        if self.kept != Kept::Never {
            self.kept = Kept::Wanted;
        }
    }

    /// Whether the draft is to be written now. A card that was read only in part is not for it.
    fn is_to_keep(&self) -> bool {
        self.kept == Kept::Wanted
            && self.is_waiting()
            && self.hand.card().is_some_and(|hand| hand.path.is_none() && hand.is_whole())
    }

    /// The draft is no file with a name: a card that comes from it is as one that was just read.
    fn settle_draft(&mut self) {
        if let Some(hand) = self.hand.card_mut()
            && hand.path.as_ref().is_some_and(is_draft)
        {
            hand.path = None;
            (self.kept, self.is_news) = (if hand.is_unkept { Kept::Wanted } else { Kept::There }, false);
        }
    }

    fn let_go(&mut self) {
        (self.hand, self.kept) = (Hand::Nothing, Kept::Never);
    }

    /// Whether a copy of the card in hand is written page by page.
    fn has_pages(&self) -> bool {
        self.hand.card().is_some_and(|hand| matches!(hand.kind, Kind::Ultralight { .. }))
    }

    /// Whether the person typed something, or got a password from a reader, that nobody did anything with yet.
    fn is_typing(&self) -> bool {
        match &self.screen {
            Screen::Naming { naming, .. } => naming.is_typing(),
            Screen::Password { .. } | Screen::Bytes { .. } => true,
            Screen::Numbers { .. } => self.draft != self.hand.card().map(Numbers::of),
            Screen::OpenReady { .. } | Screen::Unlocking { .. } => matches!(self.method, Method::Reader(_)),
            _ => false,
        }
    }

    fn homes(&self) -> &'static [Home] {
        if self.is_waiting() { Home::ALL } else { Home::STAY }
    }

    /// Does something that ends the card in hand, or asks first when it is nowhere else.
    fn go_on(&mut self, then: Then) -> Step {
        if !self.is_waiting() {
            return self.go_on_without(then);
        }
        if let Then::Another(_) = then {
            self.wants = Wants::Hand;
            self.way.cut(Place::is_of_thing);
            self.way.push(self.found_place());
        }
        self.go(Place::Losing(then, 0))
    }

    fn go_on_without(&mut self, then: Then) -> Step {
        match then {
            Then::Home(Home::Read) => self.read(As::Best),
            Then::Home(Home::Saved) => pick_card(Line::of(FOLDER)),
            Then::Home(Home::New) => self.go(Place::Add(0)),
            Then::Home(Home::Unlock) => self.go(Place::Unlocks(0)),
            Then::Home(Home::Waiting) => Change::Stay.into(),
            Then::ReadAgain => {
                self.way.cut(Place::is_of_thing);
                self.ways = As::Best;
                self.turn(Place::Read)
            }
            Then::OtherKind(row) => {
                let Some((_, ways)) = view::kinds(self.hand.card().map(|hand| hand.kind)).get(row) else {
                    return Change::Stay.into();
                };
                self.way.cut(|place| place == Place::Read || place.is_of_thing());
                self.ways = *ways;
                self.turn(Place::Read)
            }
            Then::Another(wants) => {
                // The one that was opened is not that one.
                if self.hand.path().is_none() {
                    self.let_go();
                }
                self.wants = wants;
                self.turn(Place::OpenReady)
            }
        }
    }

    /// The card that waits is on again, or its file gets the rest of it.
    fn see_waiting(&mut self) -> Step {
        self.is_news = false;
        if self.hand.path().is_some() { self.open_screen(Screen::Keeping) } else { self.go(self.found_place()) }
    }

    /// What was found, as it is when somebody gets there.
    fn found_place(&self) -> Place {
        Place::Found(self.hand.card().map_or(0, InHand::first_find))
    }

    /// The card is gone, and so are its screens. Who picked it from the list is there again, on what took its place.
    fn drop_thing(&mut self) -> Step {
        let path = self.hand.path().cloned();
        self.way.cut(Place::is_of_thing);
        self.let_go();
        let step = self.back();
        match (&self.screen, path) {
            (Screen::At(Place::Home(Home::Saved)), Some(path)) if !matches!(step, Step::Leave) => pick_card(path),
            _ => step,
        }
    }

    fn fail(&mut self, broken: Broken) -> Step {
        self.turn_screen(Screen::Broken { broken, details: None })
    }

    /// The SD card is in the way. The screen under that stays as it is: what reads begins again, and what writes waits
    /// for a key.
    fn wait_for_card(&self, trouble: CardTrouble) -> Step {
        let (name, path) = match &self.screen {
            Screen::Storing { path, .. } => (name_of(path), Some(path)),
            _ => (self.hand.name(self.style), self.hand.path()),
        };
        let trouble = trouble.at(Line::of(path.map_or(FOLDER, |path| folder(path.as_str()))));
        Step::Card(if name.as_str().is_empty() { trouble } else { trouble.titled(Title::Theirs(name)) })
    }

    /// Whether the emulated tag takes any password. The switch is on the screen before the file has it.
    fn switch_any(&mut self, is_going: bool) {
        if let Some(takes) = self.hand.card_mut().and_then(|hand| hand.has.takes_any.as_mut()) {
            *takes = !*takes;
        }
        if let Screen::Inside { is_saving, .. } = &mut self.screen {
            *is_saving = is_going;
        }
    }

    /// What was read or made, with nothing but the first screens under it.
    fn found(&mut self, card: InHand) -> Step {
        let is_supported = card.kind.is_supported();
        (self.hand, self.frames, self.wants) = (Hand::Card(card), 0, Wants::Hand);
        // Back is for this card, and does not read the next one in its place.
        self.way.cut(|place| place == Place::Read || place.is_of_thing());
        self.turn_screen(if is_supported { Screen::At(self.found_place()) } else { Screen::NotYet })
    }

    /// The first screen of a card that has a file: the one that waits for "Use", or its details when somebody knows it or
    /// when it has no use. One that comes from the draft still waits for its name.
    fn saved_one(&mut self) -> Step {
        self.settle_draft();
        let Some(hand) = self.hand.card() else { return Change::Stay.into() };
        let screen = match hand.kind.acts() {
            _ if !hand.kind.is_supported() => Screen::NotYet,
            _ if hand.path.is_none() => Screen::At(Place::Found(hand.first_find())),
            _ if hand.known.name.is_some() => Screen::Details { scroll: Scroll::default() },
            Acts::Never => Screen::Details { scroll: Scroll::default() },
            Acts::Whole | Acts::Number => Screen::At(Place::Ready),
        };
        self.turn_screen(screen)
    }

    /// The first screen of the card in hand, wherever it comes from.
    fn first_screen(&mut self) -> Step {
        self.settle_draft();
        match self.hand.card() {
            Some(InHand { path: Some(_), .. }) => {
                self.way.cut(Place::is_of_thing);
                self.saved_one()
            }
            Some(_) => {
                self.way.cut(Place::is_of_thing);
                self.turn(self.found_place())
            }
            None => self.back(),
        }
    }

    /// Whether the person can try the same way once more. What a program tried is over, and it says it again itself.
    pub(crate) fn opens_again(&self) -> bool {
        self.asked.is_none()
    }

    /// What was read of the tag that has no password, over the first screen of it.
    fn see_details(&mut self) -> Step {
        let step = self.see_opened();
        if matches!(self.screen, Screen::Details { .. }) { step } else { self.go(Place::Details) }
    }

    /// The tag that was opened, which is the card in hand from now on.
    fn see_opened(&mut self) -> Step {
        self.wants = Wants::Hand;
        self.first_screen()
    }

    fn thing(&self) -> Option<Thing> {
        let path = self.hand.card()?.path.clone()?;
        Some(Thing { path, name: self.hand.name(self.style), parts: Kinds::of(&[".nfc", ".shd"]) })
    }

    fn wanted(&self) -> Wanted {
        let kind = self.hand.card().map(|hand| hand.kind_of_file(self.style.language)).unwrap_or_default();
        Wanted { sort: InHand::SORT, kind, names: self.names }
    }

    fn use_it(&mut self, ends_after: u32) -> Step {
        self.open_screen(Screen::Use {
            reader: Reader::Unknown,
            wrote: false,
            log: view::no_log(),
            shown: None,
            ends_after,
            seconds: 0,
        })
    }

    fn read(&mut self, ways: As) -> Step {
        self.ways = ways;
        self.go(Place::Read)
    }

    /// The rows of [`Place::Inside`] for the card in hand.
    fn inside(&self) -> impl Iterator<Item = Inside> {
        let hand = self.hand.card();
        let frames = self.frames;
        let all = [
            Inside::Known,
            Inside::Tickets,
            Inside::History,
            Inside::Contents,
            Inside::Keys,
            Inside::Passwords,
            Inside::Technical,
            Inside::Log,
            Inside::Undo,
            Inside::AnyPassword,
            Inside::OtherType,
        ];
        all.into_iter().filter(move |row| {
            hand.is_some_and(|hand| match row {
                Inside::Known => hand.known.has_more,
                Inside::Tickets => hand.known.has_tickets,
                Inside::History => hand.known.has_uses,
                Inside::Contents => hand.has.contents,
                Inside::Keys => hand.has.secrets == Secrets::Keys,
                Inside::Passwords => hand.has.secrets == Secrets::Passwords,
                Inside::Technical => true,
                Inside::Log => frames > 0,
                Inside::Undo => hand.is_changed && hand.path.is_some(),
                Inside::AnyPassword => hand.has.takes_any.is_some(),
                Inside::OtherType => hand.path.is_none() && view::kinds(Some(hand.kind)).len() > 1,
            })
        })
    }

    /// The ways that make sense for the tag in hand, or for the one that is wanted, with the likely one first.
    fn openers(&self) -> &'static [Opener] {
        use oxiflipper_ultralight::Model;
        const NTAG: &[Opener] = &[Opener::ItsReader, Opener::Amiibo, Opener::Xiaomi, Opener::TypeIt];
        // Assumed: figures are NTAG215, and the filters of an air purifier are NTAG213.
        const OF_FIGURES: &[Opener] = &[Opener::Amiibo, Opener::ItsReader, Opener::Xiaomi, Opener::TypeIt];
        const OF_FILTERS: &[Opener] = &[Opener::Xiaomi, Opener::ItsReader, Opener::Amiibo, Opener::TypeIt];
        // Nothing is known of the tag yet, so the device cannot stand in for it.
        const ANY_NTAG: &[Opener] = &[Opener::Amiibo, Opener::Xiaomi, Opener::TypeIt];
        const SLIX: &[Opener] = &[Opener::Toniebox, Opener::TypeIt];
        match (self.wants, self.hand.card().map(|hand| hand.kind)) {
            (Wants::Ntag, _) => ANY_NTAG,
            (Wants::SlixL, _) | (Wants::Hand, Some(Kind::Slix(_))) => SLIX,
            (Wants::Hand, Some(kind)) if has_key(kind) => &[Opener::TypeKey],
            (Wants::Hand, Some(Kind::Ultralight { model: Model::Ntag215, .. })) => OF_FIGURES,
            (Wants::Hand, Some(Kind::Ultralight { model: Model::Ntag213, .. })) => OF_FILTERS,
            (Wants::Hand, _) => NTAG,
        }
    }

    /// With one way only, that one opens at once.
    fn open_ways(&mut self) -> Step {
        match self.openers() {
            [only] => {
                let only = *only;
                self.open_with(only)
            }
            _ => self.go(Place::Open(0)),
        }
    }

    fn open_with(&mut self, opener: Opener) -> Step {
        let method = match opener {
            Opener::ItsReader => return self.open_screen(Screen::Listening { says_nothing: false, seconds: 0 }),
            Opener::TypeKey | Opener::TypeIt => return self.type_password(Purpose::Open),
            Opener::Amiibo => Method::Amiibo,
            Opener::Xiaomi => Method::Xiaomi,
            Opener::Toniebox => Method::Toniebox,
        };
        self.method = method;
        self.go(Place::OpenReady)
    }

    fn type_password(&mut self, purpose: Purpose) -> Step {
        let is_key = purpose == Purpose::Open && self.hand.card().is_some_and(|hand| has_key(hand.kind));
        let keyboard = if is_key {
            Keyboard::new(Alphabet::Hex, 32).with_lengths(&[32])
        } else {
            Keyboard::new(Alphabet::Hex, 8).with_lengths(&[8])
        };
        self.open_screen(Screen::Password { keyboard, purpose })
    }

    fn touch_menu(&mut self, chosen: Chosen<Does>, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let Some(thing) = (match chosen {
            Chosen::Area(does) => {
                return match does {
                    Does::Use => self.use_it(0),
                    Does::Rest => {
                        self.wants = Wants::Hand;
                        self.open_ways()
                    }
                    Does::Copy => {
                        self.password = None;
                        self.go(Place::CopyReady)
                    }
                    Does::Numbers => {
                        self.draft = self.hand.card().map(Numbers::of);
                        self.go(Place::Numbers(0))
                    }
                    Does::Inside => self.go(Place::Inside(0)),
                };
            }
            Chosen::Details => return self.go(Place::Details),
            Chosen::ReadAgain => return self.go_on(Then::ReadAgain),
            _ => self.thing(),
        }) else {
            return Change::Stay.into();
        };
        Step::Go(Route::Errand(match chosen {
            Chosen::Rename => Errand::Name(thing),
            Chosen::Place => Errand::Place(thing),
            Chosen::Delete => {
                let name = self.hand.card().map_or(thing.name, |hand| hand.full_name(self.style));
                Errand::Delete(Thing { name, ..thing })
            }
            Chosen::Favorite => {
                let target = Target::Thing(thing.path);
                let is_there = around.favorites().row(&target).is_some();
                let done = match is_there {
                    true => around.favorites().remove(&target).map(drop),
                    false => around.favorites().add(target, None).map(drop),
                };
                return match done {
                    Ok(()) => Change::Moved.into(),
                    Err(code) => {
                        self.leave_behind();
                        self.fail(Broken::Outside(code))
                    }
                };
            }
            Chosen::Area(_) | Chosen::ReadAgain | Chosen::Details => return Change::Stay.into(),
        }))
    }

    fn touch_inside(&mut self, row: usize) -> Step {
        let Some(row) = self.inside().nth(row) else { return Change::Stay.into() };
        let place = match row {
            Inside::Known => Place::Part(Part::Known),
            Inside::Tickets => Place::Contents(Level::Tickets, 0),
            Inside::History => Place::Contents(Level::History, 0),
            // Of what is in the memory, only these two have places with names. The rest is bytes from the first to the last.
            Inside::Contents => match self.hand.card().map(|hand| hand.kind) {
                Some(Kind::Desfire { .. } | Kind::Felica(_)) => Place::Contents(Level::Top, 0),
                _ => Place::Data(Data::Whole),
            },
            Inside::Keys | Inside::Passwords => Place::Part(Part::Secrets),
            Inside::Technical => Place::Part(Part::Technical),
            Inside::Log => Place::Log,
            Inside::Undo => Place::Undo(0),
            Inside::OtherType => Place::Kinds { of_card: true, row: 0 },
            Inside::AnyPassword => {
                self.switch_any(true);
                return Change::Moved.into();
            }
        };
        self.go(place)
    }

    fn touch_ok(&mut self, place: Place, around: &mut Around<'_, '_, NoOptions>) -> Step {
        match place {
            Place::Home(Home::Waiting) => self.see_waiting(),
            Place::Home(row) => self.go_on(Then::Home(row)),
            Place::Losing(_, 0) if self.hand.path().is_some() => self.turn_screen(Screen::Keeping),
            Place::Losing(_, 0) => self.turn(Place::Naming),
            Place::Losing(then, _) => {
                if let Some(place) = self.way.pop() {
                    self.enter(place);
                }
                self.is_throwing = self.kept != Kept::Never;
                let step = self.go_on_without(then);
                self.let_go();
                step
            }
            Place::Kinds { of_card: true, row } => self.go_on(Then::OtherKind(row)),
            Place::Kinds { of_card: false, row } => {
                let Some((_, ways)) = view::kinds(None).get(row) else { return Change::Stay.into() };
                self.way.cut(|place| place == Place::Read);
                self.ways = *ways;
                self.turn(Place::Read)
            }
            Place::Found(row) => match self.hand.card().and_then(|hand| hand.finds().get(row).copied()) {
                Some(Find::Save) => self.go(Place::Naming),
                Some(Find::Second(Second::Use)) => self.use_it(0),
                Some(Find::Second(Second::Details)) => self.go(Place::Details),
                Some(Find::Second(Second::Rest)) => {
                    self.wants = Wants::Hand;
                    self.open_ways()
                }
                Some(Find::Second(Second::GoOn)) => self.open_screen(Screen::Reading {
                    goes_on: true,
                    place: Where::Here,
                    done: 0,
                    total: 0,
                    is_over: false,
                }),
                Some(Find::More) => self.go(Place::More(0)),
                None => Change::Stay.into(),
            },
            Place::Ready => self.use_it(0),
            Place::More(row) | Place::Edit(row) => {
                let menu = if matches!(place, Place::More(_)) { Menu::Found } else { Menu::Saved };
                match self.hand.card().and_then(|hand| Menus::of(hand, menu).at(row)) {
                    Some(chosen) => self.touch_menu(chosen, around),
                    None => Change::Stay.into(),
                }
            }
            Place::Add(row) => match New::ALL.get(row) {
                Some(new) => self.open_screen(Screen::Making(*new)),
                None => Change::Stay.into(),
            },
            Place::Undo(0) => self.back(),
            Place::Undo(_) => self.turn_screen(Screen::Undoing(Undoing::Going(0))),
            Place::Prepare(_, 0) => self.turn(Place::CopyReady),
            Place::Prepare(uid, _) => self.copy(There { uid, fits: true }, true),
            Place::Unlocks(row) => {
                let Some(door) = Doors::Unlock.open(around.menu()).nth(row) else { return Change::Stay.into() };
                match self.unlock_about(door.about) {
                    Some(place) => self.go(place),
                    None => Step::Go(Route::Spot(Spot::new(door.screen).about(Line::of(door.about)))),
                }
            }
            Place::Open(row) => match self.openers().get(row) {
                Some(opener) => {
                    let opener = *opener;
                    self.open_with(opener)
                }
                None => Change::Stay.into(),
            },
            _ => Change::Stay.into(),
        }
    }

    /// Where a row of the list of what can be unlocked leads, when it is one of ours.
    fn unlock_about(&mut self, about: &str) -> Option<Place> {
        (self.wants, self.method) = match about {
            "amiibo" => (Wants::Ntag, Method::Amiibo),
            "xiaomi" => (Wants::Ntag, Method::Xiaomi),
            "toniebox" => (Wants::SlixL, Method::Toniebox),
            "ntag" => (Wants::Ntag, self.method),
            "slix-l" => (Wants::SlixL, self.method),
            _ => return None,
        };
        self.let_go();
        Some(if matches!(about, "ntag" | "slix-l") { Place::Open(0) } else { Place::OpenReady })
    }

    /// Another row of a place that has rows.
    fn select(&self, place: Place, touch: Touch, around: &Around<'_, '_, NoOptions>) -> Option<Place> {
        let menu = |menu| self.hand.card().map_or(0, |hand| Menus::of(hand, menu).count());
        Some(match place {
            Place::Home(row) => {
                let homes = self.homes();
                let at = homes.iter().position(|home| *home == row).unwrap_or(0);
                Place::Home(homes.get(step(at, homes.len(), touch)).copied()?)
            }
            Place::Losing(then, row) => Place::Losing(then, step(row, 2, touch)),
            Place::Kinds { of_card, row } => {
                let kind = if of_card { self.hand.card().map(|hand| hand.kind) } else { None };
                Place::Kinds { of_card, row: leap(row, view::kinds(kind).len(), touch) }
            }
            Place::Found(row) => Place::Found(step(row, 3, touch)),
            Place::More(row) => Place::More(step(row, menu(Menu::Found), touch)),
            Place::Edit(row) => Place::Edit(step(row, menu(Menu::Saved), touch)),
            Place::Add(row) => Place::Add(leap(row, New::ALL.len(), touch)),
            Place::Undo(row) => Place::Undo(step(row, 2, touch)),
            Place::Prepare(uid, row) => Place::Prepare(uid, step(row, 2, touch)),
            Place::Unlocks(row) => Place::Unlocks(step(row, Doors::Unlock.open(around.menu()).count(), touch)),
            Place::Open(row) => Place::Open(step(row, self.openers().len(), touch)),
            _ => return None,
        })
    }

    fn touch_numbers(&mut self, selected: usize) -> Step {
        let Some(draft) = self.draft else { return Change::Stay.into() };
        let Some(number) = draft.rows().get(selected).copied() else {
            self.screen = Screen::Numbers { selected, is_saving: true };
            return Change::Moved.into();
        };
        let value = draft.get(number);
        let mut digits = Line::default();
        for byte in value.bytes() {
            for digit in [byte >> 4, byte & 0xF] {
                digits.push(char::from_digit(digit.into(), 16).unwrap_or('0').to_ascii_uppercase());
            }
        }
        let keyboard = match value.bytes().len() {
            1 => Keyboard::new(Alphabet::Hex, 2).with_lengths(&[2]),
            2 => Keyboard::new(Alphabet::Hex, 4).with_lengths(&[4]),
            4 => Keyboard::new(Alphabet::Hex, 8).with_lengths(&[8]),
            7 => Keyboard::new(Alphabet::Hex, 14).with_lengths(&[14]),
            8 => Keyboard::new(Alphabet::Hex, 16).with_lengths(&[16]),
            _ => Keyboard::new(Alphabet::Hex, 20).with_lengths(&[20]),
        };
        let keyboard = keyboard.clone().with_text(digits.as_str()).unwrap_or(keyboard);
        self.open_screen(Screen::Bytes { keyboard, number })
    }

    /// The numbers are on again, with what was typed.
    fn take_draft(&mut self, draft: Numbers, number: Number) -> Step {
        let selected = draft.rows().iter().position(|row| *row == number).unwrap_or(0);
        self.draft = Some(draft);
        self.way.cut(|place| matches!(place, Place::Numbers(_)));
        self.screen = Screen::Numbers { selected, is_saving: false };
        Change::Returned.into()
    }

    fn is_right(&self, numbers: &Numbers) -> bool {
        self.hand.card().is_none_or(|hand| hand.kind.takes(&numbers.uid))
    }

    fn touch_part(&mut self) -> Step {
        let Screen::Part { lines: Some(lines), .. } = &self.screen else { return Change::Stay.into() };
        match lines.opens {
            Some(opens) => self.go(opens.place()),
            None => Change::Stay.into(),
        }
    }

    fn touch_contents(&mut self) -> Step {
        let Screen::Contents(rows) = &self.screen else { return Change::Stay.into() };
        let Some(entry) = rows.get(rows.selected) else { return Change::Stay.into() };
        let place = entry.opens.place();
        self.go(place)
    }

    /// OK on a screen that is more than its place.
    fn touch_screen(&mut self) -> Step {
        let again = self.opens_again();
        match &mut self.screen {
            Screen::Saved { name, problem: Some(_) } => {
                let saving = Some(name.clone());
                self.turn_screen(Screen::Naming { naming: Naming::default(), is_known: true, saving });
                Change::Moved.into()
            }
            // The card stays on, which any other change would end.
            Screen::Use { shown: shown @ Some(_), .. } => {
                *shown = None;
                Change::Progress.into()
            }
            Screen::Details { .. } if self.hand.path().is_some() => self.go(Place::Edit(0)),
            Screen::Details { .. } => self.go(Place::Naming),
            Screen::Inside { selected, .. } => {
                let selected = *selected;
                self.touch_inside(selected)
            }
            Screen::Part { .. } => self.touch_part(),
            Screen::Contents(_) => self.touch_contents(),
            Screen::Data { is_text, .. } => {
                *is_text = !*is_text;
                Change::Keys.into()
            }
            Screen::Log { window: Some(_), .. } => self.open_screen(Screen::SaveLog(SaveLog::Asked)),
            Screen::SaveLog(SaveLog::Asked | SaveLog::Failed(_)) => self.turn_screen(Screen::SaveLog(SaveLog::Going)),
            Screen::Undoing(Undoing::Failed(_)) => self.turn_screen(Screen::Undoing(Undoing::Going(0))),
            Screen::Numbers { selected, .. } => {
                let selected = *selected;
                self.touch_numbers(selected)
            }
            Screen::CopyReady { there: Some(to @ There { fits: true, .. }), .. } => {
                let to = *to;
                self.copy(to, false)
            }
            Screen::CopyReady { is_looking: false, .. }
                if self.hand.card().is_some_and(|hand| !hand.is_whole() && hand.lacks == Lacks::Nothing) =>
            {
                self.wants = Wants::Hand;
                self.open_ways()
            }
            Screen::Copying { to, over: Some(Copied::NoPlace), .. } => {
                let uid = to.uid;
                self.turn(Place::Prepare(uid, 0))
            }
            Screen::Copying { over: Some(over), .. } if *over != Copied::Same => self.turn(Place::CopyReady),
            Screen::OpenReady { prepared: Some((secret, risk)), .. } => {
                let (secret, risk) = (*secret, *risk);
                self.turn_screen(Screen::Unlocking { with: Opening::Ready(secret, risk), is_here: false })
            }
            Screen::Unlocked(Unlocked::Wrong) => self.type_password(Purpose::Open),
            Screen::Unlocked(Unlocked::Another) if again => self.turn(Place::OpenReady),
            Screen::Unlocked(Unlocked::NoPassword) if again && self.hand.card().is_some() => self.see_details(),
            Screen::Unlocked(Unlocked::NoPassword | Unlocked::Another | Unlocked::Nobody | Unlocked::Risky) => {
                Change::Stay.into()
            }
            Screen::Unlocked(_) => self.see_opened(),
            Screen::Failed { .. } => {
                self.way.cut(|place| place == Place::Read);
                self.turn(Place::Read)
            }
            Screen::Broken { broken, details: None } if broken.has_details() => {
                let broken = broken.clone();
                self.turn_screen(Screen::Broken { broken, details: Some(Scroll::default()) })
            }
            _ => Change::Stay.into(),
        }
    }

    /// Down says more of what is on. None when it is for a list or for a page.
    fn touch_down(&mut self) -> Option<Step> {
        Some(match &mut self.screen {
            Screen::Read { .. } => {
                let row = view::kinds(None).iter().position(|(_, ways)| *ways == self.ways).unwrap_or(0);
                self.go(Place::Kinds { of_card: false, row })
            }
            Screen::At(Place::Ready) => self.go(Place::Details),
            Screen::Use { reader: Reader::Asked, shown: shown @ None, .. } => {
                *shown = Some(Scroll::end());
                Change::Progress.into()
            }
            Screen::Copying { over: Some(Copied::Password), .. } => self.type_password(Purpose::Copy),
            Screen::Copying { over: Some(Copied::Partly(_)), .. } => self.turn(Place::Part(Part::Stayed)),
            Screen::Unlocked(Unlocked::All { .. } | Unlocked::Some { .. } | Unlocked::Shown(_)) => {
                let wants = self.wants;
                self.go_on(Then::Another(wants))
            }
            Screen::Failed { details: details @ None, .. } => {
                *details = Some(Scroll::default());
                Change::Opened.into()
            }
            _ => return None,
        })
    }

    fn copy(&mut self, to: There, prepares: bool) -> Step {
        let (place, done, total) = (Where::Here, 0, 0);
        self.turn_screen(Screen::Copying { to, place, done, total, over: None, prepares, is_asked: false })
    }

    /// Something else is on the back now. What OK acts on is not the same any more, so no key from before counts.
    fn see(&mut self, now: Option<There>) -> Step {
        match &mut self.screen {
            Screen::CopyReady { there, .. } if *there != now => *there = now,
            _ => return Change::Stay.into(),
        }
        Change::Corrected.into()
    }

    fn heard_card(&mut self, work: &Work, mut card: InHand) -> Step {
        // What was said to a reader before is not about this one.
        if matches!(work, Work::Open { .. } | Work::Make { .. } | Work::Use { .. }) {
            self.frames = 0;
        }
        self.is_news = true;
        match work {
            Work::Open { path, .. } => {
                card.path = Some(path.clone());
                (self.hand, self.wants, self.kept) = (Hand::Card(card), Wants::Hand, Kept::Never);
                self.saved_one()
            }
            // It is what somebody named, and what goes on with it is next.
            Work::Use { .. }
            | Work::Bytes { .. }
            | Work::Contents { .. }
            | Work::CopyTo { .. }
            | Work::Store { .. }
            | Work::OpenIt { .. }
            | Work::Listen { .. } => {
                self.hand = Hand::Card(card);
                Change::Stay.into()
            }
            Work::Edit { .. } => {
                self.hand = Hand::Card(card);
                self.turn(Place::Details)
            }
            Work::Read { .. } | Work::Sum => {
                card.path =
                    self.hand.path().filter(|_| matches!(self.screen, Screen::Reading { goes_on: true, .. })).cloned();
                self.kept = if self.asked.is_none() && card.path.is_none() { Kept::Wanted } else { Kept::Never };
                self.found(card)
            }
            Work::Make { new } => {
                self.draft = Some(Numbers::of(&card));
                let is_only_numbers = matches!(new, New::A { .. });
                (self.hand, self.wants, self.kept) = (Hand::Card(card), Wants::Hand, Kept::Never);
                if is_only_numbers { self.turn(Place::Numbers(0)) } else { self.turn(self.found_place()) }
            }
            Work::Change { path, .. } => {
                card.path = path.clone();
                let is_saved = path.is_some();
                self.hand = Hand::Card(card);
                self.keep_again();
                self.way
                    .cut(|place| matches!(place, Place::Edit(_) | Place::More(_) | Place::Found(_) | Place::Details));
                self.turn(if is_saved { Place::Details } else { self.found_place() })
            }
            Work::Undo { path, .. } => {
                card.path = Some(path.clone());
                self.hand = Hand::Card(card);
                self.turn_screen(Screen::Undoing(Undoing::Done))
            }
            // It was read to know its number. What was typed for it stays on the screen.
            Work::Prepare { .. } => {
                self.hand = Hand::Card(card);
                Change::Progress.into()
            }
            Work::Unlock { path, .. } => {
                card.path = path.clone();
                card.is_changed |= path.is_some() && self.hand.card().is_some_and(|hand| hand.is_changed);
                self.hand = Hand::Card(card);
                // One that was not in hand before was read by this.
                if self.wants != Wants::Hand && self.asked.is_none() {
                    self.kept = Kept::Wanted;
                }
                self.keep_again();
                Change::Stay.into()
            }
            _ => Change::Stay.into(),
        }
    }

    fn hear(&mut self, work: &Work, told: Told<Found>) -> Step {
        match (work, told) {
            (_, Told::Found(Found::Broken(error))) => self.fail(Broken::Inside(error)),
            (_, Told::Found(Found::Fault(fault))) => {
                self.turn_screen(Screen::Failed { fault: Some(fault), details: None })
            }
            (work, Told::Found(Found::Card(card))) => self.heard_card(work, card),
            (Work::Draft, Told::Found(Found::Drafted(is_there))) => {
                self.kept = if is_there { Kept::There } else { Kept::Out };
                Change::Stay.into()
            }
            (Work::Draft, Told::Over(_)) => {
                // It ended before it could say anything.
                if self.kept == Kept::Wanted {
                    self.kept = Kept::Out;
                }
                Change::Stay.into()
            }
            (Work::Throw, Told::Over(_)) => {
                self.is_throwing = false;
                Change::Stay.into()
            }
            (_, Told::Found(Found::Facts(facts))) => {
                if let Some(asked) = &mut self.asked {
                    (asked.told, asked.is_told) = (facts, true);
                }
                Change::Stay.into()
            }
            // Nothing was read before Back, or before the card left.
            (Work::Sum, Told::Found(Found::NoCard)) => self.back(),
            (Work::Open { .. }, Told::Over(Ending::Failed(code))) => self.fail(Broken::Outside(code)),
            (Work::Read { .. } | Work::Prepare { .. }, Told::Found(Found::Hearing(new))) => {
                if let Screen::Read { hearing } = &mut self.screen {
                    *hearing = new;
                }
                Change::Progress.into()
            }
            // It takes long enough for a person to want to see how far it is.
            (Work::Read { .. }, Told::Progress { done: now, total: all }) => match &mut self.screen {
                Screen::Read { .. } => {
                    self.leave_behind();
                    self.turn_screen(Screen::Reading {
                        goes_on: false,
                        place: Where::Here,
                        done: now,
                        total: all,
                        is_over: false,
                    });
                    Change::Progress.into()
                }
                Screen::Reading { done, total, place, .. } => {
                    (*done, *total, *place) = (now, all, Where::Here);
                    Change::Progress.into()
                }
                _ => Change::Stay.into(),
            },
            (_, Told::Found(Found::Place(now))) => {
                if let Screen::Reading { place, .. } | Screen::Copying { place, .. } = &mut self.screen {
                    *place = now;
                }
                if let Screen::Unlocking { is_here, .. } = &mut self.screen {
                    *is_here = now == Where::Here;
                }
                Change::Progress.into()
            }
            // It said how long, and that is over.
            (Work::Use { .. }, Told::Over(Ending::Done)) => self.first_screen(),
            (Work::Kinds, Told::Over(_)) => {
                if let Some(asked) = &mut self.asked {
                    asked.is_told = true;
                }
                Change::Stay.into()
            }
            (
                Work::Bytes { .. }
                | Work::Contents { .. }
                | Work::CopyTo { .. }
                | Work::Edit { .. }
                | Work::Keep { .. }
                | Work::OpenIt { .. },
                Told::Over(Ending::Failed(code)),
            ) if !matches!(self.screen, Screen::Failed { .. } | Screen::Broken { .. }) => {
                self.fail(Broken::Outside(code))
            }
            (Work::Use { .. }, Told::Over(Ending::Failed(code))) => match self.hand.card() {
                Some(hand) if hand.kind.acts() == Acts::Never => self.saved_one(),
                _ if matches!(self.screen, Screen::Failed { .. }) => Change::Stay.into(),
                _ => self.fail(Broken::Outside(code)),
            },
            (Work::Scan { .. }, Told::Found(Found::NoCard)) => self.turn_screen(Screen::NoTag),
            (Work::Contents { from, .. }, Told::Found(Found::Within(data, window))) => {
                let scroll = Scroll::at(*from as usize);
                self.turn_screen(Screen::Data { data, window: Some(window), scroll, is_text: false })
            }
            (Work::Contents { .. }, Told::Found(Found::Parts { level, lines, next, total })) => {
                if let Some(asked) = &mut self.asked {
                    (asked.told, asked.total) = (Facts { facts: lines, next, ..Facts::default() }, total);
                }
                self.turn(Place::Contents(level, 0))
            }
            (Work::Listen { .. }, Told::Over(Ending::Failed(code)))
                if !matches!(self.screen, Screen::Failed { .. } | Screen::Broken { .. }) =>
            {
                if self.hand.card().is_some() { self.first_screen() } else { self.fail(Broken::Outside(code)) }
            }
            (_, Told::Found(Found::Speaks(lines, text, _))) => {
                if let Some(asked) = &mut self.asked {
                    asked.told.facts = text;
                }
                self.turn_screen(Screen::Speaks { lines, scroll: Scroll::default() })
            }
            (_, Told::Found(Found::Talked(uid, answers, talked))) => {
                let Screen::Talking { over, .. } = &mut self.screen else { return Change::Stay.into() };
                *over = Some((uid, answers, talked));
                Change::Opened.into()
            }
            (_, Told::Found(Found::Paged(uid, paged))) => {
                let Screen::Page { over, .. } = &mut self.screen else { return Change::Stay.into() };
                *over = Some((uid, paged));
                Change::Opened.into()
            }
            (Work::OpenIt { .. }, Told::Found(Found::Prepared { secret, risk })) => {
                if let Some(asked) = &mut self.asked {
                    asked.prepared = Some((secret, risk));
                }
                Change::Progress.into()
            }
            (Work::Use { .. } | Work::Listen { .. }, Told::Found(Found::Spoke(count))) => {
                self.frames = count;
                if let Screen::Use { reader, .. } = &mut self.screen
                    && *reader != Reader::Asked
                {
                    *reader = Reader::Asked;
                    return Change::Heard(Signal::Done).into();
                }
                Change::Progress.into()
            }
            (Work::Use { .. }, Told::Found(Found::Log(window))) => {
                if let Screen::Use { log, .. } = &mut self.screen {
                    *log = window;
                }
                Change::Progress.into()
            }
            (Work::Use { .. }, Told::Found(Found::Wrote { is_kept })) => {
                if let Some(hand) = self.hand.card_mut() {
                    (hand.is_changed, hand.is_unkept) = (true, !is_kept);
                }
                self.keep_again();
                if let Screen::Use { wrote, .. } = &mut self.screen {
                    *wrote = is_kept;
                }
                Change::Progress.into()
            }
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
                let Screen::Naming { naming, saving, .. } = &mut self.screen else { return Change::Stay.into() };
                *saving = None;
                naming.is_taken(&free).into()
            }
            (
                Work::Save { .. } | Work::Store { .. } | Work::Keep { .. },
                Told::Found(Found::Saved { path, revision }),
            ) => {
                let name = name_of(&path);
                self.kept = Kept::Never;
                if let Some(hand) = self.hand.card_mut() {
                    (hand.path, hand.is_unkept, hand.revision) = (Some(path), false, revision);
                    // Only that one goes next to the file, and not into it.
                    hand.is_changed = matches!(work, Work::Keep { .. });
                }
                self.turn_screen(Screen::Saved { name, problem: None })
            }
            (Work::Store { path, .. }, Told::Over(Ending::Failed(code))) => {
                self.turn_screen(Screen::Saved { name: name_of(path), problem: Some(code) })
            }
            (Work::Save { name }, Told::Over(Ending::Failed(code))) => {
                self.turn_screen(Screen::Saved { name: name.clone(), problem: Some(code) })
            }
            (Work::TakeAny { .. }, Told::Over(ending)) => {
                if let Screen::Inside { is_saving, .. } = &mut self.screen {
                    *is_saving = false;
                }
                match ending {
                    Ending::Failed(code) => {
                        self.leave_behind();
                        self.fail(Broken::Outside(code))
                    }
                    Ending::Done => {
                        if let Some(hand) = self.hand.card_mut() {
                            hand.is_changed |= hand.path.is_some();
                            hand.is_unkept = false;
                        }
                        self.keep_again();
                        Change::Keys.into()
                    }
                    Ending::Stopped => Change::Stay.into(),
                }
            }
            (Work::Change { .. }, Told::Over(Ending::Failed(code))) => {
                self.leave_behind();
                self.fail(Broken::Outside(code))
            }
            (Work::Undo { .. }, Told::Over(Ending::Failed(code))) => {
                self.turn_screen(Screen::Undoing(Undoing::Failed(code)))
            }
            (Work::Tell { .. }, Told::Found(Found::Lines(new))) => {
                if let Screen::Part { lines, .. } = &mut self.screen {
                    *lines = Some(new);
                }
                Change::Keys.into()
            }
            (Work::List { .. }, Told::Found(Found::Row { at, entry })) => {
                if let Screen::Contents(rows) = &mut self.screen {
                    rows.put(at.into(), entry);
                }
                Change::Stay.into()
            }
            (Work::List { .. }, Told::Found(Found::Count(count))) => {
                if let Screen::Contents(rows) = &mut self.screen {
                    (rows.count, rows.is_asking) = (Some(count.into()), false);
                    rows.select(rows.selected.min(usize::from(count).saturating_sub(1)));
                }
                Change::Keys.into()
            }
            (Work::Bytes { .. }, Told::Found(Found::Bytes(new))) => {
                if let Screen::Data { window, .. } = &mut self.screen {
                    let is_first = window.is_none();
                    *window = Some(new);
                    if is_first {
                        return Change::Keys.into();
                    }
                }
                Change::Stay.into()
            }
            (Work::Log { .. }, Told::Found(Found::Log(new))) => {
                if let Screen::Log { window, .. } = &mut self.screen {
                    *window = Some(new);
                }
                Change::Stay.into()
            }
            (Work::SaveLog { .. }, Told::Over(ending)) => self.turn_screen(Screen::SaveLog(match ending {
                Ending::Done => SaveLog::Done,
                Ending::Failed(code) => SaveLog::Failed(code),
                Ending::Stopped => SaveLog::Asked,
            })),
            (Work::Look, Told::Found(Found::There(there))) => self.see(there),
            (Work::CopyTo { .. }, Told::Found(Found::There(Some(there)))) => {
                if let Screen::Copying { to, .. } = &mut self.screen {
                    *to = there;
                }
                Change::Progress.into()
            }
            (Work::Copy { .. } | Work::CopyTo { .. }, Told::Progress { done: now, total: all }) => {
                if let Screen::Copying { done, total, place, .. } = &mut self.screen {
                    (*done, *total, *place) = (now, all, Where::Here);
                }
                Change::Progress.into()
            }
            (Work::Unlock { .. } | Work::OpenIt { .. }, Told::Progress { .. }) => {
                if let Screen::Unlocking { is_here, .. } = &mut self.screen {
                    *is_here = true;
                }
                Change::Progress.into()
            }
            (Work::Copy { .. } | Work::CopyTo { .. }, Told::Found(Found::Copied(copied))) => {
                let Screen::Copying { over, .. } = &mut self.screen else { return Change::Stay.into() };
                *over = Some(copied);
                Change::Opened.into()
            }
            (Work::Prepare { .. }, Told::Found(Found::Prepared { secret, risk })) => {
                if let Screen::OpenReady { prepared, is_asking } = &mut self.screen {
                    (*prepared, *is_asking) = (Some((secret, risk)), false);
                }
                Change::Corrected.into()
            }
            (
                Work::Unlock { .. } | Work::Prepare { .. } | Work::OpenIt { .. },
                Told::Found(Found::Unlocked(unlocked)),
            ) => self.turn_screen(Screen::Unlocked(unlocked)),
            (Work::Listen { .. }, Told::Found(Found::Said(password))) => {
                self.method = Method::Reader(password);
                self.turn(Place::OpenReady)
            }
            (Work::Listen { .. }, Told::Found(Found::SaysNothing)) => {
                if let Screen::Listening { says_nothing, .. } = &mut self.screen {
                    *says_nothing = true;
                }
                Change::Progress.into()
            }
            _ => Change::Stay.into(),
        }
    }
}

/// Whether it is opened with a key of 16 bytes, and not with a password.
const fn has_key(kind: Kind) -> bool {
    use oxiflipper_ultralight::Model;
    matches!(kind, Kind::Ultralight { model: Model::UltralightC, .. } | Kind::Felica(Felica::Lite | Felica::LiteS))
}

/// The person picks a card that is saved, from this folder on, or from where this file is or was.
fn pick_card(from: Line) -> Step {
    let files = Kinds::new(&[".nfc"]).unwrap_or_default();
    let pick = Pick { title: Title::ours(WHICH), files, takes_folder: false, folder: from };
    Step::Go(Route::Errand(Errand::Pick(pick)))
}

fn secret_of(digits: &str) -> Option<Secret> {
    let mut bytes = [0; 16];
    let bytes = bytes.get_mut(..digits.len() / 2)?;
    for (at, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(digits.get(2 * at..2 * at + 2)?, 16).ok()?;
    }
    match *bytes {
        [a, b, c, d] => Some(Secret::Password([a, b, c, d])),
        _ => (*bytes).try_into().ok().map(Secret::Key),
    }
}

impl Area for Nfc {
    const CARD: Card = Card {
        name: "nfc",
        title: Both("NFC", "NFC"),
        icon: Icon::Badge,
        is_in_menu: true,
        entries: &[
            Entry { name: "read", words: Both("Read a card", "Ler cartão") },
            Entry { name: "kind", words: Both("NFC by type", "NFC por tipo") },
            Entry { name: "add", words: Both("New NFC card", "Novo cartão NFC") },
            Entry { name: "unlock.list", words: Both("Unlock a card", "Destravar cartão") },
            Entry { name: "open", words: Both("Unlock a tag", "Destravar tag") },
            Entry { name: "open.ready", words: Both("Unlock an Amiibo", "Destravar Amiibo") },
        ],
        files: &[".nfc", ".shd"],
        operations: &[
            Operation::TagRead,
            Operation::TagFacts,
            Operation::TagSave,
            Operation::TagEdit,
            Operation::TagContents,
            Operation::TagUse,
            Operation::TagCopy,
            Operation::NfcUndo,
            Operation::NfcKinds,
            Operation::NfcEdit,
            Operation::NfcLog,
            Operation::NfcOpen,
            Operation::NfcListen,
            Operation::NfcScan,
            Operation::NfcSend,
            Operation::PageRead,
            Operation::PageWrite,
        ],
        guests: &[],
    };
    const PARTS: u8 = 1;
    const LEADS: &'static [(Lead, u8)] = &[(Lead::Tag(TagReadTechnology::Nfc), 0)];
    type Options = NoOptions;
    type Work = Work;
    type Found = Found;
    type Held = Held;

    fn part(&self) -> u8 {
        0
    }

    fn code(_: u8) -> &'static dyn Door<Self> {
        &Whole
    }

    fn open(&mut self, to: To<'_>, around: &mut Around<'_, '_, NoOptions>) -> Option<()> {
        self.style = Style::of(around.settings());
        let place = match to {
            To::File(path) => return self.begin_file(path, Screen::Opening),
            To::Screen(At { entry: "", about, .. }) if !about.is_empty() => {
                return self.begin_file(about, Screen::Opening);
            }
            To::Use(path) => {
                let ends_after = around.settings().files.closes_after.get().unsigned_abs() * 1000;
                let (reader, log) = (Reader::Unknown, view::no_log());
                let screen = Screen::Use { reader, wrote: false, log, shown: None, ends_after, seconds: 0 };
                return self.begin_file(path, screen);
            }
            To::Screen(At { entry, about, row }) => {
                let row = row.unwrap_or(0);
                match entry {
                    "" => Place::Home(Home::STAY.get(row).copied().unwrap_or(Home::Read)),
                    "read" => Place::Read,
                    "kind" => Place::Kinds { of_card: false, row: 0 },
                    "add" => Place::Add(row.min(New::ALL.len() - 1)),
                    "unlock.list" => Place::Unlocks(row),
                    "open" => self.unlock_about(if about.is_empty() { "ntag" } else { about })?,
                    "open.ready" => self.unlock_about(if about.is_empty() { "amiibo" } else { about })?,
                    _ => return None,
                }
            }
            To::Errand(_) => return None,
        };
        self.enter(place);
        Some(())
    }

    fn nature(&self) -> Nature {
        let signal = Says::Signal;
        let says = match &self.screen {
            Screen::Read { .. }
            | Screen::Reading { is_over: false, .. }
            | Screen::Copying { over: None, .. }
            | Screen::Talking { over: None, .. }
            | Screen::Page { over: None, .. }
            | Screen::Unlocking { .. } => signal(Signal::Working),
            Screen::Use { .. } | Screen::Listening { .. } => signal(Signal::Sending),
            Screen::At(Place::Found(_)) if !self.is_news => Says::Nothing,
            Screen::At(Place::Found(_)) if self.hand.card().is_some_and(|hand| !hand.is_whole()) => {
                signal(Signal::Attention)
            }
            // The reader said the password.
            Screen::OpenReady { .. } if matches!(self.method, Method::Reader(_)) => signal(Signal::Done),
            Screen::At(Place::Found(_))
            | Screen::Saved { problem: None, .. }
            | Screen::SaveLog(SaveLog::Done)
            | Screen::Undoing(Undoing::Done)
            | Screen::Copying { over: Some(Copied::Done | Copied::Same), .. }
            | Screen::Speaks { .. }
            | Screen::Talking { over: Some((_, _, Talked::All)), .. }
            | Screen::Page {
                over: Some((_, Paged::Over(Outcome::Read(_) | Outcome::Same | Outcome::Written(_)))),
                ..
            }
            | Screen::Unlocked(Unlocked::All { .. } | Unlocked::Shown(_) | Unlocked::Already) => signal(Signal::Done),
            Screen::Copying {
                over:
                    Some(
                        Copied::Partly(_)
                        | Copied::Password
                        | Copied::NoPlace
                        | Copied::Cut(_)
                        | Copied::Another
                        | Copied::Nobody,
                    ),
                ..
            }
            | Screen::NotYet
            | Screen::NoTag
            | Screen::Talking { .. }
            | Screen::Page { .. }
            | Screen::Unlocked(
                Unlocked::Some { .. } | Unlocked::NoPassword | Unlocked::Another | Unlocked::Nobody | Unlocked::Risky,
            ) => signal(Signal::Attention),
            Screen::Saved { .. }
            | Screen::SaveLog(SaveLog::Failed(_))
            | Screen::Undoing(Undoing::Failed(_))
            | Screen::Copying { over: Some(Copied::Locked | Copied::NotTaken), .. }
            | Screen::Unlocked(Unlocked::Wrong)
            | Screen::Failed { details: None, .. }
            | Screen::Broken { details: None, .. } => signal(Signal::Failed),
            _ => Says::Nothing,
        };
        let end = match self.screen {
            Screen::Saved { problem: None, .. } | Screen::SaveLog(SaveLog::Done) | Screen::Undoing(Undoing::Done) => {
                Some(End::Screen(1500))
            }
            Screen::Use { ends_after, shown: None, .. } if ends_after > 0 => Some(End::Screen(ends_after)),
            _ => None,
        };
        let is_awaited = matches!(
            self.screen,
            Screen::Read { .. }
                | Screen::Reading { .. }
                | Screen::Copying { over: None, .. }
                | Screen::Talking { over: None, .. }
                | Screen::Page { over: None, .. }
                | Screen::Unlocking { .. }
                | Screen::Listening { .. }
        );
        Nature { says, end, is_awaited, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        view::show(self, to, sight);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let (turn, now) = (around.settings().turn, around.now);
        // A card that is on would go off and on again for another language of its log.
        if !matches!(self.screen, Screen::Use { .. }) {
            self.style = Style::of(around.settings());
        }
        self.names = NewNames::of(around.settings());
        let wanted = self.wanted();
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
            Screen::Password { keyboard, purpose } => {
                let purpose = *purpose;
                return match keyboard.touch(touch, is_ok, turn, now) {
                    Typing::Going => Change::Moved.into(),
                    Typing::Left => self.back(),
                    Typing::Saved => match (purpose, secret_of(keyboard.text())) {
                        (Purpose::Open, Some(secret)) => {
                            self.method = Method::Typed(secret);
                            self.turn(Place::OpenReady)
                        }
                        (Purpose::Copy, Some(Secret::Password(password))) => {
                            self.password = Some(password);
                            self.turn(Place::CopyReady)
                        }
                        _ => Change::Stay.into(),
                    },
                };
            }
            Screen::Bytes { keyboard, number } => {
                let number = *number;
                return match keyboard.touch(touch, is_ok, turn, now) {
                    Typing::Going => Change::Moved.into(),
                    Typing::Left => self.back(),
                    Typing::Saved => {
                        let typed = Line::of(keyboard.text());
                        let draft = self.draft.and_then(|draft| draft.with(number, typed.as_str()));
                        match draft {
                            Some(draft) if self.is_right(&draft) => self.take_draft(draft, number),
                            _ => {
                                if let Screen::Bytes { keyboard, .. } = &mut self.screen {
                                    keyboard.offer(typed.as_str());
                                }
                                Change::Corrected.into()
                            }
                        }
                    }
                };
            }
            _ => {}
        }
        if touch == Touch::Press(Key::Back) {
            return match &mut self.screen {
                Screen::Broken { details: details @ Some(_), .. }
                | Screen::Failed { details: details @ Some(_), .. } => {
                    *details = None;
                    Change::Returned.into()
                }
                Screen::Unlocked(how) if how.is_open() && self.hand.path().is_none() => self.see_opened(),
                _ => self.back(),
            };
        }
        if is_ok {
            return match self.screen {
                Screen::At(place) => self.touch_ok(place, around),
                _ => self.touch_screen(),
            };
        }
        if touch == Touch::Press(Key::Down)
            && let Some(step) = self.touch_down()
        {
            return step;
        }
        if !matches!(touch, Touch::Press(_) | Touch::Repeat(_)) {
            return Change::Stay.into();
        }
        if let Screen::At(place) = self.screen {
            let Some(place) = self.select(place, touch, around) else { return Change::Stay.into() };
            self.screen = Screen::At(place);
            return Change::Moved.into();
        }
        let inside = self.inside().count();
        match &mut self.screen {
            Screen::Use { shown: Some(scroll), .. }
            | Screen::Log { scroll, .. }
            | Screen::Data { scroll, .. }
            | Screen::Part { scroll, .. }
            | Screen::Speaks { scroll, .. }
            | Screen::Details { scroll }
            | Screen::Failed { details: Some(scroll), .. }
            | Screen::Broken { details: Some(scroll), .. } => {
                scroll.touch(touch);
                return Change::Stay.into();
            }
            Screen::Inside { selected, .. } => *selected = step(*selected, inside, touch),
            Screen::Contents(rows) => rows.select(leap(rows.selected, rows.count.unwrap_or(0), touch)),
            Screen::Numbers { selected, .. } => {
                let count = self.draft.map_or(0, |draft| draft.rows().len() + 1);
                *selected = step(*selected, count, touch);
            }
            _ => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    fn end(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
        match self.screen {
            Screen::Saved { problem: None, .. } => self.first_screen(),
            Screen::Undoing(Undoing::Done) => {
                self.way.cut(|place| matches!(place, Place::Inside(_) | Place::Edit(_) | Place::Details));
                self.turn(Place::Details)
            }
            Screen::Use { .. } | Screen::SaveLog(_) => self.back(),
            _ => Change::Stay.into(),
        }
    }

    fn stop(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
        let is_tag = self.has_pages();
        match &mut self.screen {
            // It may be saved before the names are known, and that is what stopped then.
            Screen::Naming { saving: saving @ Some(_), .. } => *saving = None,
            Screen::Naming { is_known, .. } => *is_known = true,
            Screen::Numbers { is_saving, .. } | Screen::Inside { is_saving, .. } => {
                *is_saving = false;
            }
            Screen::SaveLog(saving @ SaveLog::Going) => *saving = SaveLog::Asked,
            Screen::CopyReady { is_looking, .. } => *is_looking = false,
            Screen::Contents(rows) => {
                rows.is_asking = false;
                rows.count = rows.count.or(Some(0));
            }
            Screen::Part { lines, .. } => *lines = Some(Lines::default()),
            // What was read until now is a card too. A program is told that it was stopped.
            Screen::Reading { is_over: is_over @ false, .. } if self.asked.is_none() => *is_over = true,
            Screen::Copying { over: over @ None, done: done @ 1.., is_asked: false, .. } => {
                *over = Some(Copied::Cut(is_tag.then(|| Copied::last(*done))));
            }
            // What came of it is told, and the card stays on.
            Screen::Use { .. } if self.asked.is_some() && self.way.is_empty() => return self.first_screen(),
            _ => return self.back(),
        }
        Change::Moved.into()
    }

    fn work(&self) -> Option<Work> {
        if self.is_throwing {
            return Some(Work::Throw);
        }
        let (style, language) = (self.style, self.style.language);
        Some(match &self.screen {
            Screen::Opening => {
                let facts = self.asked.as_ref().and_then(Asked::facts_from);
                Work::Open { path: self.hand.path()?.clone(), facts }
            }
            Screen::Keeping => Work::Keep { path: self.hand.path()?.clone() },
            Screen::Making(new) => Work::Make { new: *new },
            Screen::Storing { path, new, is_numbered } => {
                Work::Store { path: path.clone(), new: *new, is_numbered: *is_numbered }
            }
            Screen::Finding { part, from } => Work::Contents { of: self.source(), part: part.clone(), from: *from },
            Screen::Details { .. } if let Some(from) = self.asked.as_ref().and_then(Asked::facts_of_hand) => {
                Work::Facts { from }
            }
            Screen::Editing { edit, revision } => {
                Work::Edit { path: self.hand.path()?.clone(), edit: *edit, revision: *revision }
            }
            Screen::At(Place::Add(_)) if self.asked.as_ref().is_some_and(|asked| asked.is_list() && !asked.is_told) => {
                Work::Kinds
            }
            Screen::Read { .. } if let Some(seconds) = self.asked.as_ref().and_then(Asked::scans_for) => {
                Work::Scan { seconds }
            }
            Screen::Read { .. } => Work::Read { ways: self.ways, goes_on: false, language },
            Screen::Reading { is_over: true, .. } => Work::Sum,
            Screen::Reading { goes_on, .. } => Work::Read { ways: self.ways, goes_on: *goes_on, language },
            Screen::Use { seconds, .. } => Work::Use { of: self.source(), language, seconds: *seconds },
            Screen::Naming { saving: Some(name), .. } => Work::Save { name: name.clone() },
            Screen::Naming { is_known: false, .. } => Work::Names { wanted: self.wanted() },
            Screen::Inside { is_saving: true, .. } => {
                let hand = self.hand.card()?;
                Work::TakeAny { takes: hand.has.takes_any?, path: hand.path.clone() }
            }
            Screen::Part { part, lines: None, .. } => Work::Tell { part: *part, style },
            Screen::Contents(rows) if rows.is_asking => {
                Work::List { level: rows.level, first: rows.first() as u16, style }
            }
            Screen::Data { data, window, scroll, .. } => {
                let from = Window::start(u32::try_from(scroll.place()).unwrap_or(u32::MAX));
                let is_here = window.as_ref().is_some_and(|window| window.from == from);
                (!is_here).then_some(Work::Bytes { of: self.source(), data: *data, from })?
            }
            Screen::SaveLog(SaveLog::Going) => {
                Work::SaveLog { name: file_name(self.hand.card()?.whole_name(style).as_str()) }
            }
            Screen::Log { window, scroll } => {
                let at = u32::try_from(scroll.place()).unwrap_or(u32::MAX);
                (!view::is_in(window.as_ref(), at)).then_some(Work::Log { from: at, language })?
            }
            Screen::Undoing(Undoing::Going(revision)) => {
                Work::Undo { path: self.hand.path()?.clone(), revision: *revision }
            }
            Screen::Numbers { is_saving: true, .. } => {
                Work::Change { numbers: self.draft?, path: self.hand.path().cloned() }
            }
            Screen::CopyReady { is_looking: true, .. } => Work::Look,
            Screen::Copying { over: None, is_asked: true, .. } => {
                Work::CopyTo { of: self.source(), over: self.asked.as_ref()?.over, password: self.password }
            }
            Screen::Copying { to, over: None, prepares, .. } => {
                Work::Copy { to: to.uid, password: self.password, prepares: *prepares }
            }
            Screen::Listening { seconds, .. } => Work::Listen { of: self.source(), seconds: *seconds },
            Screen::OpenReady { is_asking: true, .. } => Work::Prepare { method: self.method, of: self.wants },
            Screen::Unlocking { with: Opening::Asked { method, may_lock }, .. } => {
                Work::OpenIt { of: self.source(), method: *method, may_lock: *may_lock }
            }
            Screen::Talking { exchange, over: None } => Work::Talk(exchange.clone()),
            Screen::Page { page, write, over: None } => Work::Page { page: *page, write: *write, seconds: PATIENCE },
            Screen::Unlocking { with: Opening::Ready(secret, risk), .. } => {
                let path = self.hand.path().filter(|_| self.wants == Wants::Hand).cloned();
                Work::Unlock { secret: *secret, risk: *risk, of: self.wants, path }
            }
            // Whatever the screen wants itself comes before it.
            _ if self.is_to_keep() => Work::Draft,
            _ => return None,
        })
    }

    fn begins(&mut self, work: &Work) {
        match (work, &mut self.screen) {
            (Work::Read { .. }, Screen::Read { hearing }) => *hearing = Hearing::Nothing,
            (Work::Read { .. }, Screen::Reading { goes_on: false, done, total, .. }) => (*done, *total) = (0, 0),
            (Work::Look, Screen::CopyReady { there, .. }) => *there = None,
            _ => {}
        }
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, _: &mut Around<'_, '_, NoOptions>) -> Step {
        if let (Work::TakeAny { .. }, Told::Over(Ending::Failed(_))) = (work, &told) {
            self.switch_any(false);
        }
        if let Told::Over(Ending::Failed(code)) = &told
            && let Some(trouble) = CardTrouble::of(*code)
        {
            return self.wait_for_card(trouble);
        }
        let is_of_card = matches!(told, Told::Found(Found::Card(_)));
        let step = self.hear(work, told);
        if is_of_card {
            self.learn();
        }
        step
    }

    fn stopped(&mut self, work: &Work, done: u32, _: &mut Around<'_, '_, NoOptions>) -> Step {
        // The draft may have a name by now, and nobody heard it.
        if let Work::Save { .. } = work {
            self.keep_again();
        }
        let is_tag = self.has_pages();
        // Its last word comes after the key went down, and before or after the person let it go.
        let (Work::Copy { .. }, Screen::Copying { done: last, over, .. }) = (work, &mut self.screen) else {
            return Change::Stay.into();
        };
        *last = done;
        match over {
            Some(Copied::Cut(last)) if is_tag => {
                *last = Some(Copied::last(done));
                Change::Corrected.into()
            }
            _ => Change::Stay.into(),
        }
    }

    /// Another SD card has another draft, or none.
    fn sd_card(&mut self, card: SdCard, _: &mut Around<'_, '_, NoOptions>) -> Step {
        if self.kept != Kept::Never {
            self.kept = if matches!(card, SdCard::Ready { .. }) { Kept::Wanted } else { Kept::Out };
        }
        Change::Stay.into()
    }

    fn again(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
        // The switch went back when the file did not get it.
        if let Screen::Inside { .. } = self.screen {
            self.switch_any(true);
        }
        Change::Returned.into()
    }

    fn returned(&mut self, with: Returned<'_>, _: &mut Around<'_, '_, NoOptions>) -> Step {
        // Another area was over it, so what was being saved may not have been. The person says it again.
        match &mut self.screen {
            Screen::Naming { is_known, .. } => *is_known = true,
            Screen::Numbers { is_saving, .. } => *is_saving = false,
            Screen::SaveLog(saving @ SaveLog::Going) => *saving = SaveLog::Asked,
            _ => {}
        }
        match with {
            Returned::Answer(Answer::Path(path)) => match (&self.screen, &mut self.hand) {
                (Screen::At(Place::Edit(_)), Hand::Card(hand)) => {
                    hand.path = Some(path.clone());
                    Change::Returned.into()
                }
                _ => {
                    (self.hand, self.kept) = (Hand::File(path.clone()), Kept::Never);
                    self.open_screen(Screen::Opening)
                }
            },
            Returned::Answer(Answer::Trashed(_) | Answer::Deleted) => self.drop_thing(),
            Returned::Left | Returned::Answer(_) => Change::Returned.into(),
            Returned::NotOpened(code) => {
                self.leave_behind();
                self.fail(Broken::Elsewhere(code))
            }
        }
    }

    fn fold(&self) -> Option<Spot> {
        let is_near = matches!(
            self.screen,
            Screen::At(Place::Home(_) | Place::Found(_) | Place::More(_))
                | Screen::Details { .. }
                | Screen::Naming { .. }
        );
        if self.kept == Kept::There && is_near {
            return Some(Spot::new("nfc").about(Line::of(DRAFT)));
        }
        if !self.way.is_empty() {
            return None;
        }
        match &self.screen {
            Screen::At(Place::Home(row)) => {
                Some(Spot::new("nfc").on_row(Home::STAY.iter().position(|home| home == row).unwrap_or(0)))
            }
            Screen::At(Place::Add(row)) => Some(Spot::new("nfc.add").on_row(*row)),
            Screen::At(Place::Unlocks(row)) => Some(Spot::new("nfc.unlock.list").on_row(*row)),
            Screen::Opening | Screen::At(Place::Ready) | Screen::Details { .. } => {
                Some(Spot::new("nfc").about(self.hand.path()?.clone()))
            }
            // What a program asked for is over, and the file has the rest.
            _ if self.asked.is_some() && self.work().is_none() => {
                Some(Spot::new("nfc").about(self.hand.path()?.clone()))
            }
            _ => None,
        }
    }

    /// A card that was read or made is nowhere else but in the draft, and nor is what somebody types, or a password that a
    /// reader said. What a program said itself, it still has.
    fn is_unsaved(&self) -> bool {
        self.is_typing() || self.is_waiting() && self.kept != Kept::There
    }

    fn is_meant(&self, request: &Request<'_>) -> bool {
        self.is_about_hand(request) || self.is_saved_already(request)
    }

    fn ask(&mut self, request: &Request<'_>, around: &mut Around<'_, '_, NoOptions>) -> Result<(), ProblemCode> {
        (self.style, self.names) = (Style::of(around.settings()), NewNames::of(around.settings()));
        self.asked(request)
    }

    fn found(&self) -> JobFound<'_> {
        self.gives()
    }

    fn answer(&self, request: &Request<'_>, _: u32, give: &mut dyn FnMut(Reply<'_>)) -> bool {
        let (Request::NfcLog, Screen::Use { log, .. }) = (request, &self.screen) else { return false };
        // For a program a number is the same in every language.
        let mut text = Text::<{ LogWindow::ROOM }>::default();
        for letter in log.text.as_str().chars() {
            text.push(if letter == ',' { '.' } else { letter });
        }
        give(Reply::NfcLog(NfcLogResult { frames: log.frames, log: text.as_str() }));
        true
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        scenes::all(give);
    }
}

/// A name that a file can have, made of whatever the card is called.
fn file_name(name: &str) -> Line {
    let mut line = Line::default();
    name.chars().filter(|letter| !matches!(letter, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')).for_each(
        |letter| {
            line.push(letter);
        },
    );
    line
}

fn is_draft(path: &Line) -> bool {
    path.as_str() == DRAFT
}

/// Whether it is in a folder of its own, which its details say.
pub(crate) fn folder_of(hand: &InHand) -> Option<&str> {
    hand.path.as_ref().map(|path| folder(path.as_str()))
}
