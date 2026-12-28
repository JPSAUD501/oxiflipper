// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;

use embassy_usb::{
    control::Request,
    driver::{Driver, EndpointIn, EndpointType},
};
use oxiflipper_hid::{Lamps, Link, Media, Mouse, Report, Slots, UsbIdentity, usb};

use crate::{
    Device, Gone, Line, Room,
    device::{Role, add_in, config, plain},
    hid,
};

const GET_REPORT: u8 = 0x01;
const GET_PROTOCOL: u8 = 0x03;
const SET_REPORT: u8 = 0x09;
const SET_PROTOCOL: u8 = 0x0B;

/// The kinds of report that the computer asks for.
const INPUT: u8 = 1;
const OUTPUT: u8 = 2;

/// A keyboard, a mouse and media keys in one.
pub struct Keyboard<'d, D: Driver<'d>> {
    endpoint: D::EndpointIn,
    line: &'d Line,
    state: &'d KeyboardState,
}

/// The lamps of the computer's keyboard, for somebody beside the one who types.
#[derive(Clone, Copy)]
pub struct Lights<'d> {
    line: &'d Line,
    state: &'d KeyboardState,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unsent {
    Gone,
    /// The computer has not started its system yet, and its setup screen knows only keys.
    OnlyKeys,
}

#[derive(Default)]
pub struct KeyboardState {
    is_boot: Cell<bool>,
    /// None is that the computer said nothing of them yet. That they are all off is something that it says.
    lamps: Cell<Option<Lamps>>,
    keys: Cell<oxiflipper_hid::Keyboard>,
    mouse: Cell<Mouse>,
    media: Cell<Slots<Media, 2>>,
}

impl<'d, D: Driver<'d>> Keyboard<'d, D> {
    /// The computer sees the maker, the name and the numbers that a script or a setting chose.
    pub fn start(driver: D, room: &'d mut Room<'d, KeyboardState>, identity: &'d UsbIdentity) -> (Device<'d, D>, Self) {
        let (line, state) = (&room.line, &room.state);
        let mut config = config(identity.vendor, identity.product);
        plain(&mut config);
        config.device_release = usb::RELEASE;
        config.max_power = usb::MAX_POWER_MA;
        config.supports_remote_wakeup = true;
        config.manufacturer = Some(identity.manufacturer.as_str()).filter(|text| !text.is_empty());
        config.product = Some(identity.name.as_str()).filter(|text| !text.is_empty());
        let mut builder = room.pages.builder(driver, config);

        let mut function = builder.function(hid::CLASS, usb::SUBCLASS_BOOT, usb::PROTOCOL_KEYBOARD);
        let mut interface = function.interface();
        let mut it = interface.alt_setting(hid::CLASS, usb::SUBCLASS_BOOT, usb::PROTOCOL_KEYBOARD, None);
        hid::describe(&mut it, &usb::REPORT_MAP);
        let endpoint = add_in(&mut it, 1, EndpointType::Interrupt, usb::PACKET_SIZE, usb::INTERVAL_MS);
        drop(function);
        (Device::new(builder, line, &mut room.requests, Some(state)), Self { endpoint, line, state })
    }

    pub const fn line(&self) -> &'d Line {
        self.line
    }

    /// Ends when the report has the hardware's one place, so when the computer took all that came before it.
    ///
    /// A computer that went to sleep or started over may have missed the last ones. When it is back,
    /// [`settle`](Self::settle) says where the keys are.
    pub async fn send(&mut self, report: Report) -> Result<(), Unsent> {
        let link = if self.state.is_boot.get() { Link::UsbBoot } else { Link::Usb };
        let bytes = report.bytes(link).ok_or(Unsent::OnlyKeys)?;
        self.state.keep(report);
        self.line.while_here(self.endpoint.write_transfer(&bytes, false)).await.map_err(|Gone| Unsent::Gone)
    }

    /// Says again which keys are down. The computer has taken everything before it when this ends, so do it before the
    /// keyboard goes away.
    pub async fn settle(&mut self) -> Result<(), Unsent> {
        self.send(Report::Keyboard(self.state.keys.get())).await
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

impl KeyboardState {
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

impl Role for KeyboardState {
    fn reset(&self) {
        self.is_boot.set(false);
        self.lamps.set(None);
    }

    fn told(&self, line: &Line, request: Request, data: &[u8]) -> Option<()> {
        if !hid::is_of_class(request) {
            return None;
        }
        match (request.request, request.descriptor_type_index()) {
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

    fn asked<'a>(&'a self, request: Request, room: &'a mut [u8]) -> Option<&'a [u8]> {
        if !hid::is_of_class(request) {
            // A system that takes over from the setup screen reads the map, and wants reports as it says.
            return hid::asked(request, &usb::REPORT_MAP, room).inspect(|_| self.is_boot.set(false));
        }
        match (request.request, request.descriptor_type_index()) {
            (GET_PROTOCOL, _) => {
                let room = room.first_chunk_mut()?;
                *room = [u8::from(!self.is_boot.get())];
                Some(room)
            }
            (GET_REPORT, (INPUT, number)) => {
                let (number, link) = if self.is_boot.get() { (1, Link::UsbBoot) } else { (number, Link::Usb) };
                let bytes = self.now(number)?.bytes(link)?;
                let room = room.get_mut(..bytes.len())?;
                room.copy_from_slice(&bytes);
                Some(room)
            }
            _ => None,
        }
    }
}
