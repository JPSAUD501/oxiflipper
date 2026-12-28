// SPDX-License-Identifier: GPL-3.0-only

//! What our apps to watch share: a picture that goes on by itself, its options under OK, and what to say when the card
//! did not take them. The picture is a [`Scenery`], and [`Watch`] makes an app of it.

#![no_std]
#![forbid(unsafe_code)]

mod amount;

use oxiflipper_design::{
    Action, Align, Area, Canvas, Content, Detail, Drawing, Ink, Key, LINE, Line, List, Row, Touch, Turn, View, step,
};
use oxiflipper_kit::{
    About, App, Both, Change, Files, Language, Mark, Random, Rights, Scene, Trouble, With, draw_key, key_width,
};

pub use amount::{Amount, Turned};

/// A picture that goes on by itself. Time only comes in steps.
pub trait Scenery: Sized {
    const ABOUT: About;
    const RIGHTS: Rights = Rights::NONE;
    const ICON: Drawing<'static>;
    /// Over its options. A name that is long is shorter there.
    const TITLE: Both<&'static str> = Self::ABOUT.name;
    const SCENES: &'static [Scene];
    /// Milliseconds from one step to the next.
    const PACE: u32;
    /// What a person can change in it, in the order of the list.
    type Choice: Copy + 'static;
    const CHOICES: &'static [Self::Choice];
    /// Something to do with the picture beside its options: "New planets".
    const OTHER: Option<Both<&'static str>> = None;

    /// Before it opens. See [`App::CLOSED`].
    const CLOSED: Self;

    /// Takes the options from the card, or the first ones when it has none.
    fn open(&mut self, with: &mut With<'_>);
    fn name(choice: Self::Choice) -> Both<&'static str>;
    fn setting(&self, choice: Self::Choice) -> Setting;
    fn change(&mut self, choice: Self::Choice, turned: Turned, random: &mut Random);
    /// All of the options are as in the beginning again.
    fn reset(&mut self, random: &mut Random);
    /// Does [`Scenery::OTHER`].
    fn other(&mut self, _random: &mut Random) {}
    fn save(&self, files: &mut dyn Files) -> Result<(), Trouble>;
    fn step(&mut self, turn: Turn, random: &mut Random);
    fn draw(&self, canvas: &mut Canvas<'_>);
}

/// What an option is now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Setting {
    Switch(bool),
    Number(u16),
    Seconds(u16),
    /// Of a second.
    Tenths(u16),
}

impl Setting {
    fn detail<'a>(self, language: Language, text: &'a mut Line) -> Detail<'a> {
        *text = match self {
            Self::Switch(is_on) => return Detail::Switch(is_on),
            Self::Number(number) => Line::from_format(format_args!("{number}")),
            Self::Seconds(seconds) => Line::from_format(format_args!("{seconds} s")),
            Self::Tenths(tenths) => {
                let point = Both { english: ".", portuguese: "," }.of(language);
                Line::from_format(format_args!("{}{point}{} s", tenths / 10, tenths % 10))
            }
        };
        Detail::Choice(text.as_str().into())
    }
}

pub struct Watch<S> {
    scenery: S,
    screen: Screen,
    /// When the last step was due.
    stepped: u32,
    /// The card does not have the options as they are.
    is_changed: bool,
}

enum Screen {
    Watching {
        /// Until when the picture says what OK does.
        hint: Option<u32>,
    },
    Choosing {
        selected: usize,
    },
    /// The options are not on the card.
    Problem(Trouble),
}

#[derive(Clone, Copy)]
enum Entry<C> {
    Choice(C),
    Other(Both<&'static str>),
    Reset,
}

struct Words {
    hint: &'static str,
    change: &'static str,
    reset: &'static str,
}

const WORDS: Both<Words> = Both {
    english: Words { hint: "Options", change: "Change", reset: "Reset" },
    portuguese: Words { hint: "Opções", change: "Mudar", reset: "Padrões" },
};

/// For how long the picture says what OK does, in milliseconds.
const HINT: u32 = 3_000;
/// How late a step can be and still be made up for, in milliseconds.
const MADE_UP: u32 = 200;

impl<S: Scenery> Watch<S> {
    pub const fn scenery(&self) -> &S {
        &self.scenery
    }

    fn entries() -> impl Iterator<Item = Entry<S::Choice>> {
        let choices = S::CHOICES.iter().map(|choice| Entry::Choice(*choice));
        choices.chain(S::OTHER.map(Entry::Other)).chain([Entry::Reset])
    }

    /// Back to the picture, which goes on from where it was.
    const fn watch(&mut self, now: u32) {
        (self.screen, self.stepped) = (Screen::Watching { hint: None }, now);
    }

    fn save(&mut self, files: &mut dyn Files) -> Result<(), Trouble> {
        if self.is_changed {
            self.scenery.save(files)?;
            self.is_changed = false;
        }
        Ok(())
    }

    fn choose(&mut self, selected: usize, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let turned = Turned::new(touch, is_ok);
        match (Self::entries().nth(selected), turned) {
            (Some(Entry::Choice(choice)), Some(turned)) => {
                self.scenery.change(choice, turned, with.random);
                self.is_changed = true;
                Change::Moved
            }
            (Some(Entry::Other(_)), Some(Turned::Next)) => {
                self.scenery.other(with.random);
                self.close(with)
            }
            (Some(Entry::Reset), Some(Turned::Next)) => {
                self.scenery.reset(with.random);
                self.is_changed = true;
                Change::Moved
            }
            _ => {
                self.screen = Screen::Choosing { selected: step(selected, Self::entries().count(), touch) };
                Change::Moved
            }
        }
    }

    /// Leaves the options.
    fn close(&mut self, with: &mut With<'_>) -> Change {
        match self.save(with.files) {
            Ok(()) => {
                self.watch(with.now);
                Change::Returned
            }
            Err(trouble) => {
                self.screen = Screen::Problem(trouble);
                Change::Opened
            }
        }
    }
}

impl<S: Scenery> App for Watch<S> {
    const ABOUT: About = S::ABOUT;
    const RIGHTS: Rights = S::RIGHTS;
    const ICON: Option<Drawing<'static>> = Some(S::ICON);
    const SCENES: &'static [Scene] = S::SCENES;

    const CLOSED: Option<Self> =
        Some(Self { scenery: S::CLOSED, screen: Screen::Watching { hint: None }, stepped: 0, is_changed: false });

    fn begin(&mut self, _file: Option<&str>, with: &mut With<'_>) {
        self.scenery.open(with);
        self.screen = Screen::Watching { hint: Some(with.now.wrapping_add(HINT)) };
        self.stepped = with.now;
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let name = *S::TITLE.of(language);
        match self.screen {
            Screen::Watching { hint } => {
                let picture = |canvas: &mut Canvas<'_>| {
                    self.scenery.draw(canvas);
                    if hint.is_some() {
                        draw_hint(words.hint, canvas);
                    }
                };
                show(&View::new(name, Content::Drawing(&picture)));
            }
            Screen::Choosing { selected } => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let Some(entry) = Self::entries().nth(at) else { return };
                    match entry {
                        Entry::Choice(choice) => {
                            let row = Row::new(*S::name(choice).of(language), Action::press(words.change));
                            let mut text = Line::default();
                            show(row.detail(self.scenery.setting(choice).detail(language, &mut text)));
                        }
                        Entry::Other(name) => show(Row::of(Action::press(name.of(language)))),
                        Entry::Reset => show(Row::of(Action::press(words.reset).commits())),
                    }
                };
                let list = List { count: Self::entries().count(), selected, row: &row, empty: None };
                show(&View::new(name, Content::List(list)));
            }
            Screen::Problem(trouble) => show(&View::new(name, Content::Message(trouble.message(language)))),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        match self.screen {
            Screen::Watching { .. } => match touch {
                Touch::Press(Key::Ok) => {
                    self.screen = Screen::Choosing { selected: 0 };
                    Change::Opened
                }
                Touch::Press(_) => {
                    self.screen = Screen::Watching { hint: Some(with.now.wrapping_add(HINT)) };
                    Change::Moved
                }
                Touch::Hold(_) | Touch::Repeat(_) | Touch::Release(_) | Touch::Letter(_) => Change::Stay,
            },
            Screen::Choosing { selected } => self.choose(selected, touch, is_ok, with),
            Screen::Problem(_) => Change::Stay,
        }
    }

    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        match self.screen {
            Screen::Watching { .. } => None,
            Screen::Choosing { .. } => Some(self.close(with)),
            Screen::Problem(_) => {
                self.watch(with.now);
                Some(Change::Returned)
            }
        }
    }

    fn wakes(&self) -> Option<u32> {
        matches!(self.screen, Screen::Watching { .. }).then(|| self.stepped.wrapping_add(S::PACE))
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        let Screen::Watching { hint } = &mut self.screen else { return Change::Stay };
        if hint.is_some_and(|until| with.now.wrapping_sub(until) < u32::MAX / 2) {
            *hint = None;
        }
        let due = self.stepped.wrapping_add(S::PACE);
        self.stepped = if with.now.wrapping_sub(due) < MADE_UP { due } else { with.now };
        self.scenery.step(with.turn, with.random);
        Change::Progress
    }

    fn pause(&mut self, with: &mut With<'_>) {
        // It is tried again as the app closes, and there is nobody to tell now.
        let _ = self.save(with.files);
    }

    fn leave(&mut self, with: &mut With<'_>) {
        let _ = self.save(with.files);
    }
}

/// What OK does, at the bottom and over the picture.
fn draw_hint(text: &str, canvas: &mut Canvas<'_>) {
    let key = (Mark::Ok, text);
    let (width, height) = (key_width(key) + 8, LINE + 3);
    let place = Area::new((canvas.width() - width) / 2, canvas.height() - height - 1, width, height);
    canvas.fill(place.inset(-1, -1), Ink::Clear);
    canvas.outline(place);
    draw_key(canvas, key, place.x + 4, place.y + 2, Align::Left);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_key_goes_far_and_stops_at_the_end() {
        let mut amount = Amount::new(97, 1, 100);
        amount.turn(Turned::FarUp);
        assert_eq!(amount.get(), 100);
        amount.turn(Turned::Next);
        assert_eq!(amount.get(), 1);
        amount.turn(Turned::FarDown);
        assert_eq!(amount.get(), 1);
    }
}
