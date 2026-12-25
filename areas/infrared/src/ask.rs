// SPDX-License-Identifier: GPL-3.0-only

//! What a program asks for by the name of an operation.

use oxiflipper_design::{Line, Text};
use oxiflipper_infrared::{Message, Protocol};
use oxiflipper_protocol::oxi::{InfraredEdit, InfraredEditChange, InfraredListenHearAs, ProblemCode, Request};

use crate::{
    Gave, Infrared, Options, REMOTE,
    button::Kind,
    keys::{Heard, Keys, Learned, Mark, Names, Slot},
    screen::{Asked, Goal, Screen},
    work::{Edit, HearAs, ROWS, What, Which},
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

impl Infrared {
    pub fn asked(request: &Request<'_>, options: &Options) -> Result<Self> {
        let of = |path| Ok(Self::of(whole(path, ProblemCode::Invalid)?, Goal::Leave).with(options));
        let operation = request.operation();
        let gave = Gave { operation, ..Gave::default() };
        let area = match request {
            Request::SignalSend(asked) => {
                let area = of(asked.path)?;
                let what = What::Named { path: area.path.clone(), name: whole(asked.button, ProblemCode::NotFound)? };
                Self { screen: Screen::Sending { what, times: asked.times.max(1) }, ..area }
            }
            Request::InfraredFacts(asked) => {
                let name = whole(asked.button, ProblemCode::NotFound)?;
                Self { screen: Screen::Asked(Asked::List { name, from: asked.from }), ..of(asked.path)? }
            }
            Request::InfraredSend(asked) => {
                let what = What::Message(message(asked.protocol, asked.address, asked.command)?);
                Self { screen: Screen::Sending { what, times: asked.times.max(1) }, ..of("")? }
            }
            Request::InfraredTry(asked) => {
                let mut names = Names::default();
                // Nobody counted them.
                names.push(name(asked.button)?, Mark::Group(0));
                let from = asked.from.max(1);
                let screen = Screen::Trying { at: 0, from, sent: from - 1 };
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
                Self { screen: Screen::Asked(Asked::Edit(edit(asked)?)), ..of(asked.path)? }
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
