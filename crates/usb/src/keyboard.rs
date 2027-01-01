// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::Cell,
    future::poll_fn,
    task::{Context, Poll},
};

use oxiflipper_hid::{Lamps, Link, Media, Mouse, Report, Slots, UsbIdentity, usb};

use crate::{
    Computer, End, Gone, Kind, Line, Room,
    device::{Looks, Request, Role},
    hid,
    page::Page,
};

const END: End = End::to_computer(1);

const GET_REPORT: u8 = 0x01;
const GET_PROTOCOL: u8 = 0x03;
const SET_REPORT: u8 = 0x09;
const SET_PROTOCOL: u8 = 0x0B;

/// The kinds of report that the computer asks for.
const INPUT: u8 = 1;
const OUTPUT: u8 = 2;

/// A keyboard, a mouse and media keys in one.
pub struct Keyboard<'d> {
    line: &'d Line<'d>,
    state: &'d KeyboardState<'d>,
}

/// The lamps of the computer's keyboard, for somebody beside the one who types.
#[derive(Clone, Copy)]
pub struct Lights<'d> {
    line: &'d Line<'d>,
    state: &'d KeyboardState<'d>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unsent {
    Gone,
    /// The computer has not started its system yet, and its setup screen knows only keys.
    OnlyKeys,
}

pub struct KeyboardState<'d> {
    identity: &'d UsbIdentity,
    is_boot: Cell<bool>,
    /// None is that the computer said nothing of them yet. That they are all off is something that it says.
    lamps: Cell<Option<Lamps>>,
    keys: Cell<oxiflipper_hid::Keyboard>,
    mouse: Cell<Mouse>,
    media: Cell<Slots<Media, 2>>,
}

impl<'d> Keyboard<'d> {
    pub const fn new(room: &'d Room<'d, KeyboardState<'d>>) -> Self {
        Self { line: &room.line, state: &room.role }
    }

    pub const fn line(&self) -> &'d Line<'d> {
        self.line
    }

    /// Ends when the report has the hardware's one place, so when the computer took all that came before it.
    ///
    /// A computer that went to sleep or started over may have missed the last ones. When it is back,
    /// [`settle`](Self::settle) says where the keys are.
    pub async fn send(&mut self, report: Report) -> Result<(), Unsent> {
        poll_fn(|cx| self.poll_send(cx, report)).await
    }

    /// The same for who is no future.
    pub fn poll_send(&self, cx: &mut Context<'_>, report: Report) -> Poll<Result<(), Unsent>> {
        let link = if self.state.is_boot.get() { Link::UsbBoot } else { Link::Usb };
        let bytes = report.bytes(link).ok_or(Unsent::OnlyKeys)?;
        self.state.keep(report);
        self.line.poll_write(cx, END, &bytes).map_err(|Gone| Unsent::Gone)
    }

    /// The same, where what is pressed wakes a computer that lets it. For one that does not, or that is not there, it is
    /// over.
    pub(crate) fn poll_press(&self, cx: &mut Context<'_>, report: Report) -> Poll<()> {
        match self.line.computer() {
            Computer::Asleep if self.line.asks_to_wake() => Poll::Pending,
            Computer::Nobody | Computer::Asleep => Poll::Ready(()),
            Computer::Here => self.poll_send(cx, report).map(|_| ()),
        }
    }

    /// Says again which keys are down. The computer has taken everything before it when this ends, so do it before the
    /// keyboard goes away.
    pub async fn settle(&mut self) -> Result<(), Unsent> {
        poll_fn(|cx| self.poll_settle(cx)).await
    }

    pub fn poll_settle(&self, cx: &mut Context<'_>) -> Poll<Result<(), Unsent>> {
        self.poll_send(cx, Report::Keyboard(self.state.keys.get()))
    }

    /// The lamps of the computer's keyboard, as it last said, if it did.
    pub fn lamps(&self) -> Option<Lamps> {
        self.state.lamps.get()
    }

    /// Waits for the computer to say other lamps than these.
    pub async fn lamps_other_than(&self, known: Option<Lamps>) -> Lamps {
        self.lights().other_than(known).await
    }

    pub const fn lights(&self) -> Lights<'d> {
        Lights { line: self.line, state: self.state }
    }

    /// Lets go of everything that is down. The computer knows it when this ends, so do it before the keyboard goes away.
    pub async fn let_go(&mut self) -> Result<(), Unsent> {
        let KeyboardState { keys, mouse, media, .. } = self.state;
        if media.get() != Slots::default() {
            self.send(Report::Media(Slots::default())).await?;
        }
        if mouse.get().buttons != Mouse::default().buttons {
            self.send(Report::Mouse(Mouse::default())).await?;
        }
        if keys.get() != oxiflipper_hid::Keyboard::default() {
            self.send(Report::Keyboard(oxiflipper_hid::Keyboard::default())).await?;
        }
        self.settle().await
    }

    /// Asks a computer that sleeps to wake up, which it may take seconds for. Not every computer lets a keyboard do it. A
    /// cable that is out looks like a computer that sleeps, so this can also be `Ok` when nobody is there.
    pub async fn wake(&self) -> Result<(), Gone> {
        self.line.wake().await
    }
}

impl Lights<'_> {
    /// What the computer says of them, when that is not what is known. That all of them are off is news too.
    pub async fn other_than(&self, known: Option<Lamps>) -> Lamps {
        self.line.until(|| self.state.lamps.get().filter(|lamps| Some(*lamps) != known)).await
    }
}

impl<'d> KeyboardState<'d> {
    /// The computer sees the maker, the name and the numbers that a script or a setting chose.
    pub fn new(identity: &'d UsbIdentity) -> Self {
        Self {
            identity,
            is_boot: Cell::new(false),
            lamps: Cell::new(None),
            keys: Cell::default(),
            mouse: Cell::default(),
            media: Cell::default(),
        }
    }

    fn keep(&self, report: Report) {
        match report {
            Report::Keyboard(keys) => self.keys.set(keys),
            Report::Mouse(mouse) => self.mouse.set(mouse),
            Report::Media(media) => self.media.set(media),
        }
    }

    /// What is down now. The mouse does not move twice because the computer asks.
    fn now(&self, number: u8) -> Option<Report> {
        match number {
            1 => Some(Report::Keyboard(self.keys.get())),
            2 => Some(Report::Mouse(Mouse { buttons: self.mouse.get().buttons, ..Mouse::default() })),
            3 => Some(Report::Media(self.media.get())),
            _ => None,
        }
    }
}

impl Role for KeyboardState<'_> {
    fn looks(&self) -> Looks<'_> {
        let UsbIdentity { vendor, product, manufacturer, name } = self.identity;
        Looks {
            vendor: *vendor,
            product: *product,
            release: usb::RELEASE,
            class: [0; 3],
            texts: [manufacturer.as_str(), name.as_str(), ""],
            power: usb::MAX_POWER_MA,
            can_wake: true,
            is_for_windows: false,
        }
    }

    fn parts(&self, page: &mut Page<'_>) {
        page.interface([hid::CLASS, usb::SUBCLASS_BOOT, usb::PROTOCOL_KEYBOARD], 1, 0);
        hid::describe(page, &usb::REPORT_MAP);
        page.end(END, Kind::Interrupt, usb::PACKET_SIZE, usb::INTERVAL_MS, 1);
    }

    fn reset(&self) {
        self.is_boot.set(false);
        self.lamps.set(None);
    }

    fn told(&self, line: &Line<'_>, request: Request, data: &[u8]) -> Option<()> {
        if !request.is_of_class(0) {
            return None;
        }
        match (request.request, request.pair()) {
            (hid::SET_IDLE, _) => {}
            (SET_PROTOCOL, (0, protocol @ (0 | 1))) => self.is_boot.set(protocol == 0),
            (SET_REPORT, (OUTPUT, _)) => {
                // A setup screen leaves the number of the report out, whatever protocol it chose.
                let link = if data.len() == 1 { Link::UsbBoot } else { Link::Usb };
                self.lamps.set(Some(Lamps::read(link, data)?));
                line.ring();
            }
            _ => return None,
        }
        Some(())
    }

    fn asked(&self, request: Request, page: &mut Page<'_>) -> Option<()> {
        if !request.is_of_class(0) {
            // A system that takes over from the setup screen reads the map, and wants reports as it says.
            return hid::asked(request, 0, &usb::REPORT_MAP, page).inspect(|()| self.is_boot.set(false));
        }
        match (request.request, request.pair()) {
            (GET_PROTOCOL, _) => page.put(&[u8::from(!self.is_boot.get())]),
            (GET_REPORT, (INPUT, number)) => {
                let (number, link) = if self.is_boot.get() { (1, Link::UsbBoot) } else { (number, Link::Usb) };
                page.put(&self.now(number)?.bytes(link)?);
            }
            _ => return None,
        }
        Some(())
    }
}
