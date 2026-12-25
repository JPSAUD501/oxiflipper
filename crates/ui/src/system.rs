// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{
    Action, Canvas, Content, Detail, Key, List, Message, Picture, Row, Touch, View, brand::MARK, step,
};

use crate::{App, Change, Language, Nature, Settings};

#[derive(Clone, Copy)]
enum Screen {
    Home,
    Menu { selected: Entry },
    Language { selected: Language },
    About,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    Language,
    Grip,
    About,
}

impl Entry {
    const ALL: [Self; 3] = [Self::Language, Self::Grip, Self::About];
}

/// The screens there are so far, and where the person is in them.
pub struct System {
    screen: Screen,
}

impl System {
    pub const fn new() -> Self {
        Self { screen: Screen::Home }
    }

    fn back(&mut self) -> Change {
        self.screen = match self.screen {
            Screen::Home | Screen::Menu { .. } => Screen::Home,
            Screen::Language { .. } => Screen::Menu { selected: Entry::Language },
            Screen::About => Screen::Menu { selected: Entry::About },
        };
        Change::Returned
    }
}

impl Default for System {
    fn default() -> Self {
        Self::new()
    }
}

impl App for System {
    fn nature(&self) -> Nature {
        Nature::STILL
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, settings: &mut Settings, _: u32) -> Change {
        let next = match self.screen {
            Screen::Home if is_ok => Screen::Menu { selected: Entry::Language },
            Screen::Menu { selected } if is_ok => match selected {
                Entry::Language => Screen::Language { selected: settings.language },
                Entry::Grip => {
                    settings.turn_with(Key::Ok);
                    return Change::Moved;
                }
                Entry::About => Screen::About,
            },
            Screen::Language { selected } if is_ok => {
                settings.language = selected;
                return self.back();
            }
            _ if touch == Touch::Press(Key::Back) => return self.back(),
            Screen::Menu { selected } => {
                // Only as the key goes down. One that stays down would turn the picture round and round.
                if let (Entry::Grip, Touch::Press(key @ (Key::Left | Key::Right))) = (selected, touch) {
                    settings.turn_with(key);
                    return Change::Moved;
                }
                self.screen = Screen::Menu { selected: step_in(&Entry::ALL, selected, touch) };
                return Change::Moved;
            }
            Screen::Language { selected } => {
                self.screen = Screen::Language { selected: step_in(&Language::ALL, selected, touch) };
                return Change::Moved;
            }
            Screen::Home | Screen::About => return Change::Stay,
        };
        self.screen = next;
        Change::Opened
    }

    /// No screen here ends by itself.
    fn end(&mut self) -> Change {
        Change::Stay
    }

    /// No screen here does any work.
    fn stop(&mut self) -> Change {
        Change::Stay
    }

    fn home(&mut self) {
        self.screen = Screen::Home;
    }

    fn draw(&self, canvas: &mut Canvas<'_>, settings: &Settings) {
        let text = settings.language.text();
        match self.screen {
            // Until there are favorites to open on, home is the name of the firmware and the way to the menu.
            Screen::Home => {
                let picture = Picture::Large(&MARK);
                let message = Message { picture, heading: "Oxiflipper", body: text.tagline, progress: None };
                View { action: Some(Action::press(text.menu)), ..View::new("", Content::Message(message)) }
                    .draw(canvas);
            }
            Screen::Menu { selected } => {
                let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let open = Action::press(text.open);
                    show(match Entry::ALL[index] {
                        Entry::Language => Row::new(text.language, open).detail(Detail::More),
                        Entry::Grip => Row::new(text.grip, Action::press(text.change))
                            .detail(Detail::Choice(text.turn(settings.turn).into())),
                        Entry::About => Row::new(text.about, open).detail(Detail::More),
                    });
                };
                let selected = position(&Entry::ALL, selected);
                let list = List { count: Entry::ALL.len(), selected, row: &row, empty: None };
                View::new(text.menu, Content::List(list)).draw(canvas);
            }
            Screen::Language { selected } => {
                let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let language = Language::ALL[index];
                    let row = Row::new(language.name(), Action::press(text.use_it));
                    show(row.detail(Detail::Chosen(language == settings.language)));
                };
                let selected = position(&Language::ALL, selected);
                let list = List { count: Language::ALL.len(), selected, row: &row, empty: None };
                View::new(text.language, Content::List(list)).draw(canvas);
            }
            Screen::About => {
                let message = Message {
                    picture: Picture::Large(&MARK),
                    heading: text.version,
                    body: text.about_body,
                    progress: None,
                };
                View::new(text.about, Content::Message(message)).draw(canvas);
            }
        }
    }
}

fn position<T: PartialEq>(items: &[T], item: T) -> usize {
    items.iter().position(|other| *other == item).unwrap_or(0)
}

fn step_in<T: Copy + PartialEq>(items: &[T], from: T, touch: Touch) -> T {
    items[step(position(items, from), items.len(), touch)]
}
