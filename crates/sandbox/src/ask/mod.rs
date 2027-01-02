// SPDX-License-Identifier: GPL-3.0-only

//! What the person answers for an app: a text, a number, a day, a file. The app never sees the keys that they press there.

use core::fmt::Write as _;

use oxiflipper_calls::Answer as Heard;
use oxiflipper_calls::Wish;
use oxiflipper_design::{
    Action, Alphabet, Commands, Content, Detail, Dial, Dialing, Icon, Key, Keyboard, LONGEST, Line, List, Message,
    Name, Picture, Row, Text, Touch, Turn, Typing, View, within,
};
use oxiflipper_kit::{Answer, Bytes, Clock, Language, When, name_of};
use oxiflipper_ui::{Change, Shown};

mod folder;
mod naming;
mod words;

use folder::{Chose, Found, Item};
pub use folder::{Drawer, Folder};
use naming::{Checked, Naming, Refused};
use words::{WORDS, Words};

/// A question that is on the screen, in the place of the app.
pub(crate) struct Asking {
    title: Text<96>,
    way: Way,
    /// The person answered, and the app did not hear it yet.
    pub given: Option<Given>,
    /// Why the app does not take what is there, until the next key.
    refusal: Option<Text<96>>,
}

#[expect(clippy::large_enum_variant, reason = "there is one of it, and no heap")]
enum Way {
    Keyboard {
        keyboard: Keyboard,
        kind: Kind,
    },
    Dial {
        dial: Dial,
        least: i32,
        most: i32,
        unit: Text<16>,
    },
    When(When),
    /// The files are in the [`Folder`] of a [`Drawer`].
    Files {
        empty: Text<160>,
    },
}

/// What a text is for.
#[expect(clippy::large_enum_variant, reason = "there is one of it, and no heap")]
pub(crate) enum Kind {
    Text,
    Secret,
    Hex,
    Name(Naming),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Given {
    Nothing,
    /// It is in the keyboard.
    Typed,
    Number(i32),
    Date([u16; 3]),
    Time([u8; 2]),
    /// It is the one that is selected.
    File,
    Several,
}

impl Asking {
    /// None is for what is no question to the person.
    pub fn new(wish: Wish<'_>, drawer: &dyn Drawer, clock: &Clock) -> Option<Self> {
        let files = |empty: &str, top: &str, ends: &[&str], at: Option<&str>, most: u16| {
            if let Some(mut folder) = drawer.open() {
                folder.open(top, ends, at, most.into());
            }
            Way::Files { empty: Text::of(empty) }
        };
        let keyboard = |alphabet, longest: u16, text: &str, kind| {
            let new = Keyboard::new(alphabet, longest.into());
            // One that is too long to be changed here is typed again.
            Way::Keyboard { keyboard: new.clone().with_text(text).unwrap_or(new), kind }
        };
        let (title, way) = match wish {
            Wish::Text { title, longest, text } => (title, keyboard(Alphabet::Name, longest, text, Kind::Text)),
            Wish::Exact { title, longest, text } => (title, keyboard(Alphabet::Exact, longest, text, Kind::Text)),
            Wish::Secret { title, longest } => (title, keyboard(Alphabet::Password, longest, "", Kind::Secret)),
            Wish::Name { title, ends, name, own } => {
                let kind = Kind::Name(Naming::new(ends, own));
                (title, keyboard(Alphabet::Name, LONGEST as u16, name, kind))
            }
            Wish::Hex { title, least, most, bytes } => {
                let mut digits = Line::EMPTY;
                bytes.iter().for_each(|byte| _ = write!(digits, "{byte:02X}"));
                let new = hex(least.into(), most.into());
                (
                    title,
                    Way::Keyboard { keyboard: new.clone().with_text(digits.as_str()).unwrap_or(new), kind: Kind::Hex },
                )
            }
            Wish::Number { title, least, most, number, unit } => {
                let dial = dial(number.clamp(least, most), least, most);
                (title, Way::Dial { dial, least, most, unit: Text::of(unit) })
            }
            Wish::File { title, ends, empty } => {
                let ends = [ends];
                (title, files(empty, "", if ends == [""] { &[] } else { &ends }, None, 0))
            }
            Wish::Browse { title, ends, empty, top, at } => (title, files(empty, top, ends.as_slice(), at, 0)),
            Wish::Several { title, ends, empty, top, most } => {
                (title, files(empty, top, ends.as_slice(), None, most.into()))
            }
            Wish::Optional { title, longest, text } => {
                let new = Keyboard::new(Alphabet::Name, longest.into()).or_nothing();
                (title, Way::Keyboard { keyboard: new.clone().with_text(text).unwrap_or(new), kind: Kind::Text })
            }
            Wish::Date { title, date } => (title, Way::When(When::date(date, clock.order))),
            Wish::Time { title, time } => (title, Way::When(When::time(time, clock))),
            Wish::Type { .. } => return None,
        };
        Some(Self { title: Text::of(title), way, given: None, refusal: None })
    }

    pub fn has_files(&self) -> bool {
        matches!(self.way, Way::Files { .. })
    }

    /// What was typed, or nothing.
    pub fn text(&self) -> &str {
        if let Way::Keyboard { keyboard, .. } = &self.way { keyboard.text() } else { "" }
    }

    /// The same as the app hears of it. The caller has the text, and a place for what it is in bytes.
    pub fn answer<'t>(&self, text: &'t str, bytes: &'t mut Bytes) -> Heard<'t> {
        match &self.way {
            Way::Keyboard { kind: Kind::Secret, .. } => Heard::Secret(text),
            Way::Keyboard { kind: Kind::Name(_), .. } => Heard::Name(text.trim()),
            Way::Keyboard { kind: Kind::Hex, .. } => {
                *bytes = bytes_of(text);
                Heard::Hex(bytes.as_slice())
            }
            _ => Heard::Text(text),
        }
    }

    /// The app said that this will not do. False is that there is nothing to correct, and then the question is over: the
    /// person went back, or chose a file.
    pub fn refuse(&mut self, why: &str) -> bool {
        if matches!(self.given, None | Some(Given::Nothing | Given::File | Given::Several)) {
            return false;
        }
        (self.given, self.refusal) = (None, Some(Text::of(why)));
        match &mut self.way {
            Way::Keyboard { keyboard, kind } => {
                keyboard.refuse();
                if let Kind::Name(naming) = kind {
                    naming.is_asked = false;
                }
            }
            Way::Dial { .. } | Way::When(_) | Way::Files { .. } => {}
        }
        true
    }

    fn naming(&mut self) -> Option<(&mut Keyboard, &mut Naming)> {
        match &mut self.way {
            Way::Keyboard { keyboard, kind: Kind::Name(naming) } if naming.is_asked => Some((keyboard, naming)),
            _ => None,
        }
    }

    /// The card has to say whether a name is free.
    pub fn has_name(&mut self) -> bool {
        self.naming().is_some()
    }

    /// Goes on with that, once the card said whether the last file that this gave `was_there`. It gives the next one to ask
    /// for. None is that there is none, and then the second is whether the person has to read something.
    pub fn check_name(&mut self, was_there: Option<bool>) -> (Option<Line>, bool) {
        let Some((keyboard, naming)) = self.naming() else { return (None, false) };
        if was_there == Some(true) {
            naming.is_taken();
        }
        match naming.check(keyboard.text(), was_there == Some(false)) {
            Checked::Asks(file) => return (Some(file), false),
            Checked::Other(name, why) => {
                naming.offer(keyboard, name.as_str(), why);
                return (None, true);
            }
            Checked::Free => {}
        }
        self.given = Some(Given::Typed);
        (None, false)
    }

    /// The person goes back while the card is asked for the name, so nobody needs it any more.
    pub fn leave(&mut self) {
        if let Some((_, naming)) = self.naming() {
            naming.is_asked = false;
            self.given.get_or_insert(Given::Nothing);
        }
    }

    /// Nothing changes while the app or the card has to say something about what is there.
    pub fn is_waiting(&self) -> bool {
        self.given.is_some() || matches!(&self.way, Way::Keyboard { kind: Kind::Name(naming), .. } if naming.is_asked)
    }

    pub fn touch(&mut self, drawer: &dyn Drawer, touch: Touch, is_ok: bool, turn: Turn, now: u32) -> Change {
        let is_back = touch == Touch::Press(Key::Back);
        if !matches!(touch, Touch::Release(_)) {
            self.refusal = None;
        }
        match &mut self.way {
            Way::Keyboard { keyboard, kind } => match (keyboard.touch(touch, is_ok, turn, now), kind) {
                (Typing::Going, _) => return Change::Moved,
                (Typing::Left, _) => self.given = Some(Given::Nothing),
                (Typing::Saved, Kind::Name(naming)) => naming.ask(),
                (Typing::Saved, _) => self.given = Some(Given::Typed),
            },
            Way::Dial { dial, .. } => match (touch, i32::try_from(number_of(dial))) {
                _ if is_back => self.given = Some(Given::Nothing),
                (_, Ok(number)) if is_ok => self.given = Some(Given::Number(number)),
                (Touch::Press(key) | Touch::Repeat(key), _) => {
                    dial.press(key);
                    return Change::Moved;
                }
                _ => {}
            },
            Way::When(when) => match (touch, when.answer()) {
                _ if is_back => self.given = Some(Given::Nothing),
                (_, Some(Answer::Date(date))) if is_ok => self.given = Some(Given::Date(date)),
                (_, Some(Answer::Time(time))) if is_ok => self.given = Some(Given::Time(time)),
                (Touch::Press(key) | Touch::Repeat(key), _) => {
                    when.press(key);
                    return Change::Moved;
                }
                _ => {}
            },
            Way::Files { .. } => match drawer.inside().map(|mut folder| folder.touch(touch, is_ok, is_back)) {
                // There was no memory for it, and all that is left to do is to go back.
                None if is_back => self.given = Some(Given::Nothing),
                None => {}
                Some(chose) => match chose {
                    Chose::Nothing => {}
                    Chose::Moved => return Change::Moved,
                    Chose::Opened => return Change::Opened,
                    Chose::Returned => return Change::Returned,
                    Chose::Left => self.given = Some(Given::Nothing),
                    Chose::File => self.given = Some(Given::File),
                    Chose::HandOver => self.given = Some(Given::Several),
                },
            },
        }
        Change::Stay
    }

    pub fn show(&self, drawer: &dyn Drawer, to: &mut Shown<'_>, language: Language) {
        let words = WORDS.of(language);
        let title = self.title.as_str();
        let refusal = self.refusal.as_ref().map(Text::as_str);
        match &self.way {
            Way::Keyboard { keyboard, kind } => {
                let taken = match kind {
                    _ if refusal.is_some() => refusal.unwrap_or_default(),
                    Kind::Name(Naming { why: Refused::BadName, .. }) => words.bad_name,
                    _ => words.taken,
                };
                let Words { save, space, erase, all, .. } = *words;
                let words = Commands { save, space, erase, all, taken };
                to.view("keyboard", &View::new(title, Content::Keyboard { keyboard, words }));
            }
            Way::Dial { dial, least, most, unit } => {
                let is_in = (i64::from(*least)..=i64::from(*most)).contains(&number_of(dial));
                let limits = match language {
                    Language::English => Line::from_format(format_args!("From {least} to {most}")),
                    Language::Portuguese => Line::from_format(format_args!("De {least} a {most}")),
                };
                let note = if is_in { refusal.unwrap_or_default() } else { limits.as_str() };
                let content = Content::Dial(Dialing { dial, unit: unit.as_str(), note });
                let action = note.is_empty().then_some(Action::press(words.save));
                to.view("number", &View { action, ..View::new(title, content) });
            }
            Way::When(when) => {
                let missing = if when.is_date() { words.no_day } else { words.no_time };
                let note = if when.answer().is_some() { refusal.unwrap_or_default() } else { missing };
                let content = Content::Dial(Dialing { dial: when.dial(), unit: "", note });
                let action = note.is_empty().then_some(Action::press(words.save));
                to.view("when", &View { action, ..View::new(title, content) });
            }
            Way::Files { empty } => match drawer.inside() {
                Some(folder) => show_files(&folder, title, empty.as_str(), to, language),
                None => {
                    let Words { no_room, no_room_body, .. } = *words;
                    let picture = Picture::Icon(Icon::Warning);
                    let message = Message { picture, heading: no_room, body: no_room_body, progress: None };
                    to.view("files", &View::new(title, Content::Message(message)));
                }
            },
        }
    }
}

impl Drop for Asking {
    /// However it ends, nothing of a secret stays here.
    fn drop(&mut self) {
        if let Way::Keyboard { keyboard, kind: Kind::Secret } = &mut self.way {
            keyboard.wipe();
        }
    }
}

fn show_files(folder: &Folder, title: &str, empty: &str, to: &mut Shown<'_>, language: Language) {
    let words = WORDS.of(language);
    let picks = &folder.picks;
    let has_several = picks.most > 0;
    let hand_over = Text::<32>::from_format(format_args!("{} {}", words.hand_over, picks.count));
    let too_long = Text::<8>::from_format(format_args!("{}", folder.too_long()));
    let files = folder.rows() - usize::from(folder.too_long() > 0);
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
        let Some(place) = at.checked_sub(folder.first_rows()) else {
            let is_none = picks.count == 0;
            return show(if is_none {
                Row::fact(hand_over.as_str(), "")
            } else {
                Row::of(Action::press(hand_over.as_str()))
            });
        };
        let Some(item) = folder.item(place) else {
            let is_last = at == files;
            return show(if is_last { Row::fact(words.not_shown, too_long.as_str()) } else { Row::fact("", "") });
        };
        let Item { name, is_folder } = item;
        // With several endings the name alone does not say which file it is.
        let end = if *is_folder { "" } else { folder.end() };
        let row = Row::new(Name(name_of(name.as_str(), end)), Action::press(words.open));
        if *is_folder {
            return show(row.icon(Icon::Folder));
        }
        if !has_several {
            return show(row);
        }
        let path = folder.path_of(item);
        let is_picked = picks.place(path.as_str()).is_some();
        let does = Action::press(if is_picked { words.leave_out } else { words.choose });
        let mut row = row.detail(Detail::Chosen(is_picked));
        row.action = (is_picked || picks.has_room(path.as_str())).then_some(does);
        show(row);
    };
    let content = match folder.found() {
        Found::Nothing => Content::Loading(words.reading),
        Found::Trouble(trouble) => Content::Message(trouble.message(language)),
        Found::Files => {
            let empty = Message { picture: Picture::Dolphin, heading: words.nothing, body: empty, progress: None };
            let count = folder.rows();
            Content::List(List { count, selected: within(folder.row(), count), row: &row, empty: Some(empty) })
        }
    };
    match folder.inner() {
        Some(name) => to.view("files", &View::new(Name(name), content)),
        None => to.view("files", &View::new(title, content)),
    }
}

/// A keyboard for this many bytes.
fn hex(least: usize, most: usize) -> Keyboard {
    const DIGITS: [usize; Bytes::MOST] = {
        let mut digits = [0; Bytes::MOST];
        let mut at = 0;
        while at < digits.len() {
            digits[at] = 2 * (at + 1);
            at += 1;
        }
        digits
    };
    static LENGTHS: [usize; Bytes::MOST] = DIGITS;
    // A wish with other limits did not cross.
    let lengths = least.checked_sub(1).and_then(|first| LENGTHS.get(first..most)).unwrap_or(&LENGTHS);
    Keyboard::new(Alphabet::Hex, 2 * most).with_lengths(lengths)
}

fn bytes_of(text: &str) -> Bytes {
    let mut bytes = [0; Bytes::MOST];
    let digits = text.chars().filter_map(|digit| digit.to_digit(16));
    let count = digits.enumerate().map(|(at, digit)| {
        if let Some(byte) = bytes.get_mut(at / 2) {
            *byte = *byte << 4 | digit as u8;
        }
    });
    let count = count.count() / 2;
    // The keyboard takes no more than fit.
    Bytes::new(&bytes[..count.min(Bytes::MOST)]).unwrap_or_default()
}

/// The digits of the largest numbers can also be of one that is too large.
fn number_of(dial: &Dial) -> i64 {
    dial.text().parse().unwrap_or(i64::MAX)
}

fn dial(number: i32, least: i32, most: i32) -> Dial {
    let digits = least.unsigned_abs().max(most.unsigned_abs()).checked_ilog10().unwrap_or(0) as usize + 1;
    let sign = match (least < 0, number < 0) {
        (false, _) => "",
        (true, false) => "+",
        (true, true) => "-",
    };
    Dial::new(Text::<16>::from_format(format_args!("{sign}{:0digits$}", number.unsigned_abs())).as_str())
}
