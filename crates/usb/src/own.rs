// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_hid::{Name, UsbIdentity};
use oxiflipper_kit::{Endpoint, EndpointKind, UsbClass, UsbInterface, Way};

use crate::{
    End, Kind, Line, Room,
    desk::Desk,
    device::{Looks, Request, Role},
    hid,
    page::Page,
};

const INTERFACES: usize = 8;
const ENDPOINTS: usize = 14;
/// The numbers that an endpoint can have, after the 0 of the control channel.
const NUMBERS: usize = 7;
/// For all descriptors that the app wrote itself. The whole of a class comes from an app in one message, which has no
/// room for more.
const WRITTEN: usize = 960;
/// How long the descriptor of the configuration can get, with those in it.
const CONFIGURATION: usize = 512;
/// The interfaces for which Windows takes its own driver. Each needs so many bytes to say so.
const FOR_WINUSB: usize = 3;
const LONG_FOR_WINUSB: u16 = 160;
/// The first number for names of the interfaces. Those before it are for the device.
const FIRST_NAME: u8 = 4;
/// By this Windows finds the interfaces of WinUSB. It is the one that the programs for debuggers look for (CMSIS-DAP), and
/// any other program can look for it too.
const FOR_PROGRAMS: &str = "{CDB3B5AD-293B-4663-AA36-1AAE46463776}";

/// What an app says that the device is, copied whole and looked at.
pub struct Shape {
    identity: UsbIdentity,
    serial: Name<31>,
    version: u16,
    class: [u8; 3],
    interfaces: [Interface; INTERFACES],
    interface_count: usize,
    endpoints: [Part; ENDPOINTS],
    endpoint_count: usize,
    written: [u8; WRITTEN],
    length: usize,
}

#[derive(Clone, Copy)]
struct Interface {
    class: [u8; 3],
    extra: Span,
    report: Span,
    name: Name<31>,
    parts_after: u8,
    is_for_winusb: bool,
    /// Where its endpoints end. They begin where those of the one before it do.
    end: usize,
}

#[derive(Clone, Copy)]
struct Part {
    number: u8,
    way: Way,
    kind: EndpointKind,
    size: u8,
    extra: Span,
}

/// Where something is in what is written.
#[derive(Clone, Copy)]
struct Span {
    start: usize,
    end: usize,
}

/// What the computer sees of an app that is a device of its own. The shape is one that was [taken](Shape::take).
pub struct OwnState<'d> {
    shape: &'d Shape,
    desk: &'d Desk,
}

/// A device of a class that only an app knows, which has moved nothing yet.
pub struct Own<'d> {
    line: &'d Line<'d>,
    state: &'d OwnState<'d>,
}

impl Span {
    const EMPTY: Self = Self { start: 0, end: 0 };
}

impl Default for Shape {
    fn default() -> Self {
        Self::new()
    }
}

impl Shape {
    pub const fn new() -> Self {
        let interface = Interface {
            class: [0; 3],
            extra: Span::EMPTY,
            report: Span::EMPTY,
            name: Name::EMPTY,
            parts_after: 0,
            is_for_winusb: false,
            end: 0,
        };
        let end = Part { number: 0, way: Way::ToComputer, kind: EndpointKind::Bulk, size: 0, extra: Span::EMPTY };
        Self {
            identity: UsbIdentity { vendor: 0, product: 0, manufacturer: Name::EMPTY, name: Name::EMPTY },
            serial: Name::EMPTY,
            version: 0,
            class: [0; 3],
            interfaces: [interface; _],
            interface_count: 0,
            endpoints: [end; _],
            endpoint_count: 0,
            written: [0; _],
            length: 0,
        }
    }

    /// Takes this one. None when it is nothing that the device can be, and then this is not to be used.
    pub fn take(&mut self, class: &UsbClass<'_>) -> Option<()> {
        let UsbClass { identity, serial, version, class, interfaces } = *class;
        (self.identity, self.serial, self.version, self.class) = (identity, serial, version, class);
        (self.interface_count, self.endpoint_count, self.length) = (0, 0, 0);
        for interface in interfaces {
            self.add(interface)?;
        }
        let in_groups = [[0; 3], Looks::IN_GROUPS].contains(&class);
        let is_possible = self.interface_count > 0
            && self.are_groups_whole()
            && (in_groups || !self.has_groups())
            && self.long() <= CONFIGURATION
            && self.interfaces().filter(|interface| interface.is_for_winusb).count() <= FOR_WINUSB;
        is_possible.then_some(())
    }

    fn add(&mut self, interface: &UsbInterface<'_>) -> Option<()> {
        let UsbInterface { class, extra, report, endpoints, name, parts_after, is_for_winusb } = *interface;
        let extra = self.write_descriptors(extra)?;
        let report = self.write(report)?;
        for endpoint in endpoints {
            self.add_end(endpoint)?;
        }
        *self.interfaces.get_mut(self.interface_count)? =
            Interface { class, extra, report, name, parts_after, is_for_winusb, end: self.endpoint_count };
        self.interface_count += 1;
        Some(())
    }

    fn add_end(&mut self, endpoint: &Endpoint<'_>) -> Option<()> {
        let Endpoint { number, way, kind, size, extra } = *endpoint;
        let is_possible = match (kind, way) {
            (EndpointKind::Bulk, _) => matches!(size, 8 | 16 | 32 | 64),
            (EndpointKind::Interrupt { every: 0 }, _) => false,
            (EndpointKind::Interrupt { .. }, Way::ToComputer) => (1..=64).contains(&size),
            // The chip counts the room for what comes in pairs of bytes.
            (EndpointKind::Interrupt { .. }, Way::FromComputer) => (2..=64).contains(&size),
        };
        // The chip has one kind for both ways of a number.
        let is_free = |end: &Part| end.number != number || end.way != way && is_bulk(end.kind) == is_bulk(kind);
        let is_free = self.ends(0, self.endpoint_count).all(is_free);
        if !is_possible || !is_free || !(1..=NUMBERS).contains(&number.into()) {
            return None;
        }
        let extra = self.write_descriptors(extra)?;
        *self.endpoints.get_mut(self.endpoint_count)? = Part { number, way, kind, size, extra };
        self.endpoint_count += 1;
        Some(())
    }

    /// Descriptors go into the middle of others, so one that says a wrong length would break those after it.
    fn write_descriptors(&mut self, bytes: &[u8]) -> Option<Span> {
        let mut rest = bytes;
        while let [length, ..] = *rest {
            rest = rest.get(usize::from(length)..).filter(|_| length >= 2)?;
        }
        self.write(bytes)
    }

    fn write(&mut self, bytes: &[u8]) -> Option<Span> {
        let span = Span { start: self.length, end: self.length + bytes.len() };
        self.written.get_mut(span.start..span.end)?.copy_from_slice(bytes);
        self.length = span.end;
        Some(span)
    }

    fn read(&self, span: Span) -> &[u8] {
        self.written.get(span.start..span.end).unwrap_or_default()
    }

    fn interfaces(&self) -> impl Iterator<Item = &Interface> {
        self.interfaces.iter().take(self.interface_count)
    }

    fn ends(&self, start: usize, end: usize) -> impl Iterator<Item = &Part> {
        self.endpoints.iter().take(end).skip(start)
    }

    fn has_groups(&self) -> bool {
        self.interfaces().any(|interface| interface.parts_after > 0)
    }

    fn are_groups_whole(&self) -> bool {
        let mut left = 0;
        for Interface { parts_after, .. } in self.interfaces() {
            match (left, parts_after) {
                (0, after) => left = *after,
                (_, 0) => left -= 1,
                _ => return false,
            }
        }
        left == 0
    }

    /// The descriptor of the configuration, in bytes.
    fn long(&self) -> usize {
        let group = if self.has_groups() { 8 } else { 0 };
        let interfaces = self.interfaces().map(|interface| {
            let report = if interface.report.end > interface.report.start { 9 } else { 0 };
            group + 9 + report + interface.extra.end - interface.extra.start
        });
        let ends = self.ends(0, self.endpoint_count).map(|end| 7 + end.extra.end - end.extra.start);
        9 + interfaces.sum::<usize>() + ends.sum::<usize>()
    }

    /// Those interfaces with which something begins: one that is alone, or the first of a group.
    fn firsts(&self) -> impl Iterator<Item = (u8, &Interface)> {
        let mut left = 0;
        (0..).zip(self.interfaces()).filter(move |(_, interface)| {
            let is_first = left == 0;
            left = if is_first { interface.parts_after } else { left - 1 };
            is_first
        })
    }

    /// The numbers of those first ones for which Windows takes its own driver.
    fn for_winusb(&self) -> impl Iterator<Item = u8> {
        self.firsts().filter(|(_, interface)| interface.is_for_winusb).map(|(number, _)| number)
    }
}

const fn is_bulk(kind: EndpointKind) -> bool {
    matches!(kind, EndpointKind::Bulk)
}

impl<'d> OwnState<'d> {
    pub const fn new(shape: &'d Shape, desk: &'d Desk) -> Self {
        Self { shape, desk }
    }
}

impl Role for OwnState<'_> {
    fn looks(&self) -> Looks<'_> {
        let Shape { identity, serial, version, class, .. } = self.shape;
        Looks {
            vendor: identity.vendor,
            product: identity.product,
            release: *version,
            class: if self.shape.has_groups() { Looks::IN_GROUPS } else { *class },
            texts: [identity.manufacturer.as_str(), identity.name.as_str(), serial.as_str()],
            power: 500,
            can_wake: false,
            is_for_windows: self.shape.interfaces().any(|interface| interface.is_for_winusb),
        }
    }

    fn parts(&self, page: &mut Page<'_>) {
        let shape = self.shape;
        let mut firsts = shape.firsts().filter(|_| shape.has_groups()).peekable();
        let (mut first_end, mut name) = (0, FIRST_NAME);
        for (number, part) in (0..).zip(shape.interfaces()) {
            if let Some((_, first)) = firsts.next_if(|(first, _)| *first == number) {
                page.group(1 + first.parts_after, first.class);
            }
            let has_name = !part.name.is_empty();
            page.interface(part.class, (part.end - first_end) as u8, if has_name { name } else { 0 });
            name += u8::from(has_name);
            let report = shape.read(part.report);
            if !report.is_empty() {
                hid::describe(page, report);
            }
            page.put(shape.read(part.extra));
            for Part { number, way, kind, size, extra } in shape.ends(first_end, part.end) {
                let (kind, every) = match kind {
                    EndpointKind::Bulk => (Kind::Bulk, 0),
                    EndpointKind::Interrupt { every } => (Kind::Interrupt, *every),
                };
                // One place for each, or fourteen of them would not have room in the chip.
                page.end(End::new(*number, *way), kind, u16::from(*size), every, 1);
                page.put(shape.read(*extra));
            }
            first_end = part.end;
        }
    }

    /// Only what every device for people has to answer. The rest goes to the app.
    fn asked(&self, request: Request, page: &mut Page<'_>) -> Option<()> {
        let report = self.shape.read(self.shape.interfaces().nth(request.index.into())?.report);
        if report.is_empty() { None } else { hid::asked(request, request.index, report, page) }
    }

    fn text(&self, number: u8) -> Option<&str> {
        let mut names = self.shape.interfaces().map(|interface| &interface.name).filter(|name| !name.is_empty());
        names.nth(number.checked_sub(FIRST_NAME)?.into()).map(Name::as_str)
    }

    /// As in Microsoft's descriptors of version 2.0: each length is of the part and of all that is in it.
    fn windows(&self, page: &mut Page<'_>) {
        let all = 8 + LONG_FOR_WINUSB * self.shape.for_winusb().count() as u16;
        page.put(&[10, 0, 0, 0]);
        page.put(&Looks::ASKING_WINDOWS);
        page.put_pair(10 + all);
        page.put(&[8, 0, 1, 0, 0, 0]);
        page.put_pair(all);
        for number in self.shape.for_winusb() {
            page.put(&[8, 0, 2, 0, number, 0]);
            page.put_pair(LONG_FOR_WINUSB);
            page.put(&[20, 0, 3, 0]);
            page.put(b"WINUSB\0\0\0\0\0\0\0\0\0\0");
            // A list of texts that has one.
            page.put(&[132, 0, 4, 0, 7, 0, 42, 0]);
            page.put_text("DeviceInterfaceGUIDs\0");
            page.put_pair(80);
            page.put_text(FOR_PROGRAMS);
            page.put_text("\0\0");
        }
    }

    fn desk(&self) -> Option<&Desk> {
        Some(self.desk)
    }
}

impl<'d> Own<'d> {
    pub const fn new(room: &'d Room<'d, OwnState<'d>>) -> Self {
        Self { line: &room.line, state: &room.role }
    }

    pub const fn line(&self) -> &'d Line<'d> {
        self.line
    }

    /// Moves what the app and the computer send each other, for as long as this runs.
    pub async fn serve(&mut self) -> ! {
        let OwnState { shape, desk } = self.state;
        desk.lay_out(shape.endpoints.iter().take(shape.endpoint_count).map(|end| {
            let channel = end.number;
            (channel, End::new(channel, end.way), Some(end.size))
        }));
        desk.serve_channels(self.line).await
    }
}
