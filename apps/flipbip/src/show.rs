// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{
    Action, Canvas, Content, Detail, Details, Fact, Icon, Line, List, Message, Name, Page, Picture, Progress, Question,
    Row, Value, View,
};
use oxiflipper_kit::Language;

use crate::{
    After, CODES, Doubt, Draft, EXTRAS, Entry, Extra, FlipBip, KEY_ROWS, KEYS, Screen, draw,
    phrase::{Size, word},
    secret::Secret,
    spell::{Choice, Spell},
    vault::Lack,
    wallet::{ADDRESSES, Key, Wallet, Work},
    words::{Told, WORDS, Words},
};

type Show<'s> = &'s mut dyn FnMut(&View<'_>);
type ShowRow<'s> = &'s mut dyn FnMut(Row<'_>);

const fn message<'a>(icon: Icon, (heading, body): (&'a str, &'a str)) -> Content<'a> {
    Content::Message(Message { picture: Picture::Icon(icon), heading, body, progress: None })
}

/// One of a phrase, with its place in it, which counts from one.
fn numbered(at: usize, number: u16) -> Secret<16> {
    let mut text = Secret::new();
    let place = at as u8 + 1;
    for digit in [place / 10, place % 10] {
        text.push(char::from(b'0' + digit).encode_utf8(&mut [0; 4]));
    }
    text.push("  ");
    text.push(word(number));
    text
}

fn show_list(title: &str, count: usize, selected: usize, row: &dyn Fn(usize, ShowRow<'_>), show: Show<'_>) {
    show(&View::new(title, Content::List(List { count, selected, row, empty: None })));
}

impl FlipBip {
    pub(crate) fn show_screen(&self, language: Language, show: Show<'_>) {
        let words = WORDS.of(language);
        // A message that OK goes on from.
        let mut tell = |icon, told: Told, action| {
            show(&View { action: Some(Action::press(action)), ..View::new(words.title, message(icon, told)) });
        };
        match &self.screen {
            Screen::Opening => show_list(words.title, 0, 0, &|_, _| {}, show),
            Screen::Home => self.show_home(words, show),
            Screen::Size { selected, .. } => {
                let row = |at: usize, show: ShowRow<'_>| {
                    let size = Size::ALL[at];
                    let name = Line::from_format(format_args!("{} {}", size.words(), words.count));
                    show(Row::new(name.as_str(), Action::press(words.choose)));
                };
                show_list(words.how_many, Size::ALL.len(), *selected, &row, show);
            }
            Screen::Die(size) => {
                let [before, after] = words.die_body;
                let rolls = crate::dice::Rolls::new(*size).needed();
                let body = Line::from_format(format_args!("{before}{rolls}{after}"));
                let content = message(Icon::Game, (words.die, body.as_str()));
                show(&View { action: Some(Action::press(words.begin)), ..View::new(words.new, content) });
            }
            Screen::Roll { rolls, face } => {
                let face = Line::from_format(format_args!("{face}"));
                let count = Line::from_format(format_args!("{}/{}", rolls.count(), rolls.needed()));
                let count = Fact { name: words.rolled, value: count.as_str(), sideways: true };
                let last = if rolls.count() == 0 { "−" } else { rolls.last() };
                let facts = [count, Fact::new(words.last, last)];
                let value = Value { number: face.as_str(), facts: &facts, state: "", sends: false, pressed: None };
                let view = View::new(words.roll, Content::Value(value));
                show(&View { action: Some(Action::press(words.add)), ..view });
            }
            Screen::Unfair(_) => tell(Icon::Warning, words.unfair, words.begin),
            Screen::Spell { at, spell, selected } => self.show_spell(*at, spell, *selected, words, show),
            Screen::Draft { selected } => {
                if let Some(draft) = &self.draft {
                    show_draft(draft, *selected, words, show);
                }
            }
            Screen::Mismatch => tell(Icon::Warning, words.mismatch, words.see),
            Screen::Sure { doubt, selected } => self.show_doubt(doubt, *selected, words, show),
            Screen::Saved => tell(Icon::Check, words.saved, words.go_on),
            Screen::Broken => show(&View::new(words.title, message(Icon::Warning, words.broken))),
            Screen::Trouble { trouble, .. } => {
                show(&View::new(words.title, Content::Message(trouble.message(language))));
            }
            Screen::Working => {
                if let Some(work) = &self.work {
                    show_work(work, !self.passphrase.is_empty(), words, show);
                }
            }
            Screen::Words { selected } => {
                let numbers = self.phrase.as_ref().map_or(&[][..], |phrase| phrase.words());
                let row = |at: usize, show: ShowRow<'_>| show(Row::fact(numbered(at, numbers[at]).as_str(), ""));
                show_list(words.words, numbers.len(), *selected, &row, show);
            }
            Screen::Passphrase { selected } => {
                let row = |at: usize, show: ShowRow<'_>| {
                    show(match EXTRAS[at] {
                        Extra::Show => Row::of(Action::press(words.show_it)),
                        Extra::Add => Row::of(Action::press(words.add_to_it)),
                        Extra::Remove => Row::of(Action::press(words.remove_it).commits()),
                    });
                };
                show_list(words.passphrase, EXTRAS.len(), *selected, &row, show);
            }
            Screen::PassphraseText(scroll) => {
                show(&View::new(words.passphrase, Content::Page(Page { text: self.passphrase.as_str(), scroll })));
            }
            Screen::OtherLetter => show(&View::new(words.passphrase, message(Icon::Warning, words.other_letter))),
            Screen::TooLong => show(&View::new(words.passphrase, message(Icon::Warning, words.too_long))),
            Screen::Safety(scroll) => {
                show(&View::new(words.safety, Content::Page(Page { text: words.safety_text, scroll })));
            }
            Screen::Addresses { .. }
            | Screen::Address { .. }
            | Screen::CodesSaved
            | Screen::Keys { .. }
            | Screen::KeyText { .. } => {
                if let Some(wallet) = &self.wallet {
                    self.show_wallet(wallet, words, show);
                }
            }
        }
    }

    fn show_home(&self, words: &Words, show: Show<'_>) {
        let row = |at: usize, show: ShowRow<'_>| {
            let Some(entry) = self.entries().nth(at) else { return };
            let open = Action::press(words.open);
            show(match entry {
                Entry::Lack => {
                    let is_broken = self.lack == Some(Lack::Broken);
                    Row::new(if is_broken { words.damaged } else { words.no_card }, Action::press(words.see))
                }
                Entry::Coin(coin) => Row::new(coin.name(), open),
                Entry::Words => Row::new(words.words, Action::press(words.see)),
                Entry::Passphrase => {
                    let state = if self.passphrase.is_empty() { words.off } else { words.on };
                    Row::new(words.passphrase, Action::press(words.change)).detail(Detail::Text(state.into()))
                }
                Entry::Save => Row::of(Action::press(words.save)),
                Entry::New => Row::new(words.new, Action::press(words.begin)),
                Entry::Enter => Row::new(words.enter, Action::press(words.begin)),
                Entry::Delete => Row::of(Action::press(words.delete)),
                Entry::Safety => Row::new(words.safety, open),
            });
        };
        show_list(words.title, self.entries().count(), self.home, &row, show);
    }

    fn show_spell(&self, at: usize, spell: &Spell, selected: usize, words: &Words, show: Show<'_>) {
        let title = Line::from_format(format_args!("{} {}", words.word, at + 1));
        let row = |at: usize, show: ShowRow<'_>| match spell.choice(at) {
            Choice::Word(number) => show(Row::new(word(number), Action::press(words.choose))),
            Choice::Letters(letters) => {
                let more = Line::from_format(format_args!("{letters}…"));
                show(Row::new(more.as_str(), Action::press(words.choose)).detail(Detail::More));
            }
        };
        show_list(title.as_str(), spell.count(), selected, &row, show);
    }

    fn show_doubt(&self, doubt: &Doubt, selected: usize, words: &Words, show: Show<'_>) {
        let count = self.draft.as_ref().map_or(0, |draft| draft.count);
        let ends = |[first, last]: [u16; 2]| {
            let mut name = Secret::<20>::new();
            [word(first), "-", word(last)].iter().for_each(|part| _ = name.push(part));
            name
        };
        let (title, name, icon, answers) = match doubt {
            Doubt::LoseRolls { rolls, .. } => {
                let mut name = Secret::new();
                name.push(Line::from_format(format_args!("{} {}", rolls.count(), words.rolls)).as_str());
                (words.lose_rolls, name, Icon::Game, [words.go_on, words.leave])
            }
            Doubt::LoseWords => {
                let mut name = Secret::new();
                name.push(Line::from_format(format_args!("{count} {}", words.count)).as_str());
                (words.lose_words, name, Icon::Pencil, [words.go_on, words.leave])
            }
            Doubt::Leave | Doubt::Delete => {
                let numbers = self.phrase.as_ref().map_or(&[0][..], |phrase| phrase.words());
                let name = ends([numbers[0], numbers[numbers.len() - 1]]);
                let is_delete = matches!(doubt, Doubt::Delete);
                let second = if is_delete { words.delete } else { words.leave };
                let title = if is_delete { words.delete_it } else { words.forget };
                (title, name, if is_delete { Icon::Trash } else { Icon::Lock }, [words.keep, second])
            }
            Doubt::Replace(there) => {
                let name = there.map_or_else(
                    || {
                        let mut name = Secret::new();
                        name.push(words.saved_wallet);
                        name
                    },
                    ends,
                );
                (words.replace, name, Icon::Warning, [words.keep, words.do_replace])
            }
        };
        let answers = answers.map(Action::press);
        let question = Question { icon, thing: Name(name.as_str()), answers: &answers, selected };
        show(&View::new(title, Content::Question(question)));
    }

    fn show_wallet(&self, wallet: &Wallet, words: &Words, show: Show<'_>) {
        let coin = wallet.coin.name();
        match &self.screen {
            Screen::Address { at } => {
                let address = wallet.address(*at);
                let place = Line::from_format(format_args!("{}/{ADDRESSES}", at + 1));
                // For whoever does not see the picture.
                let title = Line::from_format(format_args!("{coin} {}: {}", place.as_str(), address.as_str()));
                let picture = |canvas: &mut Canvas<'_>| {
                    if let Some(code) = &self.code {
                        draw::address(code, place.as_str(), address.as_str(), canvas);
                    }
                };
                show(&View::new(title.as_str(), Content::Drawing(&picture)));
            }
            Screen::CodesSaved => {
                let content = message(Icon::Check, words.codes_saved);
                show(&View::new(coin, content));
            }
            Screen::Keys { selected } => {
                let row = |at: usize, show: ShowRow<'_>| {
                    let row = Row::new(key_name(at, words), Action::press(words.see));
                    show(match key_at(at) {
                        Some(key) => row.detail(Detail::Text(wallet.coin.beginning(key).into())),
                        None => row,
                    });
                };
                show_list(words.keys, KEY_ROWS, *selected, &row, show);
            }
            Screen::KeyText { selected, scroll } => {
                let name = key_name(*selected, words);
                match key_at(*selected) {
                    None => {
                        let mut seed = Secret::<128>::new();
                        for digit in wallet.seed.iter().flat_map(|byte| [byte >> 4, byte & 0xf]) {
                            let digit = char::from_digit(u32::from(digit), 16).unwrap_or('0');
                            seed.push(digit.encode_utf8(&mut [0; 4]));
                        }
                        show(&View::new(name, Content::Page(Page { text: seed.as_str(), scroll })));
                    }
                    Some(key) => {
                        let (path, text) = (wallet.path(key), wallet.key(key));
                        let kind = if key.is_private() { words.private_key } else { words.public_key };
                        let facts = [Fact::new(words.path, path.as_str()), Fact::new(kind, text.as_str())];
                        show(&View::new(name, Content::Details(Details { facts: &facts, scroll })));
                    }
                }
            }
            Screen::Addresses { selected } => {
                let row = |at: usize, show: ShowRow<'_>| match at {
                    CODES => show(Row::of(Action::press(words.save_codes))),
                    KEYS => show(Row::new(words.keys, Action::press(words.open))),
                    _ => {
                        let address = wallet.address(at);
                        let address = address.as_str();
                        let (start, rest) = address.split_at(if address.starts_with("0x") { 6 } else { 4 });
                        let (_, end) = rest.split_at(rest.len() - 4);
                        let short = Line::from_format(format_args!("{start}…{end}"));
                        show(Row::new(short.as_str(), Action::press(words.open)));
                    }
                };
                show_list(coin, KEYS + 1, *selected, &row, show);
            }
            _ => {}
        }
    }
}

/// The one in a row. None is the seed, which is over them.
fn key_at(at: usize) -> Option<Key> {
    Key::ALL.get(at.checked_sub(1)?).copied()
}

fn key_name(at: usize, words: &Words) -> &'static str {
    match key_at(at) {
        None => words.seed,
        Some(Key::RootPrivate) => words.root,
        Some(Key::AccountPrivate | Key::AccountPublic) => words.account,
        Some(Key::BranchPrivate | Key::BranchPublic) => words.branch,
    }
}

fn show_draft(draft: &Draft, selected: usize, words: &Words, show: Show<'_>) {
    let after = draft.after();
    let row = |at: usize, show: ShowRow<'_>| match at.checked_sub(draft.count) {
        None => {
            let text = numbered(at, draft.words[at]);
            show(match draft.is_new {
                true => Row::fact(text.as_str(), ""),
                false => Row::new(text.as_str(), Action::press(words.change)),
            });
        }
        Some(place) => show(match after[place] {
            After::Next => {
                let name = Line::from_format(format_args!("{} {}", words.word, at + 1));
                return show(Row::new(name.as_str(), Action::press(words.go_on)));
            }
            After::Save => Row::of(Action::press(words.save)),
            After::Use => Row::new(words.do_not_save, Action::press(words.go_on)),
        }),
    };
    let title = if draft.is_new { words.write_down } else { words.check };
    show_list(title, draft.count + after.len(), selected, &row, show);
}

fn show_work(work: &Work, has_passphrase: bool, words: &Words, show: Show<'_>) {
    let body = if has_passphrase { words.with_passphrase } else { words.without_passphrase };
    let progress = Some(Progress::Known(work.percent()));
    let message = Message { picture: Picture::Icon(Icon::Key), heading: words.working, body, progress };
    show(&View::new(work.coin().name(), Content::Message(message)));
}
