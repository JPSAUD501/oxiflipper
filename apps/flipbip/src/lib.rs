// SPDX-License-Identifier: GPL-3.0-only

//! Makes a wallet, or opens one from the words of its recovery phrase, and shows its addresses. Its files are those of
//! Momentum's FlipBIP.
//!
//! The words, the passphrase, the rolls of the die, the seed and the keys are wiped as they go. What is not in the reach
//! of an app is the keyboard of the firmware, which the passphrase is typed with.

#![no_std]
#![forbid(unsafe_code)]

mod base58;
pub mod dice;
mod draw;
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

use oxiflipper_design::{Key as Button, Line, Scroll, Touch, View, leap, step};
use oxiflipper_kit::{About, Answer, App, Ask, Both, Change, Group, Language, License, Origin, Scene, Trouble, With};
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
/// As many letters as the keyboard takes at once.
const TYPED: usize = 64;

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
}

/// A phrase that is not in use yet.
struct Draft {
    size: Size,
    words: Zeroizing<[u16; MOST]>,
    count: usize,
    /// It comes from a die, so there is nothing to correct in it.
    is_new: bool,
}

enum Screen {
    /// Before the card was read. [`App::open`] gives the app away, and the words would stay where it was made.
    Opening,
    Home,
    Size {
        selected: usize,
        is_new: bool,
    },
    /// What a die is for.
    Die(Size),
    Roll {
        rolls: Rolls,
        face: u8,
    },
    Unfair(Size),
    /// One word of the draft, letter by letter.
    Spell {
        at: usize,
        spell: Spell,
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
    PassphraseText(Scroll),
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
        scroll: Scroll,
    },
    Safety(Scroll),
}

/// What cannot be taken back.
enum Doubt {
    LoseRolls {
        rolls: Rolls,
        face: u8,
    },
    LoseWords,
    /// The wallet in use is not on the card.
    Leave,
    /// The first and the last word of the one that is on the card, when it opens.
    Replace(Option<[u16; 2]>),
    Delete,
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
    New,
    Enter,
    Delete,
    Safety,
}

const COINS: [Entry; 4] =
    [Entry::Coin(Coin::Bitcoin), Entry::Coin(Coin::Ethereum), Entry::Coin(Coin::Dogecoin), Entry::Coin(Coin::Zcash)];
const WITH_SAVED: &[Entry] = &[Entry::Words, Entry::Passphrase, Entry::New, Entry::Enter, Entry::Delete, Entry::Safety];
/// Another wallet would take the place of this one, so it has to be saved or left first.
const WITH_UNSAVED: &[Entry] = &[Entry::Words, Entry::Passphrase, Entry::Save, Entry::Safety];
const WITH_NONE: &[Entry] = &[Entry::New, Entry::Enter, Entry::Passphrase, Entry::Safety];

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
const CODES: usize = ADDRESSES;
const KEYS: usize = ADDRESSES + 1;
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

    fn go_back(&mut self, screen: Screen) -> Option<Change> {
        self.screen = screen;
        Some(Change::Returned)
    }

    /// Puts another phrase in use.
    fn take(&mut self, phrase: Option<Phrase>, is_saved: bool) {
        (self.phrase, self.is_saved) = (phrase, is_saved);
        (self.wallet, self.work, self.draft, self.home) = (None, None, None, 0);
    }

    fn load(&mut self, with: &mut With<'_>) {
        let loaded = vault::load(with.files);
        self.lack = loaded.as_ref().err().copied();
        self.take(loaded.ok(), true);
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
            Err(Lack::Broken) => Some(None),
            Ok(other) if other.words() != phrase.words() => {
                let words = other.words();
                Some(Some([words[0], words[words.len() - 1]]))
            }
            Err(Lack::Nothing) | Ok(_) => None,
        };
        if let (Some(there), false) = (there, is_sure) {
            return self.open(Screen::Sure { doubt: Doubt::Replace(there), selected: 0 });
        }
        if let Err(trouble) = vault::save(with.files, &phrase) {
            return self.open(Screen::Trouble { trouble, then });
        }
        self.lack = None;
        if self.draft.is_some() {
            self.take(Some(phrase), true);
        }
        self.is_saved = true;
        self.home = 0;
        self.open(Screen::Saved)
    }

    fn delete(&mut self, with: &mut With<'_>) -> Change {
        let deleted = vault::delete(with.files);
        // Also when it went wrong in the middle, so that the screen says what is there.
        self.load(with);
        self.screen = match deleted {
            Ok(()) => Screen::Home,
            Err(trouble) => Screen::Trouble { trouble, then: Then::Home },
        };
        Change::Opened
    }

    fn save_codes(&mut self, with: &mut With<'_>) -> Change {
        let Some(wallet) = &self.wallet else { return Change::Stay };
        self.screen = match vault::save_codes(with.files, wallet) {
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
            Some(Entry::New) => self.open(Screen::Size { selected: 0, is_new: true }),
            Some(Entry::Enter) => self.open(Screen::Size { selected: 0, is_new: false }),
            Some(Entry::Delete) => self.open(Screen::Sure { doubt: Doubt::Delete, selected: 0 }),
            Some(Entry::Safety) => self.open(Screen::Safety(Scroll::default())),
            None => Change::Stay,
        }
    }

    fn ask_passphrase(&self, with: &With<'_>) -> Change {
        let longest = TYPED.min(PASSPHRASE - self.passphrase.as_str().len());
        Change::Ask(Ask::Text { title: WORDS.of(with.language).passphrase, longest, text: Line::default() })
    }

    fn touch_passphrase(&mut self, selected: usize, touch: Touch, is_ok: bool, with: &With<'_>) -> Change {
        match EXTRAS.get(selected) {
            Some(Extra::Show) if is_ok => self.open(Screen::PassphraseText(Scroll::default())),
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

    /// Adds the roll on the display, and goes on to the words after the last one.
    fn roll(&mut self) -> Change {
        let Screen::Roll { rolls, face } = &mut self.screen else { return Change::Stay };
        rolls.add(*face);
        let size = rolls.size();
        match rolls.phrase() {
            None => Change::Moved,
            Some(Err(dice::Unfair)) => self.open(Screen::Unfair(size)),
            Some(Ok(phrase)) => {
                let mut words = Zeroizing::new([0; MOST]);
                words[..size.words()].copy_from_slice(phrase.words());
                self.draft = Some(Draft { size, words, count: size.words(), is_new: true });
                self.open(Screen::Draft { selected: 0 })
            }
        }
    }

    fn touch_roll(&mut self, touch: Touch, is_ok: bool) -> Change {
        if is_ok || arrow(touch) == Some(Button::Right) {
            return self.roll();
        }
        let Screen::Roll { rolls, face } = &mut self.screen else { return Change::Stay };
        match arrow(touch) {
            Some(Button::Up) => *face = *face % FACES + 1,
            Some(Button::Down) => *face = (*face + FACES - 2) % FACES + 1,
            Some(Button::Left) => rolls.take_back(),
            _ => return Change::Stay,
        }
        Change::Moved
    }

    fn touch_spell(&mut self, touch: Touch, is_ok: bool) -> Change {
        let Screen::Spell { at, spell, selected } = &mut self.screen else { return Change::Stay };
        if !is_ok {
            *selected = leap(*selected, spell.count(), touch);
            return Change::Moved;
        }
        let Choice::Word(word) = spell.choice(*selected) else {
            (*spell, *selected) = (spell.go_on(*selected), 0);
            return Change::Opened;
        };
        let (at, Some(draft)) = (*at, &mut self.draft) else { return Change::Stay };
        let is_next = at == draft.count;
        draft.words[at] = word;
        draft.count = draft.count.max(at + 1);
        self.screen = if draft.count < draft.size.words() && is_next {
            Screen::Spell { at: at + 1, spell: Spell::start(), selected: 0 }
        } else if draft.count == draft.size.words() && draft.phrase().is_none() {
            Screen::Mismatch
        } else {
            // What to do with them is after the last one.
            Screen::Draft { selected: if is_next { draft.end() } else { at } }
        };
        Change::Opened
    }

    fn touch_draft(&mut self, selected: usize, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let Some(draft) = &self.draft else { return Change::Stay };
        let after = draft.after();
        if !is_ok {
            self.screen = Screen::Draft { selected: leap(selected, draft.count + after.len(), touch) };
            return Change::Moved;
        }
        match selected.checked_sub(draft.count).and_then(|at| after.get(at)) {
            None if draft.is_new => Change::Stay,
            None | Some(After::Next) => self.open(Screen::Spell { at: selected, spell: Spell::start(), selected: 0 }),
            Some(After::Save) => self.save(false, with),
            Some(After::Use) => {
                self.take(draft.phrase(), false);
                self.open(Screen::Home)
            }
        }
    }

    /// The first answer changes nothing.
    fn answer(&mut self, is_first: bool, with: &mut With<'_>) -> Change {
        let Screen::Sure { doubt, .. } = core::mem::replace(&mut self.screen, Screen::Home) else {
            return Change::Stay;
        };
        if is_first {
            self.stay(doubt);
            return Change::Returned;
        }
        match doubt {
            Doubt::LoseRolls { .. } => {}
            Doubt::LoseWords => self.draft = None,
            Doubt::Leave => self.load(with),
            Doubt::Replace(_) => return self.save(true, with),
            Doubt::Delete => return self.delete(with),
        }
        Change::Returned
    }

    /// Back to where the question came from.
    fn stay(&mut self, doubt: Doubt) {
        self.screen = match (doubt, &self.draft) {
            (Doubt::LoseRolls { rolls, face }, _) => Screen::Roll { rolls, face },
            (Doubt::LoseWords | Doubt::Replace(_), Some(draft)) => Screen::Draft { selected: draft.end() },
            _ => Screen::Home,
        };
    }

    fn after_trouble(&self, then: Then) -> Screen {
        match (then, &self.draft) {
            (Then::Draft, Some(draft)) => Screen::Draft { selected: draft.end() },
            (Then::Addresses, _) => Screen::Addresses { selected: CODES },
            _ => Screen::Home,
        }
    }

    /// Nothing secret is left in here, nor in the part of the stack that was used for it.
    fn wipe(&mut self) {
        self.take(None, false);
        self.passphrase = Secret::new();
        self.screen = Screen::Home;
        // So that nobody takes it for work without a use.
        black_box(&mut *self);
        wipe_stack();
    }
}

/// What a function leaves behind when it returns is still in memory. This goes over as much of it as the longest way
/// through the keys takes.
#[inline(never)]
fn wipe_stack() {
    let mut place = [0_u8; 10 * 1024];
    place.zeroize();
    black_box(&mut place);
}

/// None of these goes into whoever calls it. What they move from one place to another stays in memory where it was, and
/// only what is under the caller is gone over at the end.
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

    const SCENES: &'static [Scene] = scenes::SCENES;

    #[inline(never)]
    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        Self {
            screen: Screen::Opening,
            home: 0,
            phrase: None,
            is_saved: false,
            lack: None,
            passphrase: Secret::new(),
            wallet: None,
            work: None,
            due: with.now,
            code: None,
            draft: None,
        }
    }

    #[inline(never)]
    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        self.show_screen(language, show);
    }

    #[inline(never)]
    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        match &mut self.screen {
            Screen::Home => self.touch_home(touch, is_ok, with),
            Screen::Size { selected, is_new } if is_ok => {
                let (size, is_new) = (Size::ALL[*selected], *is_new);
                if is_new {
                    return self.open(Screen::Die(size));
                }
                self.draft = Some(Draft { size, words: Zeroizing::new([0; MOST]), count: 0, is_new });
                self.open(Screen::Spell { at: 0, spell: Spell::start(), selected: 0 })
            }
            Screen::Size { selected, .. } => {
                *selected = step(*selected, Size::ALL.len(), touch);
                Change::Moved
            }
            Screen::Die(size) | Screen::Unfair(size) if is_ok => {
                let rolls = Rolls::new(*size);
                self.open(Screen::Roll { rolls, face: 1 })
            }
            Screen::Roll { .. } => self.touch_roll(touch, is_ok),
            Screen::Spell { .. } => self.touch_spell(touch, is_ok),
            Screen::Draft { selected } => {
                let selected = *selected;
                self.touch_draft(selected, touch, is_ok, with)
            }
            Screen::Mismatch if is_ok => self.open(Screen::Draft { selected: 0 }),
            Screen::Sure { selected, .. } if is_ok => {
                let is_first = *selected == 0;
                self.answer(is_first, with)
            }
            Screen::Sure { selected, .. } => {
                *selected = step(*selected, 2, touch);
                Change::Moved
            }
            Screen::Saved if is_ok => self.open(Screen::Home),
            Screen::Words { selected } => {
                *selected = leap(*selected, self.phrase.as_ref().map_or(0, |phrase| phrase.words().len()), touch);
                Change::Moved
            }
            Screen::Passphrase { selected } => {
                let selected = *selected;
                self.touch_passphrase(selected, touch, is_ok, with)
            }
            Screen::Addresses { selected } => match *selected {
                CODES if is_ok => self.save_codes(with),
                KEYS if is_ok => self.open(Screen::Keys { selected: 0 }),
                at if is_ok => {
                    self.show_address(at);
                    Change::Opened
                }
                at => {
                    *selected = step(at, KEYS + 1, touch);
                    Change::Moved
                }
            },
            Screen::Address { at } => {
                let at = *at;
                match arrow(touch) {
                    Some(Button::Right | Button::Down) => self.show_address((at + 1) % ADDRESSES),
                    Some(Button::Left | Button::Up) => self.show_address((at + ADDRESSES - 1) % ADDRESSES),
                    _ => return Change::Stay,
                }
                Change::Opened
            }
            Screen::Keys { selected } if is_ok => {
                let selected = *selected;
                self.open(Screen::KeyText { selected, scroll: Scroll::default() })
            }
            Screen::Keys { selected } => {
                *selected = step(*selected, KEY_ROWS, touch);
                Change::Moved
            }
            Screen::PassphraseText(scroll) | Screen::KeyText { scroll, .. } | Screen::Safety(scroll) => {
                scroll.touch(touch);
                Change::Stay
            }
            _ => Change::Stay,
        }
    }

    #[inline(never)]
    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        let screen = match core::mem::replace(&mut self.screen, Screen::Home) {
            Screen::Home if self.phrase.is_some() && !self.is_saved => {
                return Some(self.open(Screen::Sure { doubt: Doubt::Leave, selected: 0 }));
            }
            Screen::Opening | Screen::Home => return None,
            Screen::Die(size) => Screen::Size { selected: place_of(size), is_new: true },
            Screen::Roll { rolls, .. } if rolls.count() == 0 => {
                Screen::Size { selected: place_of(rolls.size()), is_new: true }
            }
            Screen::Roll { rolls, face } => {
                return Some(self.open(Screen::Sure { doubt: Doubt::LoseRolls { rolls, face }, selected: 0 }));
            }
            Screen::Spell { at, spell, .. } => match (spell.go_back(), &self.draft) {
                (Some((spell, selected)), _) => Screen::Spell { at, spell, selected },
                (None, Some(draft)) if draft.count > 0 => Screen::Draft { selected: at },
                (None, draft) => {
                    let selected = draft.as_ref().map_or(0, |draft| place_of(draft.size));
                    self.draft = None;
                    Screen::Size { selected, is_new: false }
                }
            },
            Screen::Draft { .. } => {
                return Some(self.open(Screen::Sure { doubt: Doubt::LoseWords, selected: 0 }));
            }
            Screen::Mismatch => Screen::Draft { selected: 0 },
            Screen::Sure { doubt, .. } => {
                self.stay(doubt);
                return Some(Change::Returned);
            }
            Screen::Trouble { then, .. } => self.after_trouble(then),
            Screen::Working => {
                self.work = None;
                Screen::Home
            }
            Screen::PassphraseText(_) | Screen::OtherLetter | Screen::TooLong if !self.passphrase.is_empty() => {
                Screen::Passphrase { selected: 0 }
            }
            Screen::Address { at } => Screen::Addresses { selected: at },
            Screen::CodesSaved => Screen::Addresses { selected: CODES },
            Screen::Keys { .. } => Screen::Addresses { selected: KEYS },
            Screen::KeyText { selected, .. } => Screen::Keys { selected },
            _ => Screen::Home,
        };
        self.go_back(screen)
    }

    #[inline(never)]
    fn answered(&mut self, answer: Answer<'_>, _with: &mut With<'_>) -> Change {
        let Answer::Text(text) = answer else { return Change::Returned };
        if !passphrase::can_be(text) {
            return self.open(Screen::OtherLetter);
        }
        let mut whole = self.passphrase.clone();
        if !whole.push(text) {
            return self.open(Screen::TooLong);
        }
        self.set_passphrase(whole);
        // One letter that is wrong would open another wallet, so it is there to be read.
        self.open(Screen::PassphraseText(Scroll::default()))
    }

    fn wakes(&self) -> Option<u32> {
        (self.work.is_some() || matches!(self.screen, Screen::Opening)).then_some(self.due)
    }

    #[inline(never)]
    fn wake(&mut self, with: &mut With<'_>) -> Change {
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

    #[inline(never)]
    fn leave(&mut self, _with: &mut With<'_>) {
        self.wipe();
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
