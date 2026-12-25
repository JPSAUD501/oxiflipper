// SPDX-License-Identifier: GPL-3.0-only

//! A remote from a file: its buttons in a list, sent with OK, and a key of another remote, heard.

use core::array;

use oxiflipper_design::{Action, Content, Icon, Key, Line, List, Message, Name, Picture, Row, Touch, View, step};
use oxiflipper_files::{Header, Part, Place, Reader};
use oxiflipper_infrared::{Decoder, KINDS, Message as Code, Raw, SignalReader, name};
use oxiflipper_signal::{Decoder as _, Pulse, Repeat};
use oxiflipper_ui::Change;

use crate::door::{Area, Desk, Step};
use crate::ports::{Files, Ports, Unread};

const FILE: &str = "infrared/tv.ir";
const MOST: usize = 16;

pub struct Infrared {
    screen: Screen,
    buttons: [Option<(Line, Place)>; MOST],
    count: usize,
    selected: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Screen {
    Reading,
    Buttons,
    Sending(Place),
    Listening,
    Heard(Code),
    Failed(&'static str),
}

#[derive(Clone, Copy, PartialEq)]
pub enum Work {
    Read,
    Send(Place),
    Listen,
}

#[expect(clippy::large_enum_variant, reason = "nearly all of them are buttons, and there is no heap")]
pub enum Event {
    Button(Line, Place),
    Read,
    Sent,
    Heard(Code),
    Failed(&'static str),
}

pub struct Held {
    lengths: [u32; Raw::MOST],
}

impl Default for Held {
    fn default() -> Self {
        Self { lengths: [0; _] }
    }
}

impl Default for Infrared {
    fn default() -> Self {
        Self { screen: Screen::Reading, buttons: array::from_fn(|_| None), count: 0, selected: 0 }
    }
}

impl Area for Infrared {
    type Work = Work;
    type Event = Event;
    type Held = Held;

    fn show(&self, to: &mut dyn FnMut(&View<'_>)) {
        let row = |index: usize, show: &mut dyn FnMut(Row<'_>)| match self.buttons.get(index) {
            Some(Some((name, _))) => show(Row::new(Name(name.as_str()), Action::press("Send").sends())),
            _ => show(Row::of(Action::press("Learn"))),
        };
        let say = |picture, heading, body| {
            let message = Message { picture, heading, body, progress: None };
            View::new("TV", Content::Message(message))
        };
        let words;
        let view = match self.screen {
            Screen::Reading => say(Picture::Icon(Icon::Remote), "Reading", ""),
            Screen::Buttons => {
                let list = List { count: self.count + 1, selected: self.selected, row: &row, empty: None };
                View::new("TV", Content::List(list))
            }
            Screen::Sending(_) => say(Picture::Emitting(Icon::Remote), "Sending", ""),
            Screen::Listening => say(Picture::Icon(Icon::Remote), "Listening", "Press a key on the remote"),
            Screen::Heard(code) => {
                words = Line::from_format(format_args!(
                    "{} {:X} {:X}",
                    code.protocol().name(),
                    code.address(),
                    code.command()
                ));
                say(Picture::Icon(Icon::Remote), "Heard", words.as_str())
            }
            Screen::Failed(why) => say(Picture::Icon(Icon::Remote), "This did not work", why),
        };
        to(&view);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool) -> Step {
        let (screen, change) = match (self.screen, touch) {
            (Screen::Buttons | Screen::Reading, Touch::Press(Key::Back)) => return Step::Leave,
            (_, Touch::Press(Key::Back)) => (Screen::Buttons, Change::Returned),
            (Screen::Buttons, _) if is_ok => match self.buttons.get(self.selected) {
                Some(Some((_, place))) => (Screen::Sending(*place), Change::Opened),
                _ => (Screen::Listening, Change::Opened),
            },
            (Screen::Buttons, _) => {
                let selected = step(self.selected, self.count + 1, touch);
                let change = if selected == self.selected { Change::Stay } else { Change::Moved };
                self.selected = selected;
                (Screen::Buttons, change)
            }
            (screen, _) => (screen, Change::Stay),
        };
        self.screen = screen;
        Step::Here(change)
    }

    fn work(&self) -> Option<Work> {
        match self.screen {
            Screen::Reading => Some(Work::Read),
            Screen::Sending(place) => Some(Work::Send(place)),
            Screen::Listening => Some(Work::Listen),
            Screen::Buttons | Screen::Heard(_) | Screen::Failed(_) => None,
        }
    }

    fn heard(&mut self, event: Event) -> Change {
        self.screen = match event {
            Event::Button(name, place) => {
                if let Some(free) = self.buttons.get_mut(self.count) {
                    *free = Some((name, place));
                    self.count += 1;
                }
                return Change::Stay;
            }
            Event::Read | Event::Sent => Screen::Buttons,
            Event::Heard(code) => Screen::Heard(code),
            Event::Failed(why) => Screen::Failed(why),
        };
        Change::Opened
    }

    async fn run(work: Work, held: &mut Held, ports: &mut Ports<'_>, desk: &Desk<Self>) -> Event {
        match work {
            Work::Read => read(ports.files, desk).await,
            Work::Send(place) => send(place, held, ports).await,
            Work::Listen => listen(ports).await,
        }
    }
}

async fn read(files: &mut dyn Files, desk: &Desk<Infrared>) -> Event {
    let mut header = Header::new(KINDS);
    let done = each_part(files, Place::START, async |part| {
        match header.read(&part) {
            Ok(_) => {}
            Err(_) => return Some(Event::Failed("The file is not a remote.")),
        }
        if let Some(name) = name(&part) {
            desk.tell(Event::Button(Line::from_format(format_args!("{name}")), part.place)).await;
        }
        None
    });
    done.await.unwrap_or(Event::Read)
}

async fn send(place: Place, held: &mut Held, ports: &mut Ports<'_>) -> Event {
    let mut known = None;
    let mut raw = None;
    {
        let mut reader = SignalReader::new(&mut held.lengths);
        let done = each_part(ports.files, place, async |part| match reader.read(&part) {
            Ok(None) => None,
            Ok(Some(oxiflipper_infrared::Signal::Known(code))) => {
                known = Some(code);
                Some(Event::Sent)
            }
            Ok(Some(oxiflipper_infrared::Signal::Raw(signal))) => {
                raw = Some((signal.carrier(), signal.lengths().len()));
                Some(Event::Sent)
            }
            Err(_) => Some(Event::Failed("The button is damaged.")),
        });
        match done.await {
            Some(Event::Sent) => {}
            Some(other) => return other,
            None => return Event::Failed("The button is damaged."),
        }
    }
    let signal = match (known, raw) {
        (Some(code), _) => Some(oxiflipper_infrared::Signal::Known(code)),
        (None, Some((carrier, count))) => {
            Raw::new(carrier, &held.lengths[..count]).map(oxiflipper_infrared::Signal::Raw)
        }
        (None, None) => None,
    };
    let Some(signal) = signal else { return Event::Failed("The button is damaged.") };
    let mut pulses = Repeat::new(signal.play(false), signal.least_sends(), || false);
    match ports.infrared.play(signal.carrier(), &mut pulses).await {
        Ok(()) => Event::Sent,
        Err(never) => match never {},
    }
}

async fn listen(ports: &mut Ports<'_>) -> Event {
    let mut decoder = Decoder::default();
    let mut pulses = [Pulse::low(0); 64];
    let mut listening = ports.infrared.listen();
    loop {
        let Ok(count) = listening.next(&mut pulses).await else {
            decoder.reset();
            continue;
        };
        let found = pulses[..count].iter().find_map(|pulse| decoder.feed(*pulse));
        if let Some(found) = found.or_else(|| if count == 0 { decoder.silence() } else { None }) {
            return Event::Heard(found.message);
        }
    }
}

/// Reads the file from a line on, until `each` has what it wanted.
async fn each_part(
    files: &mut dyn Files,
    place: Place,
    mut each: impl AsyncFnMut(Part<'_>) -> Option<Event>,
) -> Option<Event> {
    let mut reader = Reader::<256>::at(place);
    let mut piece = [0; 256];
    let mut from = place.offset;
    loop {
        let count = match files.read(FILE, from, &mut piece).await {
            Ok(0) => return each(reader.finish()?).await,
            Ok(count) => count,
            Err(Unread::NoCard) => return Some(Event::Failed("There is no SD card.")),
            Err(Unread::NoFile) => return Some(Event::Failed("The file is gone.")),
        };
        from += count as u32;
        let mut text = &piece[..count];
        while let Some(part) = reader.next(&mut text) {
            if let Some(event) = each(part).await {
                return Some(event);
            }
        }
    }
}
