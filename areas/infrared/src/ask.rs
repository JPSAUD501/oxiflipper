// SPDX-License-Identifier: GPL-3.0-only

//! What a program asks for by the name of an operation.

use oxiflipper_design::{Line, Text};
use oxiflipper_infrared::{Message, Protocol};
use oxiflipper_protocol::oxi::{
    InfraredEdit, InfraredEditChange, InfraredListenHearAs, InfraredSave, InfraredSend, ProblemCode, Request,
};
use oxiflipper_signal::Carrier;
use oxiflipper_ui::Wrong;

use crate::{
    Gave, Held, Infrared, Options, REMOTE,
    button::Kind,
    keys::{Keys, Learned, Mark, Names},
    screen::{Asked, Goal, Screen, Wanted},
    work::{Edit, Given, HearAs, How, Lengths, NAME, ROWS, Which},
};

type Result<T> = core::result::Result<T, Wrong>;

/// There is none with a longer name.
fn button(name: &str) -> Result<Text<NAME>> {
    Ok(Text::whole(name).ok_or(ProblemCode::NotFound)?)
}

/// A name that a file gives back as it is.
fn name<'a>(name: &'a str, field: &'static str) -> Result<&'a str> {
    let is_one = !name.is_empty() && name.trim() == name && !name.chars().any(char::is_control);
    is_one.then_some(name).ok_or(Wrong::value(field))
}

/// The carriers that the hardware can make, in hertz.
const CARRIERS: core::ops::RangeInclusive<u32> = 10_000..=1_000_000;

/// The parts of a request that say a signal.
struct Said<'a> {
    protocol: &'a str,
    address: u32,
    command: u32,
    timings: &'a str,
    file: &'a str,
    carrier: u32,
    duty: u32,
    /// What the request calls the first five of them.
    fields: [&'static str; 5],
}

const FIELDS: [&str; 5] = ["protocol", "address", "command", "timings", "timings_file"];
const NEW_FIELDS: [&str; 5] = ["new_protocol", "new_address", "new_command", "new_timings", "new_timings_file"];

impl Said<'_> {
    fn signal(&self) -> Result<Given> {
        let Self { protocol, address, command, timings, file, carrier, duty, fields } = *self;
        let [a_protocol, an_address, a_command, its_timings, a_file] = fields;
        match (protocol, timings, file) {
            (protocol, "", "") => {
                let protocol = Protocol::named(protocol).ok_or(Wrong::value(a_protocol))?;
                let message = Message::new(protocol, address, command).ok_or_else(|| {
                    let is_address = Message::new(protocol, address, 0).is_none();
                    Wrong::value(if is_address { an_address } else { a_command })
                });
                message.map(Given::Message)
            }
            ("", timings, file) if timings.is_empty() || file.is_empty() => {
                let frequency = if carrier == 0 { Held::CARRIER.frequency } else { carrier };
                let duty = if duty == 0 { Held::CARRIER.duty } else { duty.saturating_mul(10_000) };
                if !CARRIERS.contains(&frequency) {
                    return Err(Wrong::value("carrier"));
                }
                if duty > 1_000_000 {
                    return Err(Wrong::value("duty"));
                }
                let carrier = Carrier { frequency, duty };
                Ok(match file {
                    "" => Given::Raw(carrier, Lengths::read(timings, its_timings)?),
                    file => Given::File(carrier, Text::whole(file).ok_or(Wrong::too_long(a_file))?),
                })
            }
            // It is one of them.
            (_, "", _) => Err(Wrong::value(a_file)),
            _ => Err(Wrong::value(its_timings)),
        }
    }
}

fn edit(asked: &InfraredEdit<'_>) -> Result<Edit> {
    let InfraredEdit { new_protocol: protocol, new_address: address, new_command: command, .. } = *asked;
    let InfraredEdit { new_timings: timings, new_timings_file: file, carrier, duty, .. } = *asked;
    if asked.button.is_empty() && asked.change != InfraredEditChange::Recognize {
        return Err(Wrong::value("button"));
    }
    let which = Which::Named(button(asked.button)?);
    Ok(match asked.change {
        InfraredEditChange::Nothing => return Err(Wrong::value("change")),
        InfraredEditChange::Rename => Edit::Rename { which, name: Line::of(name(asked.name, "name")?) },
        InfraredEditChange::Move => {
            Edit::Move { which, to: asked.position.checked_sub(1).ok_or(Wrong::value("position"))? as usize }
        }
        InfraredEditChange::Delete => Edit::Delete { which },
        InfraredEditChange::Carrier if CARRIERS.contains(&carrier) => Edit::Carrier { which, frequency: carrier },
        InfraredEditChange::Carrier => return Err(Wrong::value("carrier")),
        InfraredEditChange::Replace => Edit::Replace {
            which,
            signal: Said { protocol, address, command, timings, file, carrier, duty, fields: NEW_FIELDS }.signal()?,
        },
        InfraredEditChange::Recognize => Edit::Recognize { which: (!asked.button.is_empty()).then_some(which) },
    })
}

fn insert(asked: &InfraredSave<'_>) -> Result<Edit> {
    let InfraredSave { protocol, address, command, timings, timings_file: file, .. } = *asked;
    let InfraredSave { carrier, duty, is_numbered, .. } = *asked;
    Ok(Edit::Insert {
        name: Line::of(name(asked.button, "button")?),
        is_numbered,
        signal: Said { protocol, address, command, timings, file, carrier, duty, fields: FIELDS }.signal()?,
        at: asked.position.checked_sub(1).map_or(usize::MAX, |at| at as usize),
    })
}

/// So long can a program hold a button, in milliseconds.
const LONGEST_HOLD: u32 = 10_000;

/// What to send that is not saved, and for how long.
fn sending(asked: &InfraredSend<'_>) -> Result<Screen> {
    let InfraredSend { protocol, address, command, times, hold, timings, timings_file: file, carrier, duty } = *asked;
    let said = Said { protocol, address, command, timings, file, carrier, duty, fields: FIELDS };
    let what = Wanted::Given(said.signal()?);
    let how = match (times, hold) {
        (times, 0) => How::Times(times.max(1)),
        (0, hold @ 1..=LONGEST_HOLD) => How::For(hold),
        _ => return Err(Wrong::value("hold")),
    };
    Ok(Screen::Sending { what, how })
}

impl Infrared {
    pub fn asked(request: &Request<'_>, options: &Options) -> Result<Self> {
        let of = |path| -> Result<Self> {
            Ok(Self::of(Line::whole(path).ok_or(Wrong::too_long("path"))?, Goal::Leave).with(options))
        };
        let operation = request.operation();
        let gave = Gave { operation, ..Gave::default() };
        let area = match request {
            Request::SignalSend(asked) => {
                let what = Wanted::Named(button(asked.button)?);
                Self { screen: Screen::Sending { what, how: How::Times(asked.times.max(1)) }, ..of(asked.path)? }
            }
            Request::InfraredFacts(asked) => {
                let name = button(asked.button)?;
                Self { screen: Screen::Asked(Asked::List { name, from: asked.from }), ..of(asked.path)? }
            }
            Request::InfraredLibraries(asked) => {
                Self { screen: Screen::Asked(Asked::Libraries { from: asked.from.max(1) }), ..of("")? }
            }
            Request::InfraredSend(asked) => Self { screen: sending(asked)?, ..of("")? },
            Request::InfraredTry(asked) => {
                let mut names = Names::default();
                // Nobody counted them.
                names.push(name(asked.button, "button")?, Mark::Group(0));
                let from = asked.from.max(1);
                let to = Some(asked.to).filter(|to| *to > 0);
                if to.is_some_and(|to| to < from) {
                    return Err(Wrong::value("to"));
                }
                let screen = Screen::Trying { at: 0, from, sent: from - 1, to, model: Line::default() };
                Self { screen, keys: Keys::Library(names), ..of(asked.path)? }
            }
            Request::InfraredListen(asked) => {
                let area = of("")?;
                let hear_as = match asked.hear_as {
                    InfraredListenHearAs::Chosen => area.hear_as,
                    InfraredListenHearAs::Automatic => HearAs::Automatic,
                    InfraredListenHearAs::Known => HearAs::Known,
                    InfraredListenHearAs::Raw => HearAs::Raw,
                };
                let most = u8::try_from(asked.count.max(1)).ok().filter(|most| usize::from(*most) <= Learned::EXTRA);
                let most = Some(most.ok_or(Wrong::value("count"))?);
                let keys = Keys::Learned(Learned::new(Kind::Any));
                Self { screen: Self::listen(0), keys, hear_as, most, ..area }
            }
            Request::InfraredSave(asked) => {
                if !asked.path.ends_with(REMOTE) {
                    return Err(Wrong::value("path"));
                }
                let (screen, keys) = (Screen::Asked(Asked::Edit(0)), Keys::Asked(insert(asked)?));
                Self { screen, keys, ..of(asked.path)? }
            }
            Request::InfraredEdit(asked) => {
                let (screen, keys) = (Screen::Asked(Asked::Edit(asked.revision)), Keys::Asked(edit(asked)?));
                Self { screen, keys, ..of(asked.path)? }
            }
            _ => return Err(ProblemCode::Unsupported.into()),
        };
        Ok(Self { gave, ..area })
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
