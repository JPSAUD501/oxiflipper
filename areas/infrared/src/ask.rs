// SPDX-License-Identifier: GPL-3.0-only

//! What a program asks for by the name of an operation.

use oxiflipper_design::{Line, Text};
use oxiflipper_infrared::{Message, Protocol};
use oxiflipper_protocol::oxi::{
    InfraredEdit, InfraredEditChange, InfraredListenHearAs, InfraredSend, ProblemCode, Request,
};
use oxiflipper_signal::Carrier;

use crate::{
    Gave, Held, Infrared, Options, REMOTE,
    button::Kind,
    keys::{Heard, Keys, Learned, Mark, Names, Slot},
    screen::{Asked, Goal, Screen, Wanted},
    work::{Edit, HearAs, How, Lengths, ROWS, Which},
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

fn message(protocol: &str, address: u32, command: u32) -> Result<Message> {
    let protocol = Protocol::named(protocol).ok_or(ProblemCode::Invalid)?;
    Message::new(protocol, address, command).ok_or(ProblemCode::Invalid)
}

fn edit(asked: &InfraredEdit<'_>) -> Result<Edit> {
    let which = Which::Named(whole(asked.button, ProblemCode::NotFound)?);
    Ok(match asked.change {
        InfraredEditChange::Nothing => return Err(ProblemCode::Invalid),
        InfraredEditChange::Rename => Edit::Rename { which, name: Line::of(name(asked.name)?) },
        InfraredEditChange::Move => {
            Edit::Move { which, to: asked.position.checked_sub(1).ok_or(ProblemCode::Invalid)? as usize }
        }
        InfraredEditChange::Delete => Edit::Delete { which },
        InfraredEditChange::Carrier if (10_000..=1_000_000).contains(&asked.carrier) => {
            Edit::Carrier { which, frequency: asked.carrier }
        }
        InfraredEditChange::Carrier => return Err(ProblemCode::Invalid),
    })
}

/// So long can a program hold a button, in milliseconds.
const LONGEST_HOLD: u32 = 10_000;

/// What to send that is not saved, and for how long.
fn sending(asked: &InfraredSend<'_>) -> Result<Screen> {
    let InfraredSend { protocol, address, command, times, hold, timings, carrier, duty } = *asked;
    let what = match (protocol, timings) {
        (protocol, "") => Wanted::Message(message(protocol, address, command)?),
        ("", timings) => {
            let frequency = if carrier == 0 { Held::CARRIER.frequency } else { carrier };
            let duty = if duty == 0 { Held::CARRIER.duty } else { duty.saturating_mul(10_000) };
            if !(10_000..=1_000_000).contains(&frequency) || duty > 1_000_000 {
                return Err(ProblemCode::Invalid);
            }
            Wanted::Raw(Carrier { frequency, duty }, Lengths::read(timings)?)
        }
        _ => return Err(ProblemCode::Invalid),
    };
    let how = match (times, hold) {
        (times, 0) => How::Times(times.max(1)),
        (0, hold @ 1..=LONGEST_HOLD) => How::For(hold),
        _ => return Err(ProblemCode::Invalid),
    };
    Ok(Screen::Sending { what, how })
}

impl Infrared {
    pub fn asked(request: &Request<'_>, options: &Options) -> Result<Self> {
        let of = |path| Ok(Self::of(whole(path, ProblemCode::Invalid)?, Goal::Leave).with(options));
        let operation = request.operation();
        let gave = Gave { operation, ..Gave::default() };
        let area = match request {
            Request::SignalSend(asked) => {
                let what = Wanted::Named(whole(asked.button, ProblemCode::NotFound)?);
                Self { screen: Screen::Sending { what, how: How::Times(asked.times.max(1)) }, ..of(asked.path)? }
            }
            Request::InfraredFacts(asked) => {
                let name = whole(asked.button, ProblemCode::NotFound)?;
                Self { screen: Screen::Asked(Asked::List { name, from: asked.from }), ..of(asked.path)? }
            }
            Request::InfraredLibraries(asked) => {
                Self { screen: Screen::Asked(Asked::Libraries { from: asked.from.max(1) }), ..of("")? }
            }
            Request::InfraredSend(asked) => Self { screen: sending(asked)?, ..of("")? },
            Request::InfraredTry(asked) => {
                let mut names = Names::default();
                // Nobody counted them.
                names.push(name(asked.button)?, Mark::Group(0));
                let from = asked.from.max(1);
                let to = Some(asked.to).filter(|to| *to > 0);
                if to.is_some_and(|to| to < from) {
                    return Err(ProblemCode::Invalid);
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
                let most = Some(most.ok_or(ProblemCode::Invalid)?);
                let keys = Keys::Learned(Learned::new(Kind::Any));
                Self { screen: Self::listen(0), keys, hear_as, most, ..area }
            }
            Request::InfraredSave(asked) => {
                if !asked.path.ends_with(REMOTE) {
                    return Err(ProblemCode::Invalid);
                }
                let mut learned = Learned::new(Kind::Any);
                let heard = Heard::Known(message(asked.protocol, asked.address, asked.command)?);
                let slot = learned.hear(0, heard).ok_or(ProblemCode::Failed)?;
                if let (Slot::More(at), Some(called)) = (slot, learned.typed(name(asked.button)?)) {
                    learned.call(at, called);
                }
                let (screen, keys) = (Screen::Asked(Asked::Add), Keys::Learned(learned));
                Self { screen, keys, ..of(asked.path)? }
            }
            Request::InfraredEdit(asked) => {
                Self { screen: Screen::Asked(Asked::Edit(edit(asked)?, asked.revision)), ..of(asked.path)? }
            }
            _ => return Err(ProblemCode::Unsupported),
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
