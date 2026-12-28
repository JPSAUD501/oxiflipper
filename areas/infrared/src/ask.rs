// SPDX-License-Identifier: GPL-3.0-only

//! What a program asks for by the name of an operation.

use oxiflipper_design::{Line, Text};
use oxiflipper_infrared::{Message, Protocol};
use oxiflipper_protocol::oxi::{
    InfraredEdit, InfraredEditChange, InfraredListenHearAs, InfraredSave, InfraredSend, ProblemCode, Request,
};
use oxiflipper_signal::Carrier;

use crate::{
    Gave, Held, Infrared, Options, REMOTE,
    button::Kind,
    keys::{Keys, Learned, Names},
    screen::{Asked, Models, Screen, Wanted},
    work::{Edit, Given, HearAs, How, Lengths, ROWS, Which},
};

type Result<T> = core::result::Result<T, ProblemCode>;

fn whole<const BYTES: usize>(text: &str, problem: ProblemCode) -> Result<Text<BYTES>> {
    Text::whole(text).ok_or(problem)
}

/// A name that a file gives back as it is.
fn name(name: &str) -> Result<&str> {
    let is_one = !name.is_empty() && name.trim() == name && !name.chars().any(char::is_control);
    is_one.then_some(name).ok_or(ProblemCode::Invalid)
}

/// The carriers that the hardware can make, in hertz.
const CARRIERS: core::ops::RangeInclusive<u32> = 10_000..=1_000_000;

/// The parts of a request that say a signal.
struct Said<'a> {
    protocol: &'a str,
    address: u32,
    command: u32,
    timings: &'a str,
    carrier: u32,
    duty: u32,
}

impl Said<'_> {
    fn signal(&self) -> Result<Given> {
        let Self { protocol, address, command, timings, carrier, duty } = *self;
        match (protocol, timings) {
            (protocol, "") => {
                let protocol = Protocol::named(protocol).ok_or(ProblemCode::Invalid)?;
                Message::new(protocol, address, command).map(Given::Message).ok_or(ProblemCode::Invalid)
            }
            ("", timings) => {
                let frequency = if carrier == 0 { Held::CARRIER.frequency } else { carrier };
                let duty = if duty == 0 { Held::CARRIER.duty } else { duty.saturating_mul(10_000) };
                if !CARRIERS.contains(&frequency) || duty > 1_000_000 {
                    return Err(ProblemCode::Invalid);
                }
                Ok(Given::Raw(Carrier { frequency, duty }, Lengths::read(timings)?))
            }
            _ => Err(ProblemCode::Invalid),
        }
    }
}

fn edit(asked: &InfraredEdit<'_>) -> Result<Edit> {
    let InfraredEdit { new_protocol: protocol, new_address: address, new_command: command, .. } = *asked;
    let InfraredEdit { new_timings: timings, carrier, duty, .. } = *asked;
    if asked.button.is_empty() && asked.change != InfraredEditChange::Recognize {
        return Err(ProblemCode::Invalid);
    }
    let which = Which::Named(whole(asked.button, ProblemCode::NotFound)?);
    Ok(match asked.change {
        InfraredEditChange::Nothing => return Err(ProblemCode::Invalid),
        InfraredEditChange::Rename => Edit::Rename { which, name: Line::of(name(asked.name)?) },
        InfraredEditChange::Move => {
            Edit::Move { which, to: asked.position.checked_sub(1).ok_or(ProblemCode::Invalid)? as usize }
        }
        InfraredEditChange::Delete => Edit::Delete { which },
        InfraredEditChange::Carrier if CARRIERS.contains(&carrier) => Edit::Carrier { which, frequency: carrier },
        InfraredEditChange::Carrier => return Err(ProblemCode::Invalid),
        InfraredEditChange::Replace => {
            Edit::Replace { which, signal: Said { protocol, address, command, timings, carrier, duty }.signal()? }
        }
        InfraredEditChange::Recognize => Edit::Recognize { which: (!asked.button.is_empty()).then_some(which) },
    })
}

fn insert(asked: &InfraredSave<'_>) -> Result<Edit> {
    let InfraredSave { protocol, address, command, timings, carrier, duty, is_numbered, .. } = *asked;
    Ok(Edit::Insert {
        name: Line::of(name(asked.button)?),
        is_numbered,
        signal: Said { protocol, address, command, timings, carrier, duty }.signal()?,
        at: asked.position.checked_sub(1).map_or(usize::MAX, |at| at as usize),
    })
}

/// So long can a program hold a button, in milliseconds.
const LONGEST_HOLD: u32 = 10_000;

/// What to send that is not saved, and for how long.
fn sending(asked: &InfraredSend<'_>) -> Result<Screen> {
    let InfraredSend { protocol, address, command, times, hold, timings, carrier, duty } = *asked;
    let what = Wanted::Given(Said { protocol, address, command, timings, carrier, duty }.signal()?);
    let how = match (times, hold) {
        (times, 0) => How::Times(times.max(1)),
        (0, hold @ 1..=LONGEST_HOLD) => How::For(hold),
        _ => return Err(ProblemCode::Invalid),
    };
    Ok(Screen::Sending { what, how })
}

impl Infrared {
    /// Fills a new area with what is asked for, where it is: it is too large to be made on the stack.
    pub fn asked(&mut self, request: &Request<'_>, options: &Options) -> Result<()> {
        self.goes_by(options);
        match request {
            Request::SignalSend(asked) => {
                let what = Wanted::Named(whole(asked.button, ProblemCode::NotFound)?);
                let how = if asked.is_held { How::Held } else { How::Times(asked.times.max(1)) };
                self.screen = Screen::Sending { what, how };
                self.points_to(asked.path)?;
            }
            Request::InfraredFacts(asked) => {
                let name = whole(asked.button, ProblemCode::NotFound)?;
                self.screen = Screen::Asked(Asked::List { name, from: asked.from });
                self.points_to(asked.path)?;
            }
            Request::InfraredLibraries(asked) => {
                self.screen = Screen::Asked(Asked::Libraries { from: asked.from.max(1) });
                self.keys = Keys::Saved(Names::default());
            }
            Request::InfraredSend(asked) => {
                self.screen = sending(asked)?;
                self.keys = Keys::Saved(Names::default());
            }
            Request::InfraredTry(asked) => {
                let from = asked.from.max(1);
                let to = Some(asked.to).filter(|to| *to > 0);
                if to.is_some_and(|to| to < from) {
                    return Err(ProblemCode::Invalid);
                }
                self.screen = Screen::Trying { at: 0, from, sent: from - 1, to, models: Models::default() };
                self.points_to(asked.path)?;
                self.keys = Keys::Library(Names::of_group(name(asked.button)?));
            }
            Request::InfraredListen(asked) => {
                match asked.hear_as {
                    InfraredListenHearAs::Chosen => {}
                    InfraredListenHearAs::Automatic => self.hear_as = HearAs::Automatic,
                    InfraredListenHearAs::Known => self.hear_as = HearAs::Known,
                    InfraredListenHearAs::Raw => self.hear_as = HearAs::Raw,
                }
                let most = u8::try_from(asked.count.max(1)).ok().filter(|most| usize::from(*most) <= Learned::EXTRA);
                self.most = Some(most.ok_or(ProblemCode::Invalid)?);
                self.screen = Self::listen(0);
                self.keys = Keys::Learned(Learned::new(Kind::Any));
            }
            Request::InfraredSave(asked) if !asked.path.ends_with(REMOTE) => return Err(ProblemCode::Invalid),
            Request::InfraredSave(asked) => {
                self.screen = Screen::Asked(Asked::Edit(0));
                self.path = whole(asked.path, ProblemCode::Invalid)?;
                self.keys = Keys::Asked(insert(asked)?);
            }
            Request::InfraredEdit(asked) => {
                self.screen = Screen::Asked(Asked::Edit(asked.revision));
                self.path = whole(asked.path, ProblemCode::Invalid)?;
                self.keys = Keys::Asked(edit(asked)?);
            }
            _ => return Err(ProblemCode::Unsupported),
        }
        self.gave.operation = request.operation();
        Ok(())
    }

    /// The remote or the library at this path. Its buttons are not known yet.
    fn points_to(&mut self, path: &str) -> Result<()> {
        self.path = whole(path, ProblemCode::Invalid)?;
        self.keys = Keys::Saved(Names::default());
        Ok(())
    }
}

impl Gave {
    pub fn add(&mut self, row: &str) {
        let before = self.text.as_str();
        let end = if before.is_empty() { "" } else { "\n" };
        if before.len() + end.len() + row.len() <= ROWS {
            self.text = Text::from_format(format_args!("{before}{end}{row}"));
        }
    }
}
