// SPDX-License-Identifier: GPL-3.0-only

//! The cable, the terminal, the remote control, and the program that leads the app.

use oxiflipper_kit::{
    Button, DiskIdentity, Endpoint, EndpointKind, Hardware, Leader, Led, MESSAGE, Mistake, Parity, Refusal,
    Request as Asked, SerialSettings, Session, SmartCard, Terminal, Usb, UsbClass, UsbInterface, UsbRole, Way,
    ccid::{Atr, Command, Status},
    hid::{Buttons, Keyboard, Lamps, Mouse, Report, Slots, UsbIdentity},
    terminal::{Held, Key, Pressed},
};

use crate::{
    Request,
    hardware::put_done,
    inside::{Shared, ask_with},
    wire::{Bad, Crosses, Reader, Writer, crosses_as, crosses_whole},
};

/// What an app wants from a computer, after a [`Request::Computer`]. The answer to each says first whether it was refused.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Computer<'a> {
    /// These are the calls of [`Usb`].
    Be(Role<'a>),
    Press(Report),
    /// The answer has how many of them there was room for, as a `u16`, as with every other that gives bytes.
    Send {
        channel: u8,
        bytes: &'a [u8],
    },
    Answer(Option<&'a [u8]>),
    PutCard(bool),
    AnswerCard {
        answer: &'a [u8],
        status: Status,
    },
    /// These are the calls of [`Terminal`].
    OpenTerminal(&'a str),
    Print(&'a str),
    TakeKeys,
    Done,
    /// These are the calls of [`Session`].
    OpenSession,
    Feed(&'a [u8]),
    /// The answer has the bytes, and at most so many.
    Take {
        most: u16,
    },
    /// These are the calls of [`Leader`]. None is that it went well.
    AnswerLeader(Option<Mistake<'a>>),
    SendLeader(&'a [u8]),
}

crosses_as!(Computer<'a> {
    0 => Be(role),
    1 => Press(report),
    2 => Send { channel, bytes },
    3 => Answer(answer),
    4 => PutCard(is_in),
    5 => AnswerCard { answer, status },
    6 => OpenTerminal(name),
    7 => Print(text),
    8 => TakeKeys,
    9 => Done,
    10 => OpenSession,
    11 => Feed(bytes),
    12 => Take { most },
    13 => AnswerLeader(mistake),
    14 => SendLeader(bytes),
});

/// How many bytes go at once. The rest of a [`Request`] has room beside that many.
const PIECE: usize = 960;
const _: () = assert!(MESSAGE <= PIECE, "a message to the program goes as one");
/// How many a [`Computer::Take`] brings at most.
const TAKEN: usize = 512;

/// What the device is to the computer. It is as long as its descriptors are, so it stays where it was written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role<'a> {
    Given(&'a UsbRole<'a>),
    /// Not one byte of it was looked at yet.
    Crossed(&'a [u8]),
}

/// The computer knows seven numbers beside that of the device itself, each in two directions.
const ENDPOINTS: usize = 14;
const INTERFACES: usize = 8;

impl<'a> Crosses<'a> for Role<'a> {
    fn write(&self, to: &mut Writer<'_>) {
        let role = match self {
            Self::Given(role) => role,
            Self::Crossed(bytes) => return to.put(*bytes),
        };
        to.put(0_u16);
        let start = to.length();
        match role {
            UsbRole::Controls(identity) => {
                to.put(0_u8);
                to.put(*identity);
            }
            UsbRole::Serial => to.put(1_u8),
            UsbRole::TwoSerials => to.put(2_u8),
            UsbRole::Disk { file, is_read_only, identity } => {
                to.put(3_u8);
                to.put(*file);
                to.put(*is_read_only);
                to.put(**identity);
            }
            UsbRole::Class(class) => {
                to.put(4_u8);
                put_class(to, class);
            }
            UsbRole::SmartCard(card) => {
                to.put(5_u8);
                to.put(**card);
            }
        }
        // A request is never as long as this could say.
        let [low, high, ..] = to.length().wrapping_sub(start).to_le_bytes();
        to.change(start.wrapping_sub(2), low);
        to.change(start.wrapping_sub(1), high);
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        from.take().map(Self::Crossed)
    }
}

fn put_class(to: &mut Writer<'_>, class: &UsbClass<'_>) {
    let UsbClass { identity, serial, version, class, interfaces } = *class;
    let endpoints: usize = interfaces.iter().map(|interface| interface.endpoints.len()).sum();
    if interfaces.len() > INTERFACES || endpoints > ENDPOINTS {
        to.refuse();
    }
    to.put(identity);
    to.put(serial);
    to.put(version);
    to.put(class);
    to.put(interfaces.len() as u8);
    for &UsbInterface { class, extra, report, endpoints, name, parts_after, is_for_winusb } in interfaces {
        to.put(class);
        to.put(extra);
        to.put(report);
        to.put(name);
        to.put(parts_after);
        to.put(is_for_winusb);
        to.many(endpoints, ENDPOINTS);
    }
}

impl Role<'_> {
    /// Puts it together for `act`, once all of it makes sense.
    fn lend<T>(self, act: impl FnOnce(UsbRole<'_>) -> T) -> Result<T, Bad> {
        let bytes = match self {
            Self::Given(role) => return Ok(act(*role)),
            Self::Crossed(bytes) => bytes,
        };
        let mut from = Reader::new(bytes);
        let role = match from.take::<u8>()? {
            0 => UsbRole::Controls(from.take()?),
            1 => UsbRole::Serial,
            2 => UsbRole::TwoSerials,
            3 => {
                let (file, is_read_only, identity) = (from.take()?, from.take()?, &from.take()?);
                from.finish()?;
                return Ok(act(UsbRole::Disk { file, is_read_only, identity }));
            }
            4 => return lend_class(from, act),
            5 => {
                let card = &from.take()?;
                from.finish()?;
                return Ok(act(UsbRole::SmartCard(card)));
            }
            _ => return Err(Bad),
        };
        from.finish()?;
        Ok(act(role))
    }
}

/// Apart from the rest, because it takes a few hundred bytes of the stack.
#[inline(never)]
fn lend_class<T>(mut from: Reader<'_>, act: impl FnOnce(UsbRole<'_>) -> T) -> Result<T, Bad> {
    let mut endpoints = [Endpoint::new(0, Way::ToComputer, EndpointKind::Bulk); ENDPOINTS];
    let mut interfaces = [UsbInterface::new([0; 3], &[], &[]); INTERFACES];
    let (identity, serial, version, class) = (from.take()?, from.take()?, from.take()?, from.take()?);
    let count = usize::from(from.take::<u8>()?);
    let interfaces = interfaces.get_mut(..count).ok_or(Bad)?;
    let mut free = &mut endpoints[..];
    for interface in &mut *interfaces {
        let (class, extra, report) = (from.take()?, from.take()?, from.take()?);
        let (name, parts_after, is_for_winusb) = (from.take()?, from.take()?, from.take()?);
        let count = usize::from(from.clone().take::<u8>()?);
        let (own, others) = core::mem::take(&mut free).split_at_mut_checked(count).ok_or(Bad)?;
        free = others;
        let endpoints = from.many(own)?;
        *interface = UsbInterface { class, extra, report, endpoints, name, parts_after, is_for_winusb };
    }
    from.finish()?;
    Ok(act(UsbRole::Class(&UsbClass { identity, serial, version, class, interfaces })))
}

crosses_whole!(Endpoint<'a> { number, way, kind, size, extra });

crosses_as!(Way { 0 => ToComputer, 1 => FromComputer });

crosses_as!(EndpointKind { 0 => Bulk, 1 => Interrupt { every } });

crosses_whole!(UsbIdentity { vendor, product, manufacturer, name });

crosses_whole!(DiskIdentity { usb, serial, maker, model, revision });

crosses_whole!(SmartCard { reader, hello });

impl Crosses<'_> for Atr {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.bytes());
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        Self::read(from.take()?).map_err(|_| Bad)
    }
}

impl Crosses<'_> for Status {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.0);
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        from.take().map(Self)
    }
}

crosses_as!(Report { 0 => Keyboard(keyboard), 1 => Mouse(mouse), 2 => Media(keys) });

crosses_whole!(Keyboard { modifiers, keys });

crosses_whole!(Mouse { buttons, x, y, wheel });

impl Crosses<'_> for Buttons {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.bits());
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        from.take().map(Self::new)
    }
}

impl<'a, T: Crosses<'a> + Copy + PartialEq, const N: usize> Crosses<'a> for Slots<T, N> {
    fn write(&self, to: &mut Writer<'_>) {
        self.places().iter().for_each(|place| place.write(to));
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let mut places = [None; N];
        for place in &mut places {
            *place = from.take()?;
        }
        Ok(Self::of(places))
    }
}

crosses_whole!(Lamps { num_lock, caps_lock, scroll_lock });

crosses_whole!(SerialSettings { baud, parity, has_two_stops, is_swapped });

crosses_as!(Parity { 0 => None, 1 => Even, 2 => Odd });

crosses_whole!(Asked { kind, request, value, index, length });

crosses_whole!(Command<'a> { class, instruction, parameters, data, expects });

crosses_whole!(Pressed { key, held });

crosses_whole!(Held { shift, alt, ctrl, meta });

crosses_as!(Key {
    0 => Letter(letter),
    1 => Enter,
    2 => Tab,
    3 => Escape,
    4 => Backspace,
    5 => Insert,
    6 => Delete,
    7 => Up,
    8 => Down,
    9 => Left,
    10 => Right,
    11 => Home,
    12 => End,
    13 => PageUp,
    14 => PageDown,
    15 => Function(number),
    16 => Unknown,
});

crosses_as!(Led<'a> { 0 => Open(file), 1 => Press(button), 2 => Release, 3 => Tap(button), 4 => Bytes(bytes) });

crosses_as!(Button<'a> { 0 => Named(name), 1 => At(number) });

crosses_whole!(Mistake<'a> { code, text });

impl Computer<'_> {
    /// Does it, and writes the answer.
    pub(crate) fn serve(self, hardware: &mut dyn Hardware, to: &mut Writer<'_>) -> Result<(), Bad> {
        let done = match self {
            Self::Be(role) => role.lend(|role| hardware.usb().be(role))?,
            Self::Press(report) => hardware.usb().press(report),
            Self::Send { channel, bytes } => return put_count(to, hardware.usb().send(channel, bytes)),
            Self::Answer(answer) => hardware.usb().answer(answer),
            Self::PutCard(is_in) => hardware.usb().put_card(is_in),
            Self::AnswerCard { answer, status } => hardware.usb().answer_card(answer, status),
            Self::OpenTerminal(name) => hardware.terminal().open(name),
            Self::Print(text) => return put_count(to, hardware.terminal().print(text)),
            Self::TakeKeys => hardware.terminal().take_keys(),
            Self::Done => hardware.terminal().done(),
            Self::OpenSession => hardware.session().open(),
            Self::Feed(bytes) => return put_count(to, hardware.session().feed(bytes)),
            Self::Take { most } => {
                let mut bytes = [0; TAKEN];
                let bytes = &mut bytes[..usize::from(most).min(TAKEN)];
                let taken = hardware.session().take(bytes);
                put_done(to, taken.map(drop));
                to.put(bytes.get(..taken.unwrap_or(0)).unwrap_or_default());
                return Ok(());
            }
            Self::AnswerLeader(mistake) => hardware.leader().answer(mistake.map_or(Ok(()), Err)),
            Self::SendLeader(bytes) => hardware.leader().send(bytes),
        };
        put_done(to, done);
        Ok(())
    }
}

fn put_count(to: &mut Writer<'_>, taken: Result<usize, Refusal>) -> Result<(), Bad> {
    put_done(to, taken.map(drop));
    // A request has no more bytes than that.
    to.put(taken.unwrap_or(0) as u16);
    Ok(())
}

/// These parts, on the other side of the wall.
pub(crate) struct Far<'a, 'f>(pub &'a Shared<'f>);

impl Far<'_, '_> {
    /// Asks for this, and has `take` read what comes after the yes. Nothing comes of it while a call of
    /// [`Files`](oxiflipper_kit::Files) runs: the desk has what that one is about.
    fn ask<T>(
        &mut self,
        request: Computer<'_>,
        take: impl FnOnce(&mut Reader<'_>) -> Result<T, Bad>,
    ) -> Result<T, Refusal> {
        let mut firmware = self.0.try_borrow_mut().map_err(|_| Refusal::NotPossible)?;
        // It is refused here when it is longer than it may be.
        let mut answer =
            ask_with(&mut **firmware, Request::Computer, |to| to.put(request)).map_err(|_| Refusal::NotPossible)?;
        match answer.take() {
            Ok(None) => take(&mut answer).map_err(|Bad| Refusal::Damaged),
            Ok(Some(refusal)) => Err(refusal),
            Err(Bad) => Err(Refusal::Damaged),
        }
    }

    fn act(&mut self, request: Computer<'_>) -> Result<(), Refusal> {
        self.ask(request, |_| Ok(()))
    }

    /// Gives a piece, and says whether all of it was taken.
    fn give(&mut self, request: Computer<'_>, piece: &[u8], done: &mut usize) -> Result<bool, Refusal> {
        let count = self.ask(request, |answer| answer.take::<u16>())?;
        let count = piece.len().min(count.into());
        *done += count;
        Ok(count == piece.len())
    }

    /// Gives all of it, one piece after the other, until one does not fit. What went before a refusal went.
    fn give_all<'b>(
        &mut self,
        mut left: &'b [u8],
        request: impl Fn(&'b [u8]) -> Computer<'b>,
    ) -> Result<usize, Refusal> {
        let mut done = 0;
        loop {
            let (piece, others) = left.split_at(left.len().min(PIECE));
            match self.give(request(piece), piece, &mut done) {
                Ok(true) if !others.is_empty() => left = others,
                Err(refusal) if done == 0 => return Err(refusal),
                _ => return Ok(done),
            }
        }
    }
}

impl Usb for Far<'_, '_> {
    fn be(&mut self, role: UsbRole<'_>) -> Result<(), Refusal> {
        self.act(Computer::Be(Role::Given(&role)))
    }

    fn press(&mut self, report: Report) -> Result<(), Refusal> {
        self.act(Computer::Press(report))
    }

    fn send(&mut self, channel: u8, bytes: &[u8]) -> Result<usize, Refusal> {
        self.give_all(bytes, |bytes| Computer::Send { channel, bytes })
    }

    fn answer(&mut self, answer: Option<&[u8]>) -> Result<(), Refusal> {
        self.act(Computer::Answer(answer))
    }

    fn put_card(&mut self, is_in: bool) -> Result<(), Refusal> {
        self.act(Computer::PutCard(is_in))
    }

    fn answer_card(&mut self, answer: &[u8], status: Status) -> Result<(), Refusal> {
        self.act(Computer::AnswerCard { answer, status })
    }
}

impl Terminal for Far<'_, '_> {
    fn open(&mut self, name: &str) -> Result<(), Refusal> {
        self.act(Computer::OpenTerminal(name))
    }

    fn print(&mut self, text: &str) -> Result<usize, Refusal> {
        let mut done = 0;
        loop {
            let left = &text[done..];
            let piece = &left[..left.floor_char_boundary(PIECE)];
            match self.give(Computer::Print(piece), piece.as_bytes(), &mut done) {
                Ok(true) if done < text.len() => {}
                Err(refusal) if done == 0 => return Err(refusal),
                // The next one begins with a whole letter, whatever the firmware says.
                _ => return Ok(text.floor_char_boundary(done)),
            }
        }
    }

    fn take_keys(&mut self) -> Result<(), Refusal> {
        self.act(Computer::TakeKeys)
    }

    fn done(&mut self) -> Result<(), Refusal> {
        self.act(Computer::Done)
    }
}

impl Session for Far<'_, '_> {
    fn open(&mut self) -> Result<(), Refusal> {
        self.act(Computer::OpenSession)
    }

    fn feed(&mut self, bytes: &[u8]) -> Result<usize, Refusal> {
        self.give_all(bytes, Computer::Feed)
    }

    fn take(&mut self, into: &mut [u8]) -> Result<usize, Refusal> {
        let mut done = 0;
        while done < into.len() {
            let room = &mut into[done..];
            let most = room.len().min(TAKEN);
            let taken = self.ask(Computer::Take { most: most as u16 }, |answer| {
                let bytes: &[u8] = answer.take()?;
                room[..most].get_mut(..bytes.len()).ok_or(Bad)?.copy_from_slice(bytes);
                Ok(bytes.len())
            });
            match taken {
                Ok(count) => done += count,
                Err(refusal) if done == 0 => return Err(refusal),
                Err(_) => break,
            }
            if taken != Ok(most) {
                break;
            }
        }
        Ok(done)
    }
}

impl Leader for Far<'_, '_> {
    fn answer(&mut self, answer: Result<(), Mistake<'_>>) -> Result<(), Refusal> {
        self.act(Computer::AnswerLeader(answer.err()))
    }

    fn send(&mut self, bytes: &[u8]) -> Result<(), Refusal> {
        self.act(Computer::SendLeader(bytes))
    }
}
