// SPDX-License-Identifier: GPL-3.0-only

use core::{
    pin::Pin,
    task::{Context, Poll},
};

use embassy_time::{Duration, Timer};
use oxiflipper_ccid::{Command, Status};
use oxiflipper_design::Line;
use oxiflipper_hid::Report;
use oxiflipper_kit::{
    Ban, By, CARD_ANSWER, DiskIdentity, Ending, Leaves, Missing, Nature, News, Parity, Part, Refusal, Request, Right,
    SerialSettings, Trouble, Usb, UsbRole,
};
use oxiflipper_ports::disk::{self, End, Image};
use oxiflipper_storage::Error;
use oxiflipper_usb::{CardHeard, Heard, PIECE, ParityType, State, StopBits, User, Wanted};

use crate::{Allowed, Cable, Role};

/// How often an app hears how far a disk is. A starting point.
const OFTEN: Duration = Duration::from_millis(250);

/// The cable in the hands of the app that is open. There is one of it for each time that an app is.
pub struct AppCable<C: Cable> {
    cable: C,
    allowed: Allowed,
    takes_over: bool,
    is: Option<Is>,
    /// The app heard that a computer is there, and that it sleeps.
    is_there: bool,
    is_asleep: bool,
    /// What the app heard last of a disk, and when it may hear of it again.
    disk: Option<disk::State>,
    rest: Option<Timer>,
    ended: Option<Ending>,
    piece: [u8; PIECE],
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Is {
    Controls,
    Ports { count: u8 },
    Own,
    Disk,
    Card,
}

/// Something that the app hears. The bytes are in the piece.
enum Told {
    News(News<'static>),
    Bytes(u8, usize),
    Request(Request, usize),
    Card(Command<'static>, usize),
}

impl<C: Cable> AppCable<C> {
    pub const fn new(cable: C, allowed: Allowed) -> Self {
        Self {
            cable,
            allowed,
            takes_over: false,
            is: None,
            is_there: false,
            is_asleep: false,
            disk: None,
            rest: None,
            ended: None,
            piece: [0; _],
        }
    }

    pub const fn cable(&mut self) -> &mut C {
        &mut self.cable
    }

    /// Before the app hears of anything: whether that is a key whose action `sends` on the picture.
    pub const fn set_key(&mut self, sends: bool) {
        self.allowed.set_key(sends);
    }

    pub fn set_locked(&mut self, is_locked: bool) {
        if is_locked {
            self.leave(Leaves::Lock);
        }
        self.allowed.set_locked(is_locked);
    }

    /// Who has to be asked about before the app gets the cable, when a [`be`](Usb::be) was refused because of them.
    pub fn in_the_way(&self) -> Option<User> {
        self.cable.user().filter(|_| self.is.is_none())
    }

    /// The person said yes to that. It is for the next time that the app wants the cable, and no more.
    pub const fn take_over(&mut self) {
        self.takes_over = true;
    }

    /// The person does something that ends what they have to watch. The news say that it ended.
    pub fn leave(&mut self, how: Leaves) {
        if self.is.is_some_and(|is| nature_of(is).ends_with(how)) {
            self.end(Some(Ending::Stopped));
        }
    }

    /// Whether the device sends something that the person has to see and can end with Back.
    pub fn is_sending(&self) -> bool {
        self.is == Some(Is::Controls)
    }

    /// [`Hardware::stop`](oxiflipper_kit::Hardware::stop) for [`Part::Usb`]. No news comes of it.
    pub fn stop(&mut self) {
        self.end(None);
    }

    fn end(&mut self, how: Option<Ending>) {
        if let Some(is) = self.is.take() {
            // By now the reader may be somebody else's, with another card in it.
            if is == Is::Card && self.cable.state() != State::Lost {
                self.cable.cards().remove();
            }
            self.cable.end();
        }
        (self.is_there, self.is_asleep, self.disk, self.rest) = (false, false, None, None);
        self.ended = how;
    }

    /// What the app hears next.
    pub fn poll_news(&mut self, cx: &mut Context<'_>) -> Poll<News<'_>> {
        self.next(cx).map(|told| {
            let bytes = |length: usize| self.piece.get(..length).unwrap_or_default();
            match told {
                Told::News(news) => news,
                Told::Bytes(channel, length) => News::Bytes(Part::Usb, channel, bytes(length)),
                Told::Request(request, length) => News::Request(request, bytes(length)),
                Told::Card(command, length) => News::CardAsked(Command { data: bytes(length), ..command }),
            }
        })
    }

    fn next(&mut self, cx: &mut Context<'_>) -> Poll<Told> {
        let told = match self.is {
            None => Poll::Pending,
            Some(Is::Controls | Is::Ports { .. } | Is::Own) => self.hear_desk(cx),
            Some(Is::Disk) => self.hear_disk(cx),
            Some(Is::Card) => self.hear_card(cx),
        };
        if told.is_ready() {
            return told;
        }
        self.ended.take().map_or(Poll::Pending, |how| Poll::Ready(Told::News(News::Ended(Part::Usb, how))))
    }

    /// Whether the cable still is the app's. All that came before that it is not is told first.
    fn stands(&mut self, cx: &mut Context<'_>) -> State {
        let mut state = self.cable.state();
        while let Poll::Ready(other) = self.cable.poll_state(cx, state) {
            state = other;
        }
        if matches!(state, State::Lost | State::Over) {
            self.end(Some(Ending::Refused(Refusal::InUse(By::Other))));
        }
        state
    }

    fn hear_desk(&mut self, cx: &mut Context<'_>) -> Poll<Told> {
        let heard = match self.cable.desk() {
            Some(desk) => desk.poll_heard(cx, &mut self.piece),
            None => Poll::Pending,
        };
        let Poll::Ready(heard) = heard else {
            self.stands(cx);
            return Poll::Pending;
        };
        Poll::Ready(match heard {
            Heard::IsThere(is_there) => {
                self.is_there = is_there;
                Told::News(News::Connected(Part::Usb, is_there))
            }
            Heard::IsAsleep(is_asleep) => Told::News(News::Asleep(Part::Usb, is_asleep)),
            Heard::Bytes { channel, length } => Told::Bytes(channel, length),
            Heard::Room(channel) => Told::News(News::Room(Part::Usb, channel)),
            Heard::Request { setup: [kind, request, value @ .., high, low, more, most], length } => {
                let value = u16::from_le_bytes(value);
                let index = u16::from_le_bytes([high, low]);
                let wanted = u16::from_le_bytes([more, most]);
                Told::Request(Request { kind, request, value, index, length: wanted }, length)
            }
            Heard::Lamps(lamps) => Told::News(News::Lamps(lamps)),
            Heard::Port(channel, wanted) => Told::News(port(channel, wanted)),
        })
    }

    fn hear_disk(&mut self, cx: &mut Context<'_>) -> Poll<Told> {
        let is_resting = self.rest.as_mut().is_some_and(|rest| Pin::new(rest).poll(cx).is_pending());
        let Poll::Ready(state) = self.cable.poll_disk(cx, self.disk) else { return Poll::Pending };
        let news = match state {
            disk::State::Over(end) => {
                self.end(Some(ending(end)));
                return Poll::Pending;
            }
            disk::State::Out(_) if !self.is_there => {
                self.is_there = true;
                News::Connected(Part::Usb, true)
            }
            disk::State::Out(_) if self.is_asleep => {
                self.is_asleep = false;
                News::Asleep(Part::Usb, false)
            }
            disk::State::Out(_) if is_resting => return Poll::Pending,
            disk::State::Out(disk::Passed { read, written }) => {
                (self.disk, self.rest) = (Some(state), Some(Timer::after(OFTEN)));
                News::Disk { read, written }
            }
            disk::State::NoCable | disk::State::Waits | disk::State::NoRoom => {
                self.disk = Some(state);
                if !self.is_there || self.is_asleep {
                    // Nobody has to hear of it, and this waits for the next one.
                    return self.hear_disk(cx);
                }
                self.is_asleep = true;
                News::Asleep(Part::Usb, true)
            }
        };
        Poll::Ready(Told::News(news))
    }

    fn lend(&mut self, file: &str, is_read_only: bool, identity: &DiskIdentity) -> Result<(), Refusal> {
        let mut whole = Line::default();
        let path = self.cable.image(file, is_read_only, &mut whole).map_err(|trouble| match trouble {
            Trouble::NotAllowed if is_read_only => Refusal::NotAllowed(Ban::Right(Right::AllFiles)),
            Trouble::NotAllowed => Refusal::NotAllowed(Ban::Right(Right::Write)),
            _ => Refusal::Missing(Missing::File),
        })?;
        // Without one of its own, two files are two disks to the computer.
        let identity = Some(identity).filter(|identity| **identity != DiskIdentity::default());
        self.stop();
        self.cable.lend(&Image { path, is_read_only, identity }, core::mem::take(&mut self.takes_over))
    }

    fn hear_card(&mut self, cx: &mut Context<'_>) -> Poll<Told> {
        let is_there = self.stands(cx) == State::Here;
        if self.is.is_none() {
            return Poll::Pending;
        }
        if is_there != self.is_there {
            self.is_there = is_there;
            return Poll::Ready(Told::News(News::Connected(Part::Usb, is_there)));
        }
        self.cable.cards().poll_heard(cx, &mut self.piece).map(|heard| match heard {
            CardHeard::TurnedOn => Told::News(News::CardOn),
            CardHeard::Asked(command) => Told::Card(Command { data: &[], ..command }, command.data.len()),
        })
    }

    /// The desk, when there is a computer behind it.
    fn desk_of(&self, is_it: impl FnOnce(Is) -> bool) -> Result<&oxiflipper_usb::Desk, Refusal> {
        let desk = self.cable.desk().filter(|_| self.is.is_some_and(is_it)).ok_or(Refusal::NotAllowed(Ban::Key))?;
        if self.is_there { Ok(desk) } else { Err(Refusal::Missing(Missing::Computer)) }
    }

    fn card(&self) -> Result<&oxiflipper_usb::Cards, Refusal> {
        if self.is == Some(Is::Card) { Ok(self.cable.cards()) } else { Err(Refusal::NotAllowed(Ban::Key)) }
    }
}

const fn nature_of(is: Is) -> Nature {
    match is {
        Is::Controls => Nature::Sends,
        Is::Ports { .. } | Is::Own | Is::Disk | Is::Card => Nature::Serves,
    }
}

fn port(channel: u8, wanted: Wanted) -> News<'static> {
    let Wanted { coding, is_ready, asks_to_send } = wanted;
    let settings = SerialSettings {
        baud: coding.data_rate(),
        // A wire of the device knows no other.
        parity: match coding.parity_type() {
            ParityType::Even => Parity::Even,
            ParityType::Odd => Parity::Odd,
            ParityType::None | ParityType::Mark | ParityType::Space => Parity::None,
        },
        has_two_stops: matches!(coding.stop_bits(), StopBits::Two),
        is_swapped: false,
    };
    News::Port { channel, settings, is_open: is_ready, is_asking: asks_to_send }
}

const fn ending(end: End) -> Ending {
    Ending::Refused(match end {
        End::Ejected => return Ending::Whole,
        End::Stopped => return Ending::Stopped,
        End::Unplugged => Refusal::Missing(Missing::Computer),
        End::Taken | End::File(Error::InUse) => Refusal::InUse(By::Other),
        End::Empty | End::File(_) => Refusal::Missing(Missing::File),
    })
}

impl<C: Cable> Usb for AppCable<C> {
    fn be(&mut self, role: UsbRole<'_>) -> Result<(), Refusal> {
        let is = match role {
            UsbRole::Controls(_) => Is::Controls,
            UsbRole::Serial => Is::Ports { count: 1 },
            UsbRole::TwoSerials => Is::Ports { count: 2 },
            UsbRole::Disk { .. } => Is::Disk,
            UsbRole::Class(_) => Is::Own,
            UsbRole::SmartCard(_) => Is::Card,
        };
        self.allowed.check(role.right(), nature_of(is))?;
        let role = match role {
            UsbRole::Controls(identity) => Role::Controls(identity),
            UsbRole::Serial => Role::Ports { is_two: false },
            UsbRole::TwoSerials => Role::Ports { is_two: true },
            UsbRole::Class(class) => Role::Own(class),
            UsbRole::SmartCard(card) => Role::Card(card.reader, card.hello),
            UsbRole::Disk { file, is_read_only, identity } => {
                self.lend(file, is_read_only, identity)?;
                self.is = Some(is);
                return Ok(());
            }
        };
        self.stop();
        self.cable.begin(role, core::mem::take(&mut self.takes_over))?;
        if let Role::Card(_, hello) = role {
            self.cable.cards().insert(hello);
        }
        self.is = Some(is);
        Ok(())
    }

    fn press(&mut self, report: Report) -> Result<(), Refusal> {
        self.desk_of(|is| is == Is::Controls)?.press(report);
        Ok(())
    }

    fn send(&mut self, channel: u8, bytes: &[u8]) -> Result<usize, Refusal> {
        let desk = self.desk_of(|is| matches!(is, Is::Own | Is::Ports { .. }))?;
        desk.send(channel, bytes).ok_or(Refusal::NotPossible)
    }

    fn answer(&mut self, answer: Option<&[u8]>) -> Result<(), Refusal> {
        let desk = self.cable.desk().filter(|_| self.is == Some(Is::Own)).ok_or(Refusal::NotAllowed(Ban::Key))?;
        if desk.answer(answer) { Ok(()) } else { Err(Refusal::NotPossible) }
    }

    fn put_card(&mut self, is_in: bool) -> Result<(), Refusal> {
        self.card()?.put(is_in);
        Ok(())
    }

    fn answer_card(&mut self, answer: &[u8], status: Status) -> Result<(), Refusal> {
        let cards = self.card()?;
        if !cards.is_waiting() || answer.len() > CARD_ANSWER {
            return Err(Refusal::NotPossible);
        }
        cards.answer_with(answer, status);
        Ok(())
    }
}

impl<C: Cable> Drop for AppCable<C> {
    fn drop(&mut self) {
        self.stop();
    }
}
