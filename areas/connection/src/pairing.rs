// SPDX-License-Identifier: GPL-3.0-only

//! From what the radio says of a pairing to the screens for it, whatever is open by then: a list, a keyboard, or a script
//! that waits for just this computer.

use oxiflipper_ports::PEER_NAME;
use oxiflipper_ui::{App, Reply, Shell};

use crate::Coming;

/// How it is with the phone or the computer at the other end of the radio. Its name is what it calls itself, and empty
/// when it did not say.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Link<'a> {
    /// Nobody is there, or somebody who proved nothing yet.
    Nobody,
    /// The person types this code on the other side.
    ShowsCode { name: &'a str, code: u32 },
    /// The person says whether the other side shows the same.
    ComparesCodes { name: &'a str, code: u32 },
    /// It is in.
    Paired { name: &'a str },
    /// The last one tried and is not in.
    NotPaired,
    /// The same, because the list of pairings is full.
    NoRoom,
}

/// What the person said to it, for the radio.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answer {
    /// Whether both sides show the same code.
    IsTheSame(bool),
    /// They gave up while the code was there, so whoever wanted it goes.
    Ends,
}

/// The pairing that goes on. Whoever has the shell and the radio calls [`Pairing::follow`] as often as it looks at the
/// keys.
#[derive(Default)]
pub struct Pairing {
    on: Option<On>,
    /// The number of the screen that is there for it, or for how the last one ended.
    number: Option<u32>,
}

struct On {
    code: u32,
    is_compared: bool,
    is_refused: bool,
    /// The screen that was there waits for this one, and says itself that it came.
    is_waited_for: bool,
}

impl Pairing {
    /// Brings the screen for how the radio is, takes the one away whose time is over, and gives what the person said, once.
    pub fn follow<A: App>(&mut self, shell: &mut Shell<A>, link: Link<'_>) -> Option<Answer> {
        match link {
            Link::Nobody => _ = self.ends(shell),
            Link::ShowsCode { name, code } => self.shows(shell, name, code, false),
            Link::ComparesCodes { name, code } => self.shows(shell, name, code, true),
            Link::Paired { name } => {
                if self.ends(shell).is_some_and(|on| !on.is_waited_for) {
                    self.says(shell, Coming::Paired { name: whole(name) });
                }
            }
            Link::NotPaired | Link::NoRoom => {
                if self.ends(shell).is_some_and(|on| !on.is_refused) {
                    self.says(shell, if link == Link::NoRoom { Coming::NoRoom } else { Coming::NotPaired });
                }
            }
        }
        let (_, reply) = shell.reply(|number| self.number == Some(number))?;
        self.number = None;
        let on = self.on.as_mut()?;
        on.is_refused = !matches!(reply, Reply::Yes(_));
        Some(if on.is_compared { Answer::IsTheSame(!on.is_refused) } else { Answer::Ends })
    }

    fn shows<A: App>(&mut self, shell: &mut Shell<A>, name: &str, code: u32, is_compared: bool) {
        if self.on.as_ref().is_some_and(|on| (on.code, on.is_compared) == (code, is_compared)) {
            return;
        }
        // The one before is old, and so is that it did not work.
        self.ends(shell);
        let name = whole(name);
        self.says(shell, if is_compared { Coming::Compare { name, code } } else { Coming::Code { name, code } });
        // With too many that wait already it comes the next time.
        if self.number.is_some() {
            let is_waited_for = shell.app().nature().is_meeting;
            self.on = Some(On { code, is_compared, is_refused: false, is_waited_for });
        }
    }

    /// Nobody waits for what is on the display any more.
    fn ends<A: App>(&mut self, shell: &mut Shell<A>) -> Option<On> {
        let on = self.on.take();
        if on.is_some()
            && let Some(number) = self.number.take()
        {
            shell.withdraw(number);
        }
        on
    }

    fn says<A: App>(&mut self, shell: &mut Shell<A>, coming: Coming<'_>) {
        if let Some(number) = self.number.take() {
            shell.withdraw(number);
        }
        self.number = coming.arrival().and_then(|arrival| shell.come(arrival).ok());
    }
}

/// The code matters more than half a name.
fn whole(name: &str) -> &str {
    if name.len() > PEER_NAME { "" } else { name }
}
