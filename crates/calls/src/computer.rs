// SPDX-License-Identifier: GPL-3.0-only

//! The cable, the terminal, the remote control, and the program that leads the app.

use oxiflipper_kit::{
    App, Button, DiskIdentity, Endpoint, EndpointKind, Hardware, Led, Mistake, News, Refusal, Request as Asked, Right,
    Rights, SerialSettings, SmartCard, UsbClass, UsbInterface, UsbRole, Way,
    ccid::{Atr, Command, Status},
    hid::{Report, UsbIdentity},
    terminal::{Held, Key, Pressed},
};

use crate::{
    hardware::ROW,
    wire::{Bad, Crosses, Reader, Writer, crosses_as, crosses_whole},
};

/// What an app asks of the cable, the terminal, the remote control and the program that leads it. The answer has nothing
/// more where nothing is said here.
///
/// It goes right after a [`Request::Computer`](crate::Request::Computer).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Computer<'a> {
    /// These are the calls of [`Usb`](oxiflipper_kit::Usb).
    Be(UsbRoleBytes<'a>),
    Press(Report),
    /// The answer has how many there was room for, as a `u16`. It is the same with [`Self::Print`] and [`Self::Feed`].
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
    /// These are the calls of [`Terminal`](oxiflipper_kit::Terminal).
    OpenTerminal(&'a str),
    Print(&'a str),
    TakeKeys,
    Done,
    /// These are the calls of [`Session`](oxiflipper_kit::Session).
    OpenSession,
    Feed(&'a [u8]),
    /// The answer has the bytes, at most so many and never more than a row.
    Take {
        most: u16,
    },
    /// These are the calls of [`Leader`](oxiflipper_kit::Leader). None is that it went well.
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

/// Does it, and writes what the answer has besides, as whoever has the drivers answers an app.
pub fn answer_computer(hardware: &mut dyn Hardware, ask: Computer<'_>, to: &mut Writer<'_>) -> Result<(), Refusal> {
    // A request is never longer than these numbers could say.
    let taken = match ask {
        Computer::Be(role) => return role.read(|role| hardware.usb().be(role)).unwrap_or(Err(Refusal::NotPossible)),
        Computer::Press(report) => return hardware.usb().press(report),
        Computer::Send { channel, bytes } => hardware.usb().send(channel, bytes)?,
        Computer::Answer(answer) => return hardware.usb().answer(answer),
        Computer::PutCard(is_in) => return hardware.usb().put_card(is_in),
        Computer::AnswerCard { answer, status } => return hardware.usb().answer_card(answer, status),
        Computer::OpenTerminal(name) => return hardware.terminal().open(name),
        Computer::Print(text) => hardware.terminal().print(text)?,
        Computer::TakeKeys => return hardware.terminal().take_keys(),
        Computer::Done => return hardware.terminal().done(),
        Computer::OpenSession => return hardware.session().open(),
        Computer::Feed(bytes) => hardware.session().feed(bytes)?,
        Computer::Take { most } => {
            let mut bytes = [0; ROW];
            let count = hardware.session().take(&mut bytes[..usize::from(most).min(ROW)])?;
            to.put(bytes.get(..count).ok_or(Refusal::Broken)?);
            return Ok(());
        }
        Computer::AnswerLeader(mistake) => return hardware.leader().answer(mistake.map_or(Ok(()), Err)),
        Computer::SendLeader(bytes) => return hardware.leader().send(bytes),
    };
    to.put(taken as u16);
    Ok(())
}

/// What comes of all that. It is behind a [`Told::Computer`](crate::Told::Computer).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ComputerNews<'a> {
    Port {
        channel: u8,
        settings: SerialSettings,
        is_open: bool,
        is_asking: bool,
    },
    Disk {
        read: u64,
        written: u64,
    },
    /// At most as many bytes as one row has, and so it is with the line.
    Request(Asked, &'a [u8]),
    CardOn,
    CardAsked(Command<'a>),
    Command(&'a str),
    Interrupted,
    Key(Pressed),
    Waiting,
    /// At most [`LONG`] bytes.
    Led(Led<'a>),
}

/// How much the program that leads an app gives it at once, and how long a line in the terminal can be.
pub(crate) const LONG: usize = 1024;

crosses_as!(ComputerNews<'a> {
    0 => Port { channel, settings, is_open, is_asking },
    1 => Disk { read, written },
    2 => Request(request, bytes),
    3 => CardOn,
    4 => CardAsked(command),
    5 => Command(line),
    6 => Interrupted,
    7 => Key(pressed),
    8 => Waiting,
    9 => Led(led),
});

impl<'a> ComputerNews<'a> {
    /// The rights with which any of it comes. The program that leads an app needs none.
    pub const RIGHTS: Rights =
        Rights::NONE.with(Right::Keyboard).with(Right::Accessory).with(Right::Terminal).with(Right::Remote);

    /// None is that it is about something else, or too long.
    pub fn of(news: News<'a>) -> Option<Self> {
        Some(match news {
            News::Port { channel, settings, is_open, is_asking } => {
                Self::Port { channel, settings, is_open, is_asking }
            }
            News::Disk { read, written } => Self::Disk { read, written },
            News::Request(request, bytes) if bytes.len() <= ROW => Self::Request(request, bytes),
            News::CardOn => Self::CardOn,
            News::CardAsked(command) if command.data.len() <= ROW => Self::CardAsked(command),
            News::Command(line) if line.len() <= LONG => Self::Command(line),
            News::Interrupted => Self::Interrupted,
            News::Key(pressed) => Self::Key(pressed),
            News::Waiting => Self::Waiting,
            News::Led(Led::Bytes(bytes)) if bytes.len() > LONG => return None,
            News::Led(led) => Self::Led(led),
            _ => return None,
        })
    }

    /// Gives it as an app hears it. None is that it is for one that a program leads, which this one is not.
    pub(crate) fn tell<A: App, T>(self, hear: impl FnOnce(News<'_>) -> T) -> Option<T> {
        Some(match self {
            Self::Port { channel, settings, is_open, is_asking } => {
                hear(News::Port { channel, settings, is_open, is_asking })
            }
            Self::Disk { read, written } => hear(News::Disk { read, written }),
            Self::Request(request, bytes) => hear(News::Request(request, bytes)),
            Self::CardOn => hear(News::CardOn),
            Self::CardAsked(command) => hear(News::CardAsked(command)),
            Self::Command(line) => hear(News::Command(line)),
            Self::Interrupted => hear(News::Interrupted),
            Self::Key(pressed) => hear(News::Key(pressed)),
            Self::Waiting => hear(News::Waiting),
            Self::Led(led) if A::IS_LED => hear(News::Led(led)),
            Self::Led(_) => return None,
        })
    }
}

/// What the device is to the computer. It is as long as its descriptors are, so it stays where it was written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UsbRoleBytes<'a> {
    Given(&'a UsbRole<'a>),
    Crossed(&'a [u8]),
}

const DISK: u8 = 3;

impl<'a> Crosses<'a> for UsbRoleBytes<'a> {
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
                to.put(DISK);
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
        let role = Self::Crossed(from.take()?);
        role.read(|_| ()).map(|()| role)
    }
}

fn put_class(to: &mut Writer<'_>, class: &UsbClass<'_>) {
    let UsbClass { identity, serial, version, class, interfaces } = *class;
    let endpoints: usize = interfaces.iter().map(|interface| interface.endpoints.len()).sum();
    if interfaces.len() > UsbClass::INTERFACES || endpoints > UsbClass::ENDPOINTS {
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
        to.many(endpoints, UsbClass::ENDPOINTS);
    }
}

impl<'a> UsbRoleBytes<'a> {
    /// The file of a disk, and what else is said of it.
    pub fn disk(self) -> Option<(&'a str, bool, DiskIdentity)> {
        let bytes = match self {
            Self::Given(UsbRole::Disk { file, is_read_only, identity }) => {
                return Some((file, *is_read_only, **identity));
            }
            Self::Given(_) => return None,
            Self::Crossed(bytes) => bytes,
        };
        let mut from = Reader::new(bytes);
        match from.take::<u8>() {
            Ok(DISK) => Some((from.take().ok()?, from.take().ok()?, from.take().ok()?)),
            _ => None,
        }
    }

    pub fn read<T>(self, hear: impl FnOnce(UsbRole<'_>) -> T) -> Result<T, Bad> {
        let bytes = match self {
            Self::Given(role) => return Ok(hear(*role)),
            Self::Crossed(bytes) => bytes,
        };
        let mut from = Reader::new(bytes);
        let role = match from.take::<u8>()? {
            0 => UsbRole::Controls(from.take()?),
            1 => UsbRole::Serial,
            2 => UsbRole::TwoSerials,
            DISK => {
                let (file, is_read_only, identity) = (from.take()?, from.take()?, &from.take()?);
                from.finish()?;
                return Ok(hear(UsbRole::Disk { file, is_read_only, identity }));
            }
            4 => return read_class(from, hear),
            5 => {
                let card = &from.take()?;
                from.finish()?;
                return Ok(hear(UsbRole::SmartCard(card)));
            }
            _ => return Err(Bad),
        };
        from.finish()?;
        Ok(hear(role))
    }
}

/// Apart from the rest, because it takes a few hundred bytes of the stack.
#[inline(never)]
fn read_class<T>(mut from: Reader<'_>, hear: impl FnOnce(UsbRole<'_>) -> T) -> Result<T, Bad> {
    let mut endpoints = [Endpoint::new(0, Way::ToComputer, EndpointKind::Bulk); UsbClass::ENDPOINTS];
    let mut interfaces = [UsbInterface::new([0; 3], &[], &[]); UsbClass::INTERFACES];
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
    Ok(hear(UsbRole::Class(&UsbClass { identity, serial, version, class, interfaces })))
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
