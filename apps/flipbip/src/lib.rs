// SPDX-License-Identifier: GPL-3.0-only

//! Makes a wallet, or opens one from the words of its recovery phrase, and shows its addresses. Its files are those of
//! Momentum's FlipBIP.
//!
//! The words, the passphrase, the rolls of the die, the seed and the keys are wiped as they go. For that each has one
//! place in [`FlipBip`] and stays there, because what moves leaves its bytes where it was. The stack that they went over
//! is wiped before each call returns. The passphrase is typed as a secret, so the keyboard of the firmware keeps nothing
//! of it either.

#![no_std]
#![forbid(unsafe_code)]

mod base58;
pub mod dice;
mod draw;
mod icon;
pub mod keys;
pub mod passphrase;
pub mod phrase;
mod scenes;
mod secret;
mod show;
pub mod spell;
pub mod vault;
pub mod wallet;
mod words;

use core::hint::black_box;

use oxiflipper_design::{Key as Button, Scroll, Touch, View, leap, step};
use oxiflipper_kit::{
    About, Answer, App, Ask, Both, Change, Group, Language, License, NoRandom, Origin, Scene, Trouble, With,
};
use oxiflipper_qr::Code;
use zeroize::{Zeroize, Zeroizing};

use dice::{FACES, Rolls};
use phrase::{MOST, Phrase, Size};
use secret::Secret;
use spell::{Choice, Spell};
use vault::Lack;
use wallet::{ADDRESSES, Coin, Key, Wallet, Work};
use words::WORDS;

/// As many bytes as Momentum's app takes.
const PASSPHRASE: usize = 255;

pub struct FlipBip {
    screen: Screen,
    /// What is selected on the first screen.
    home: usize,
    /// The one that the addresses come from.
    phrase: Option<Phrase>,
    /// Whether that one is on the card.
    is_saved: bool,
    /// Why nothing came from the card, as the app opened or tried again.
    lack: Option<Lack>,
    passphrase: Secret<PASSPHRASE>,
    wallet: Option<Wallet>,
    work: Option<Work>,
    /// When the work goes on.
    due: u32,
    /// Of the address on the display.
    code: Option<Code>,
    draft: Option<Draft>,
    rolls: Rolls,
    /// The letters so far of a word that is being entered.
    spell: Spell,
    /// What the person was asked about before it is replaced.
    there: Option<There>,
    /// Of the text on the display.
    scroll: Scroll,
}

/// A phrase that is not in use yet.
struct Draft {
    size: Size,
    words: Zeroizing<[u16; MOST]>,
    count: usize,
    source: Source,
}

/// Where the words of a wallet come from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    /// The random numbers of the chip.
    Chip,
    Die,
    /// The person has them already.
    Person,
}

/// Nothing secret is in it. What is would not be `Copy`.
#[derive(Clone, Copy)]
enum Screen {
    /// Before the card was read. [`App::open`] gives the app away, and the words would stay where it was made.
    Opening,
    Home,
    Size {
        selected: usize,
        source: Source,
    },
    NoRandom(NoRandom),
    /// What a die is for.
    Die(Size),
    /// The face on the display.
    Roll(u8),
    Unfair,
    /// One word of the draft, letter by letter.
    Spell {
        at: usize,
        selected: usize,
    },
    Draft {
        selected: usize,
    },
    Mismatch,
    Sure {
        doubt: Doubt,
        selected: usize,
    },
    Saved,
    /// The saved wallet that does not open.
    Broken,
    Trouble {
        trouble: Trouble,
        then: Then,
    },
    Working,
    Words {
        selected: usize,
    },
    Passphrase {
        selected: usize,
    },
    PassphraseText,
    OtherLetter,
    TooLong,
    Addresses {
        selected: usize,
    },
    Address {
        at: usize,
    },
    CodesSaved,
    Keys {
        selected: usize,
    },
    KeyText {
        selected: usize,
    },
    Safety,
}

/// What cannot be taken back.
#[derive(Clone, Copy)]
enum Doubt {
    /// With the face that was on the display.
    LoseRolls(u8),
    LoseWords,
    /// The wallet in use is not on the card.
    Leave,
    /// See [`FlipBip::there`].
    Replace,
    Delete,
}

/// What is on the card, and not the phrase that is to be saved.
#[derive(Clone, PartialEq, Eq)]
enum There {
    Damaged,
    Other(Phrase),
}

/// Where the person was before something went wrong.
#[derive(Clone, Copy)]
enum Then {
    Home,
    Draft,
    Addresses,
}

/// A row of the first screen.
#[derive(Clone, Copy)]
enum Entry {
    /// Why nothing came from the card.
    Lack,
    Coin(Coin),
    Words,
    Passphrase,
    Save,
    Other(Source),
    Delete,
    Safety,
}

const COINS: [Entry; 4] =
    [Entry::Coin(Coin::Bitcoin), Entry::Coin(Coin::Ethereum), Entry::Coin(Coin::Dogecoin), Entry::Coin(Coin::Zcash)];
const WITH_SAVED: &[Entry] = &[
    Entry::Words,
    Entry::Passphrase,
    Entry::Other(Source::Chip),
    Entry::Other(Source::Die),
    Entry::Other(Source::Person),
    Entry::Delete,
    Entry::Safety,
];
/// Another wallet would take the place of this one, so it has to be saved or left first.
const WITH_UNSAVED: &[Entry] = &[Entry::Words, Entry::Passphrase, Entry::Save, Entry::Safety];
const WITH_NONE: &[Entry] = &[
    Entry::Other(Source::Chip),
    Entry::Other(Source::Die),
    Entry::Other(Source::Person),
    Entry::Passphrase,
    Entry::Safety,
];

/// The rows after the words of a draft.
#[derive(Clone, Copy)]
enum After {
    /// To the word that is missing.
    Next,
    Save,
    Use,
}

/// The rows of a passphrase.
#[derive(Clone, Copy)]
enum Extra {
    Show,
    Add,
    Remove,
}

const EXTRAS: [Extra; 3] = [Extra::Show, Extra::Add, Extra::Remove];

/// The rows after the addresses.
#[derive(Clone, Copy)]
enum Below {
    Codes,
    Keys,
}

/// The seed comes before the others.
const KEY_ROWS: usize = 1 + Key::ALL.len();

/// The arrow that goes down or stays there.
const fn arrow(touch: Touch) -> Option<Button> {
    match touch {
        Touch::Press(button @ (Button::Up | Button::Down | Button::Left | Button::Right))
        | Touch::Repeat(button @ (Button::Up | Button::Down | Button::Left | Button::Right)) => Some(button),
        _ => None,
    }
}

impl Draft {
    /// All the words of a wallet that is new.
    fn of(phrase: &Phrase, size: Size, source: Source) -> Self {
        let mut words = Zeroizing::new([0; MOST]);
        words[..size.words()].copy_from_slice(phrase.words());
        Self { size, words, count: size.words(), source }
    }

    /// None while a word is missing, or when they do not belong together.
    fn phrase(&self) -> Option<Phrase> {
        Phrase::new(&self.words[..self.count])
    }

    fn after(&self) -> &'static [After] {
        if self.count < self.size.words() {
            &[After::Next]
        } else if self.phrase().is_some() {
            &[After::Save, After::Use]
        } else {
            &[]
        }
    }

    /// The row to go on from, after the last word. There is none when they do not belong together.
    fn end(&self) -> usize {
        self.count - usize::from(self.after().is_empty())
    }
}

impl FlipBip {
    fn empty(screen: Screen, now: u32) -> Self {
        Self {
            screen,
            home: 0,
            phrase: None,
            is_saved: false,
            lack: None,
            passphrase: Secret::new(),
            wallet: None,
            work: None,
            due: now,
            code: None,
            draft: None,
            rolls: Rolls::new(Size::Twelve),
            spell: Spell::start(),
            there: None,
            scroll: Scroll::default(),
        }
    }

    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        let (before, after): (&'static [Entry], _) = match &self.phrase {
            Some(_) if self.is_saved => (&COINS, WITH_SAVED),
            Some(_) => (&COINS, WITH_UNSAVED),
            None if self.lack.is_some_and(|lack| lack != Lack::Nothing) => (&[Entry::Lack], WITH_NONE),
            None => (&[], WITH_NONE),
        };
        before.iter().chain(after).copied()
    }

    fn open(&mut self, screen: Screen) -> Change {
        self.screen = screen;
        Change::Opened
    }

    /// A text, from its start.
    fn open_text(&mut self, screen: Screen) -> Change {
        self.scroll = Scroll::default();
        self.open(screen)
    }

    /// The files of the codes belong to the wallet on the card, and go with it. So one that is not there has none.
    fn below(&self) -> &'static [Below] {
        if self.is_saved { &[Below::Codes, Below::Keys] } else { &[Below::Keys] }
    }

    fn go_back(&mut self, screen: Screen) -> Option<Change> {
        self.screen = screen;
        Some(Change::Returned)
    }

    /// Puts another phrase in use.
    fn take(&mut self, phrase: Option<Phrase>, is_saved: bool) {
        (self.phrase, self.is_saved) = (phrase, is_saved);
        (self.wallet, self.work, self.draft, self.there, self.home) = (None, None, None, None, 0);
    }

    fn load(&mut self, with: &mut With<'_>) {
        let loaded = vault::load(with.files);
        self.lack = loaded.as_ref().err().copied();
        self.take(loaded.ok(), true);
    }

    /// Whether the wallet in use is the one on the card. There may be another card by now.
    fn check_card(&mut self, with: &mut With<'_>) -> Result<(), Trouble> {
        match (vault::load(with.files), &self.phrase) {
            (Ok(there), Some(phrase)) if there == *phrase => Ok(()),
            (Err(Lack::Card(trouble)), _) => Err(trouble),
            _ => {
                (self.is_saved, self.home) = (false, 0);
                Err(Trouble::Gone)
            }
        }
    }

    fn set_passphrase(&mut self, passphrase: Secret<PASSPHRASE>) {
        self.passphrase = passphrase;
        (self.wallet, self.work) = (None, None);
    }

    /// The addresses of a coin, at once when they are there.
    fn show_coin(&mut self, coin: Coin, with: &With<'_>) -> Change {
        self.work = match (&self.wallet, &self.phrase) {
            (Some(wallet), _) if wallet.coin == coin => return self.open(Screen::Addresses { selected: 0 }),
            (Some(wallet), _) => Some(Work::with_seed(coin, wallet.seed.clone())),
            (None, Some(phrase)) => Some(Work::new(coin, phrase, self.passphrase.as_str())),
            (None, None) => return Change::Stay,
        };
        self.due = with.now;
        self.open(Screen::Working)
    }

    fn show_address(&mut self, at: usize) {
        self.code = self.wallet.as_ref().and_then(|wallet| draw::code(wallet.link(at).as_str()));
        self.screen = Screen::Address { at };
    }

    /// Saves the draft, or the wallet in use when there is none. What another wallet has on the card is only replaced
    /// by who `is_sure`.
    fn save(&mut self, is_sure: bool, with: &mut With<'_>) -> Change {
        let drafted = self.draft.as_ref().and_then(Draft::phrase);
        let then = if drafted.is_some() { Then::Draft } else { Then::Home };
        let Some(phrase) = drafted.or_else(|| self.phrase.clone()) else { return Change::Stay };
        let there = match vault::load(with.files) {
            Err(Lack::Card(trouble)) => return self.open(Screen::Trouble { trouble, then }),
            Err(Lack::Broken) => Some(There::Damaged),
            Ok(other) if other != phrase => Some(There::Other(other)),
            Err(Lack::Nothing) | Ok(_) => None,
        };
        // Who said yes said it about what was there then.
        if there.is_some() && !(is_sure && there == self.there) {
            self.there = there;
            return self.open(Screen::Sure { doubt: Doubt::Replace, selected: 0 });
        }
        if let Err(trouble) = vault::save(with.files, &phrase) {
            return self.open(Screen::Trouble { trouble, then });
        }
        self.lack = None;
        if self.draft.is_some() {
            self.take(Some(phrase), true);
        }
        (self.is_saved, self.there, self.home) = (true, None, 0);
        self.open(Screen::Saved)
    }

    fn delete(&mut self, with: &mut With<'_>) -> Change {
        let deleted = self.check_card(with).and_then(|()| {
            let deleted = vault::delete(with.files);
            // Also when it went wrong in the middle, so that the screen says what is there.
            self.load(with);
            deleted
        });
        self.screen = match deleted {
            Ok(()) => Screen::Home,
            Err(trouble) => Screen::Trouble { trouble, then: Then::Home },
        };
        Change::Opened
    }

    fn save_codes(&mut self, with: &mut With<'_>) -> Change {
        let checked = self.check_card(with);
        let Some(wallet) = &self.wallet else { return Change::Stay };
        self.screen = match checked.and_then(|()| vault::save_codes(with.files, wallet)) {
            Ok(()) => Screen::CodesSaved,
            Err(trouble) => Screen::Trouble { trouble, then: Then::Addresses },
        };
        Change::Opened
    }

    fn touch_home(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = self.entries().count();
        if !is_ok {
            self.home = step(self.home, count, touch);
            return Change::Moved;
        }
        match self.entries().nth(self.home) {
            Some(Entry::Lack) => {
                // The card may be back by now.
                self.load(with);
                self.screen = match self.lack {
                    Some(Lack::Card(trouble)) => Screen::Trouble { trouble, then: Then::Home },
                    Some(Lack::Broken) => Screen::Broken,
                    Some(Lack::Nothing) | None => return Change::Opened,
                };
                Change::Opened
            }
            Some(Entry::Coin(coin)) => self.show_coin(coin, with),
            Some(Entry::Words) => self.open(Screen::Words { selected: 0 }),
            Some(Entry::Passphrase) if self.passphrase.is_empty() => self.ask_passphrase(with),
            Some(Entry::Passphrase) => self.open(Screen::Passphrase { selected: 0 }),
            Some(Entry::Save) => self.save(false, with),
            Some(Entry::Other(source)) => self.open(Screen::Size { selected: 0, source }),
            Some(Entry::Delete) => self.open(Screen::Sure { doubt: Doubt::Delete, selected: 0 }),
            Some(Entry::Safety) => self.open_text(Screen::Safety),
            None => Change::Stay,
        }
    }

    fn ask_passphrase(&self, with: &With<'_>) -> Change {
        let longest = PASSPHRASE - self.passphrase.as_str().len();
        Change::Ask(Ask::Secret { title: WORDS.of(with.language).passphrase, longest })
    }

    fn touch_passphrase(&mut self, selected: usize, touch: Touch, is_ok: bool, with: &With<'_>) -> Change {
        match EXTRAS.get(selected) {
            Some(Extra::Show) if is_ok => self.open_text(Screen::PassphraseText),
            Some(Extra::Add) if is_ok && self.passphrase.as_str().len() == PASSPHRASE => self.open(Screen::TooLong),
            Some(Extra::Add) if is_ok => self.ask_passphrase(with),
            Some(Extra::Remove) if is_ok => {
                self.set_passphrase(Secret::new());
                self.screen = Screen::Home;
                Change::Returned
            }
            _ => {
                self.screen = Screen::Passphrase { selected: step(selected, EXTRAS.len(), touch) };
                Change::Moved
            }
        }
    }

    fn make(&mut self, size: Size, with: &mut With<'_>) -> Change {
        let mut chance = Zeroizing::new([0; Size::TwentyFour.entropy()]);
        let chance = &mut chance[..size.entropy()];
        if let Err(none) = with.device.random_bytes(chance) {
            return self.open(Screen::NoRandom(none));
        }
        self.draft = Phrase::of_entropy(chance).map(|phrase| Draft::of(&phrase, size, Source::Chip));
        self.open(Screen::Draft { selected: 0 })
    }

    /// Adds the roll on the display, and goes on to the words after the last one.
    fn roll(&mut self, face: u8) -> Change {
        self.rolls.add(face);
        let size = self.rolls.size();
        match self.rolls.phrase() {
            None => Change::Moved,
            Some(Err(dice::Unfair)) => self.open(Screen::Unfair),
            Some(Ok(phrase)) => {
                self.draft = Some(Draft::of(&phrase, size, Source::Die));
                self.rolls = Rolls::new(size);
                self.open(Screen::Draft { selected: 0 })
            }
        }
    }

    fn touch_roll(&mut self, face: u8, touch: Touch, is_ok: bool) -> Change {
        if is_ok || arrow(touch) == Some(Button::Right) {
            return self.roll(face);
        }
        match arrow(touch) {
            Some(Button::Up) => self.screen = Screen::Roll(face % FACES + 1),
            Some(Button::Down) => self.screen = Screen::Roll((face + FACES - 2) % FACES + 1),
            Some(Button::Left) => self.rolls.take_back(),
            _ => return Change::Stay,
        }
        Change::Moved
    }

    /// From before its first letter.
    fn start_word(&mut self, at: usize) -> Change {
        self.spell = Spell::start();
        self.open(Screen::Spell { at, selected: 0 })
    }

    fn touch_spell(&mut self, at: usize, selected: usize, touch: Touch, is_ok: bool) -> Change {
        if !is_ok {
            self.screen = Screen::Spell { at, selected: leap(selected, self.spell.count(), touch) };
            return Change::Moved;
        }
        let Choice::Word(word) = self.spell.choice(selected) else {
            self.spell = self.spell.go_on(selected);
            return self.open(Screen::Spell { at, selected: 0 });
        };
        let Some(draft) = &mut self.draft else { return Change::Stay };
        let is_next = at == draft.count;
        draft.words[at] = word;
        draft.count = draft.count.max(at + 1);
        if draft.count < draft.size.words() && is_next {
            return self.start_word(at + 1);
        }
        let screen = if draft.count == draft.size.words() && draft.phrase().is_none() {
            Screen::Mismatch
        } else {
            // What to do with them is after the last one.
            Screen::Draft { selected: if is_next { draft.end() } else { at } }
        };
        self.open(screen)
    }

    fn touch_draft(&mut self, selected: usize, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let Some(draft) = &self.draft else { return Change::Stay };
        let after = draft.after();
        if !is_ok {
            self.screen = Screen::Draft { selected: leap(selected, draft.count + after.len(), touch) };
            return Change::Moved;
        }
        match selected.checked_sub(draft.count).and_then(|at| after.get(at)) {
            None if draft.source != Source::Person => Change::Stay,
            None | Some(After::Next) => self.start_word(selected),
            Some(After::Save) => self.save(false, with),
            Some(After::Use) => {
                self.take(draft.phrase(), false);
                self.open(Screen::Home)
            }
        }
    }

    /// The first answer changes nothing.
    fn answer(&mut self, doubt: Doubt, is_first: bool, with: &mut With<'_>) -> Change {
        self.screen = if is_first { self.before(doubt) } else { Screen::Home };
        match doubt {
            _ if is_first => {}
            Doubt::LoseRolls(_) => self.rolls = Rolls::new(self.rolls.size()),
            Doubt::LoseWords => self.draft = None,
            Doubt::Leave => self.load(with),
            Doubt::Replace => return self.save(true, with),
            Doubt::Delete => return self.delete(with),
        }
        Change::Returned
    }

    /// Where the question came from.
    fn before(&self, doubt: Doubt) -> Screen {
        match (doubt, &self.draft) {
            (Doubt::LoseRolls(face), _) => Screen::Roll(face),
            (Doubt::LoseWords | Doubt::Replace, Some(draft)) => Screen::Draft { selected: draft.end() },
            _ => Screen::Home,
        }
    }

    fn after_trouble(&self, then: Then) -> Screen {
        match (then, &self.draft) {
            (Then::Draft, Some(draft)) => Screen::Draft { selected: draft.end() },
            (Then::Addresses, _) => Screen::Addresses { selected: ADDRESSES },
            _ => Screen::Home,
        }
    }

    fn touch_screen(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        match self.screen {
            Screen::Home => self.touch_home(touch, is_ok, with),
            Screen::Size { selected, source } if is_ok => {
                let size = Size::ALL[selected];
                match source {
                    Source::Chip => self.make(size, with),
                    Source::Die => self.open(Screen::Die(size)),
                    Source::Person => {
                        self.draft = Some(Draft { size, words: Zeroizing::new([0; MOST]), count: 0, source });
                        self.start_word(0)
                    }
                }
            }
            Screen::Size { selected, source } => {
                self.screen = Screen::Size { selected: step(selected, Size::ALL.len(), touch), source };
                Change::Moved
            }
            Screen::Die(size) if is_ok => {
                self.rolls = Rolls::new(size);
                self.open(Screen::Roll(1))
            }
            Screen::Unfair if is_ok => {
                self.rolls = Rolls::new(self.rolls.size());
                self.open(Screen::Roll(1))
            }
            Screen::Roll(face) => self.touch_roll(face, touch, is_ok),
            Screen::Spell { at, selected } => self.touch_spell(at, selected, touch, is_ok),
            Screen::Draft { selected } => self.touch_draft(selected, touch, is_ok, with),
            Screen::Mismatch if is_ok => self.open(Screen::Draft { selected: 0 }),
            Screen::Sure { doubt, selected } if is_ok => self.answer(doubt, selected == 0, with),
            Screen::Sure { doubt, selected } => {
                self.screen = Screen::Sure { doubt, selected: step(selected, 2, touch) };
                Change::Moved
            }
            Screen::Saved | Screen::PassphraseText if is_ok => self.open(Screen::Home),
            Screen::Words { selected } => {
                let count = self.phrase.as_ref().map_or(0, |phrase| phrase.words().len());
                self.screen = Screen::Words { selected: leap(selected, count, touch) };
                Change::Moved
            }
            Screen::Passphrase { selected } => self.touch_passphrase(selected, touch, is_ok, with),
            Screen::Addresses { selected } if is_ok => {
                match selected.checked_sub(ADDRESSES).and_then(|at| self.below().get(at)) {
                    Some(Below::Codes) => self.save_codes(with),
                    Some(Below::Keys) => self.open(Screen::Keys { selected: 0 }),
                    None => {
                        self.show_address(selected);
                        Change::Opened
                    }
                }
            }
            Screen::Addresses { selected } => {
                let count = ADDRESSES + self.below().len();
                self.screen = Screen::Addresses { selected: step(selected, count, touch) };
                Change::Moved
            }
            Screen::Address { at } => {
                match arrow(touch) {
                    Some(Button::Right | Button::Down) => self.show_address((at + 1) % ADDRESSES),
                    Some(Button::Left | Button::Up) => self.show_address((at + ADDRESSES - 1) % ADDRESSES),
                    _ => return Change::Stay,
                }
                Change::Opened
            }
            Screen::Keys { selected } if is_ok => self.open_text(Screen::KeyText { selected }),
            Screen::Keys { selected } => {
                self.screen = Screen::Keys { selected: step(selected, KEY_ROWS, touch) };
                Change::Moved
            }
            Screen::PassphraseText | Screen::KeyText { .. } | Screen::Safety => {
                self.scroll.touch(touch);
                Change::Stay
            }
            _ => Change::Stay,
        }
    }

    fn back_from_screen(&mut self) -> Option<Change> {
        let screen = match self.screen {
            Screen::Home if self.phrase.is_some() && !self.is_saved => {
                return Some(self.open(Screen::Sure { doubt: Doubt::Leave, selected: 0 }));
            }
            Screen::Opening | Screen::Home => return None,
            Screen::Die(size) => Screen::Size { selected: place_of(size), source: Source::Die },
            Screen::Roll(_) if self.rolls.count() == 0 => {
                Screen::Size { selected: place_of(self.rolls.size()), source: Source::Die }
            }
            Screen::Roll(face) => {
                return Some(self.open(Screen::Sure { doubt: Doubt::LoseRolls(face), selected: 0 }));
            }
            Screen::Spell { at, .. } => match (self.spell.go_back(), &self.draft) {
                (Some((spell, selected)), _) => {
                    self.spell = spell;
                    Screen::Spell { at, selected }
                }
                (None, Some(draft)) if draft.count > 0 => Screen::Draft { selected: at },
                (None, draft) => {
                    let selected = draft.as_ref().map_or(0, |draft| place_of(draft.size));
                    self.draft = None;
                    Screen::Size { selected, source: Source::Person }
                }
            },
            Screen::Draft { .. } => {
                return Some(self.open(Screen::Sure { doubt: Doubt::LoseWords, selected: 0 }));
            }
            Screen::Mismatch => Screen::Draft { selected: 0 },
            Screen::Sure { doubt, .. } => self.before(doubt),
            Screen::Trouble { then, .. } => self.after_trouble(then),
            Screen::Working => {
                self.work = None;
                Screen::Home
            }
            Screen::PassphraseText | Screen::OtherLetter | Screen::TooLong if !self.passphrase.is_empty() => {
                Screen::Passphrase { selected: 0 }
            }
            Screen::Address { at } => Screen::Addresses { selected: at },
            Screen::CodesSaved => Screen::Addresses { selected: ADDRESSES },
            Screen::Keys { .. } => Screen::Addresses { selected: ADDRESSES + self.below().len() - 1 },
            Screen::KeyText { selected } => Screen::Keys { selected },
            _ => Screen::Home,
        };
        self.go_back(screen)
    }

    fn add_passphrase(&mut self, answer: Answer<'_>) -> Change {
        let Answer::Secret(text) = answer else { return Change::Returned };
        if !passphrase::can_be(text) {
            return self.open(Screen::OtherLetter);
        }
        let mut whole = self.passphrase.clone();
        if !whole.push(text) {
            return self.open(Screen::TooLong);
        }
        self.set_passphrase(whole);
        // One letter that is wrong would open another wallet, so it is there to be read.
        self.open_text(Screen::PassphraseText)
    }

    fn go_on(&mut self, with: &mut With<'_>) -> Change {
        if let Screen::Opening = self.screen {
            self.load(with);
            return self.open(Screen::Home);
        }
        let Some(work) = &mut self.work else { return Change::Stay };
        self.due = with.now;
        let before = work.percent();
        if let Some(wallet) = work.go_on() {
            (self.wallet, self.work) = (Some(wallet), None);
            return self.open(Screen::Addresses { selected: 0 });
        }
        if work.percent() == before { Change::Stay } else { Change::Progress }
    }
}

/// Does the work, and leaves the stack that it took clean. That cannot wait for the end: whoever called copies the
/// answer whole, and the bytes of it that nobody set are what was on the stack.
fn cleanly<T>(work: impl FnOnce() -> T) -> T {
    let done = apart(work);
    wipe_stack();
    done
}

/// Only what is under the one who calls [`wipe_stack`] is wiped, so the work has to be there too.
#[inline(never)]
fn apart<T>(work: impl FnOnce() -> T) -> T {
    work()
}

/// Goes over more than the longest way through the keys takes: 6.6 kB, and 8.5 kB with a picture, counted on an emulated
/// Flipper.
#[inline(never)]
fn wipe_stack() {
    let mut place = [0_u32; 10 * 1024 / 4];
    place.zeroize();
    black_box(&mut place);
}

impl App for FlipBip {
    const ABOUT: About = About {
        id: "flipbip",
        name: Both { english: "FlipBIP", portuguese: "FlipBIP" },
        purpose: Both {
            english: "Addresses of a wallet, from its words",
            portuguese: "Endereços de uma carteira, das palavras dela",
        },
        group: Group::Tools,
        folder: "flipbip",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/flipbip",
            authors: "Struan Clark (xtruan), wh00hw",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = scenes::SCENES;

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        Self::empty(Screen::Opening, with.now)
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        cleanly(|| self.show_screen(language, show));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        cleanly(|| self.touch_screen(touch, is_ok, with))
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        cleanly(|| self.back_from_screen())
    }

    fn answered(&mut self, answer: Answer<'_>, _with: &mut With<'_>) -> Change {
        cleanly(|| self.add_passphrase(answer))
    }

    fn wakes(&self) -> Option<u32> {
        (self.work.is_some() || matches!(self.screen, Screen::Opening)).then_some(self.due)
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        cleanly(|| self.go_on(with))
    }

    fn leave(&mut self, _with: &mut With<'_>) {
        // The empty one is put together on the stack, and brings along what was there. So it is clean by now.
        cleanly(|| *self = Self::empty(Screen::Home, self.due));
        // So that nobody takes it for work without a use.
        black_box(self);
    }

    /// Whoever reads the code needs the light, for as long as it takes.
    fn keeps_light(&self) -> bool {
        matches!(self.screen, Screen::Address { .. })
    }
}

/// Where a size is in the list of them.
fn place_of(size: Size) -> usize {
    Size::ALL.iter().position(|other| *other == size).unwrap_or(0)
}
