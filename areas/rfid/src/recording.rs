// SPDX-License-Identifier: GPL-3.0-only

//! The part with the recordings: a card that nobody knows is recorded, sent as it was, and looked for in what was kept.

use oxiflipper_design::{Line, Touch, leap, step};
use oxiflipper_protocol::oxi::{JobFound, Request};
use oxiflipper_tags::{Chosen, Extra, Menu, Menus};
use oxiflipper_ui::{Around, At, Both, Change, Ending, Shown, Sight, Step, To, Told, Wrong};

use crate::{
    Done, Found, Half, InHand, Options, Recording, Rfid, Stem, Ways, Work,
    rest::Does,
    screen::{Hand, Place, Screen, Then},
};

mod asked;
mod view;

pub(crate) struct Recorder;

/// What a row of the menu of a recording does that only it has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Plays {
    Send(Half),
    WhichCard,
}

impl Does for Recorder {
    fn open(&self, area: &mut Rfid, to: To<'_>, _: &mut Around<'_, '_, Options>) -> Option<()> {
        match to {
            To::File(path) => area.begin_file(Line::whole(path)?, Screen::Opening { then: Then::Open }),
            To::Screen(At { entry: "recordings", row, .. }) => area.enter(Place::Recordings(row.unwrap_or(0))),
            // A recording has more than one thing to send, so none is meant.
            _ => return None,
        }
        Some(())
    }

    fn asked(&self, area: &mut Rfid, request: &Request<'_>) -> Result<(), Wrong> {
        area.ask_recording(request)
    }

    fn show(&self, area: &Rfid, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        view::show(area, to, sight);
    }

    fn touch(&self, area: &mut Rfid, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        area.touch_recording(touch, is_ok, around)
    }

    fn is_typing(&self, _: &Rfid) -> bool {
        false
    }

    fn work(&self, area: &Rfid) -> Option<Work> {
        let recording = area.hand.recording();
        Some(match &area.screen {
            Screen::Opening { .. } => {
                let Hand::File(path) = &area.hand else { return None };
                Work::Open { path: path.clone() }
            }
            Screen::Recordings(recordings) => Work::Recordings { first: recordings.wants()? },
            Screen::Record { names, .. } => Work::Record { stem: Stem::New(*names), seconds: 0, ways: Ways::Both },
            Screen::Sending { half, .. } => Work::Send { path: recording?.file(*half), seconds: 0 },
            Screen::Analyzing => Work::Analyze { recording: recording?.clone() },
            Screen::Running { work, done: false } => work.clone(),
            _ => return None,
        })
    }

    fn heard(&self, area: &mut Rfid, work: &Work, told: Told<Found>, _: &mut Around<'_, '_, Options>) -> Step {
        if area.is_measured() { area.measured_recording(work, told) } else { area.heard_recording(work, told) }
    }

    fn gives<'a>(&self, area: &'a Rfid) -> JobFound<'a> {
        area.gives_recording()
    }
}

impl Rfid {
    /// What a program recorded, sent or looked for.
    fn measured_recording(&mut self, work: &Work, told: Told<Found>) -> Step {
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

    fn touch_recording(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        self.is_touched(touch, around);
        if let Some(step) = self.touch_any(touch, is_ok) {
            return step;
        }
        if is_ok {
            return match &self.screen {
                Screen::At(Place::RecordReady) => self.open_screen(Screen::Record { names: self.names, percent: 0 }),
                Screen::At(Place::Recording(row)) => {
                    let Some(recording) = self.hand.recording() else { return Change::Stay.into() };
                    match recording_menu(recording).at(*row) {
                        Some(Chosen::Area(Plays::Send(half))) => {
                            self.open_screen(Screen::Sending { half, skips: false })
                        }
                        Some(Chosen::Area(Plays::WhichCard)) => self.open_screen(Screen::Analyzing),
                        Some(chosen) => self.touch_file(chosen, around),
                        None => Change::Stay.into(),
                    }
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
        match &mut self.screen {
            Screen::At(Place::Recording(row)) => {
                let count = self.hand.recording().map_or(0, |recording| recording_menu(recording).count());
                *row = step(*row, count, touch);
            }
            Screen::Recordings(recordings) => {
                recordings.select(leap(recordings.selected, recordings.rows(), touch));
            }
            _ => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    fn heard_recording(&mut self, work: &Work, told: Told<Found>) -> Step {
        match (work, told) {
            (Work::Open { .. }, Told::Found(Found::Recording(recording))) => {
                self.hand = Hand::Recording(recording);
                self.turn(Place::Recording(0))
            }
            (
                Work::Open { .. } | Work::Send { .. } | Work::Recordings { .. } | Work::Analyze { .. },
                Told::Over(Ending::Failed(code)),
            ) => self.did_not(code),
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

fn recording_menu(recording: &Recording) -> Menus<Plays> {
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
