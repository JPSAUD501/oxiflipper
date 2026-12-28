// SPDX-License-Identifier: GPL-3.0-only

//! The part with the lists of tools: the numbers of a card are typed in or changed, and a card that nobody knows is
//! recorded and sent. A card that is typed goes on in the first part.

use oxiflipper_design::{Dial, Line, Text, Touch, Typing, leap, step};
use oxiflipper_protocol::oxi::{JobFound, ProblemCode, Request};
use oxiflipper_rfid::Card as Badge;
use oxiflipper_tags::{Chosen, Doors, Menu, Menus};
use oxiflipper_ui::{Around, At, Both, Change, Choice, Ending, Route, Shown, Sight, Spot, Step, To, Told};

use crate::{
    Done, Found, Half, InHand, Kind, Options, Recording, Rfid, Stem, Ways, Work, bytes_of,
    card::{numbers, with_number, wrong},
    rest::Does,
    screen::{Hand, Place, Screen, Then},
    typed_in_hex,
};

mod asked;
mod view;

pub(crate) struct Tools;

/// What a row of the menu of a recording does that only it has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Plays {
    Send(Half),
    WhichCard,
}

impl Does for Tools {
    fn open(&self, area: &mut Rfid, to: To<'_>, around: &mut Around<'_, '_, Options>) -> Option<()> {
        let At { entry, row, .. } = match to {
            To::File(path) => {
                area.begin_file(Line::whole(path)?, Screen::Opening { then: Then::Open });
                return Some(());
            }
            To::Screen(at) => at,
            // A recording has more than one thing to send, so none is meant.
            To::Use(_) | To::Errand(_) => return None,
        };
        let row = row.unwrap_or(0);
        area.enter(match entry {
            "tools" => Place::Doors(Doors::Tools, row),
            "new" => Place::Doors(Doors::New, row),
            "unlock.list" => Place::Doors(Doors::Unlock, row),
            "add.type" => Place::types(around.options.kind),
            "recordings" => Place::Recordings(row),
            _ => return None,
        });
        Some(())
    }

    fn asked(&self, area: &mut Rfid, request: &Request<'_>) -> Result<(), ProblemCode> {
        area.ask_tools(request)
    }

    fn show(&self, area: &Rfid, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        view::show(area, to, sight);
    }

    fn touch(&self, area: &mut Rfid, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        area.touch_tools(touch, is_ok, around)
    }

    fn is_typing(&self, area: &Rfid) -> bool {
        match area.screen {
            Screen::Dial { .. } | Screen::Bytes { .. } => true,
            Screen::Numbers { .. } => area.draft.is_some_and(|draft| {
                let before = area.hand.card().map(|hand| hand.card).or_else(|| Kind(draft.protocol()).blank());
                before != Some(draft)
            }),
            _ => false,
        }
    }

    fn work(&self, area: &Rfid) -> Option<Work> {
        area.work_tools()
    }

    fn heard(&self, area: &mut Rfid, work: &Work, told: Told<Found>) -> Step {
        area.heard_tools(work, told)
    }

    fn gives<'a>(&self, area: &'a Rfid) -> JobFound<'a> {
        area.gives_tools()
    }
}

impl Rfid {
    /// What is typed is a type of card, whose numbers come next.
    fn begin_new(&mut self, kind: Kind) -> Step {
        self.draft = kind.blank();
        self.hand = Hand::Nothing;
        self.go(Place::Numbers(0))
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

    fn touch_place(&mut self, place: Place, around: &mut Around<'_, '_, Options>) -> Step {
        match place {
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
            Place::RecordReady => self.open_screen(Screen::Record { names: self.names, percent: 0 }),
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

    fn select_place(&self, place: Place, touch: Touch, around: &Around<'_, '_, Options>) -> Option<Place> {
        Some(match place {
            Place::Doors(doors, row) => Place::Doors(doors, step(row, doors.open(around.menu()).count(), touch)),
            Place::Types(row) => Place::Types(leap(row, Kind::ALL.len(), touch)),
            Place::Recording(row) => {
                let count = self.hand.recording().map_or(0, |recording| recording_menu(recording).count());
                Place::Recording(step(row, count, touch))
            }
            _ => return None,
        })
    }

    /// The same as [`Rfid::measured`], for what this part records, sends and looks for.
    fn measured_tools(&mut self, work: &Work, told: Told<Found>) -> Step {
        match (work, &told) {
            (Work::Record { .. }, Told::Found(Found::Pulses(pulses))) => self.done = Done::Recorded { pulses: *pulses },
            (Work::Record { .. }, Told::Found(Found::Recording(recording))) => {
                self.hand = Hand::Recording(recording.clone());
            }
            (Work::Send { .. }, Told::Found(Found::Played { ms, holes })) => {
                self.done = Done::Sent { played: *ms, holes: *holes };
            }
            (Work::Analyze { .. }, Told::Found(Found::Looked(looked))) => self.done = Done::Looked(*looked),
            _ => {}
        }
        self.goes_on(told)
    }

    fn touch_tools(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        self.is_touched(touch, around);
        // Whoever types has a Back of their own.
        if let Screen::Bytes { keyboard, of } = &mut self.screen {
            return match keyboard.touch(touch, is_ok, around.settings().turn, around.now) {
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
        if let Some(step) = self.touch_any(touch, is_ok) {
            return step;
        }
        if is_ok {
            return match &self.screen {
                Screen::At(place) => self.touch_place(*place, around),
                Screen::Numbers { selected, .. } => {
                    let selected = *selected;
                    self.touch_numbers(selected)
                }
                Screen::Dial { dial, at } => {
                    let (at, number) = (*at, dial.text().parse().ok());
                    let card = self.draft.zip(number).and_then(|(card, number)| with_number(&card, at, number));
                    self.take_draft(card, at)
                }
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
                    self.screen = Screen::Record { names: self.names, percent: 0 };
                    Change::Opened.into()
                }
                _ => Change::Stay.into(),
            };
        }
        if !matches!(touch, Touch::Press(_) | Touch::Repeat(_)) {
            return Change::Stay.into();
        }
        if let Screen::At(place) = self.screen {
            let Some(place) = self.select_place(place, touch, around) else { return Change::Stay.into() };
            self.screen = Screen::At(place);
            return Change::Moved.into();
        }
        match &mut self.screen {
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

    fn work_tools(&self) -> Option<Work> {
        let hand = self.hand.card();
        Some(match &self.screen {
            Screen::Opening { .. } => {
                let Hand::File(path) = &self.hand else { return None };
                Work::Open { path: path.clone() }
            }
            Screen::Numbers { is_saving: true, .. } => Work::Keep { path: hand?.path.clone()?, card: self.draft? },
            Screen::Recordings(recordings) => Work::Recordings { first: recordings.wants()? },
            Screen::Record { names, .. } => Work::Record { stem: Stem::New(*names), seconds: 0, ways: Ways::Both },
            Screen::Sending { half, .. } => Work::Send { path: self.hand.recording()?.file(*half), seconds: 0 },
            Screen::Analyzing => Work::Analyze { recording: self.hand.recording()?.clone() },
            Screen::Running { work, done: false } => work.clone(),
            Screen::Kinds { is_over: false, .. } => Work::Kinds,
            _ => return None,
        })
    }

    fn heard_tools(&mut self, work: &Work, told: Told<Found>) -> Step {
        if let Some(step) = self.hear_trouble(work, &told) {
            return step;
        }
        if self.is_measured() {
            return self.measured_tools(work, told);
        }
        match (work, told) {
            (Work::Open { .. }, Told::Found(Found::Recording(recording))) => {
                self.hand = Hand::Recording(recording);
                self.turn(Place::Recording(0))
            }
            (
                Work::Open { .. } | Work::Send { .. } | Work::Recordings { .. } | Work::Analyze { .. },
                Told::Over(Ending::Failed(code)),
            ) => self.did_not(code),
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
                if let Screen::Record { percent, .. } = &mut self.screen {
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
}

/// The digits of a number, one by one.
fn decimal(number: u64) -> impl Iterator<Item = u64> {
    core::iter::successors(Some(number), |left| Some(left / 10).filter(|left| *left > 0))
}

/// The numbers, the bytes, what looks wrong and Done.
fn number_rows(card: &Badge) -> usize {
    numbers(card).count() + 2 + usize::from(wrong(card).is_some())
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
