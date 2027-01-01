// SPDX-License-Identifier: GPL-3.0-only

use core::convert::Infallible;

use embassy_futures::join::{join_array, join3};
use embassy_usb::{
    Builder, EndpointOptions, FunctionBuilder, UsbVersion,
    control::Request,
    descriptor::{SynchronizationType, UsageType},
    driver::{
        Direction, Driver, Endpoint as _, EndpointAddress, EndpointIn, EndpointInterval, EndpointOut, EndpointType,
    },
    msos::{CompatibleIdFeatureDescriptor, PropertyData, RegistryPropertyFeatureDescriptor, windows_version},
};
use oxiflipper_hid::{Name, UsbIdentity};
use oxiflipper_kit::{Endpoint, EndpointKind, UsbClass, UsbInterface, Way};

use crate::{
    Device, Line,
    asks::{Asks, WINDOWS},
    desk::Desk,
    device::{Requests, Role, config, plain},
    hid,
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
/// The interfaces for which Windows takes its own driver. Each needs 160 bytes to say so.
const FOR_WINUSB: usize = 3;
/// What Windows 8.1 and later ask for besides.
const FOR_WINDOWS: usize = 18 + FOR_WINUSB * 160;
/// The first number that Embassy leaves to names of the interfaces.
const FIRST_NAME: u8 = 4;
/// The class of a device whose interfaces belong together in groups.
const IN_GROUPS: [u8; 3] = [0xEF, 0x02, 0x01];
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
    endpoints: [End; ENDPOINTS],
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
struct End {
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

/// Where a device of a class of the app lives for as long as the computer sees it.
pub struct OwnRoom<'d> {
    line: Line,
    configuration: [u8; CONFIGURATION],
    capabilities: [u8; 48],
    windows: [u8; FOR_WINDOWS],
    control: [u8; 256],
    requests: Option<Requests<'d>>,
}

/// A device of a class that only an app knows, which has moved nothing yet.
pub struct Own<'d, D: Driver<'d>> {
    to_computer: [Option<D::EndpointIn>; NUMBERS],
    from_computer: [Option<D::EndpointOut>; NUMBERS],
    shape: &'d Shape,
    line: &'d Line,
    desk: &'d Desk,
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
        let end = End { number: 0, way: Way::ToComputer, kind: EndpointKind::Bulk, size: 0, extra: Span::EMPTY };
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
        let in_groups = [[0; 3], IN_GROUPS].contains(&class);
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
        let is_free = |end: &End| end.number != number || end.way != way && is_bulk(end.kind) == is_bulk(kind);
        let is_free = self.ends(0, self.endpoint_count).all(is_free);
        if !is_possible || !is_free || !(1..=NUMBERS).contains(&number.into()) {
            return None;
        }
        let extra = self.write_descriptors(extra)?;
        *self.endpoints.get_mut(self.endpoint_count)? = End { number, way, kind, size, extra };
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

    fn descriptors(&self, span: Span) -> impl Iterator<Item = (u8, &[u8])> {
        let mut rest = self.read(span);
        core::iter::from_fn(move || {
            let (one, after) = rest.split_at_checked(rest.first().copied()?.into())?;
            rest = after;
            let [_, kind, body @ ..] = one else { return None };
            Some((*kind, body))
        })
    }

    fn interfaces(&self) -> impl Iterator<Item = &Interface> {
        self.interfaces.iter().take(self.interface_count)
    }

    fn ends(&self, start: usize, end: usize) -> impl Iterator<Item = &End> {
        self.endpoints.iter().take(end).skip(start)
    }

    pub(crate) fn has_groups(&self) -> bool {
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

    /// What the app sends and gets, for the desk.
    fn channels(&self) -> impl Iterator<Item = (u8, Way, Option<u8>)> + Clone {
        self.endpoints.iter().take(self.endpoint_count).map(|end| (end.number, end.way, Some(end.size)))
    }

    fn size(&self, number: u8) -> usize {
        let mut ends = self.ends(0, self.endpoint_count);
        let end = ends.find(|end| (end.number, end.way) == (number, Way::FromComputer));
        end.map_or(0, |end| end.size.into())
    }
}

const fn is_bulk(kind: EndpointKind) -> bool {
    matches!(kind, EndpointKind::Bulk)
}

impl Role for Shape {
    fn told(&self, _: &Line, _: Request, _: &[u8]) -> Option<()> {
        None
    }

    /// Only what every device for people has to answer. The rest goes to the app: see [`Asks`].
    fn asked<'a>(&'a self, request: Request, room: &'a mut [u8]) -> Option<&'a [u8]> {
        let report = self.interfaces().nth(request.index.into())?.report;
        (report.end > report.start).then(|| hid::asked_of(request, request.index, self.read(report), room))?
    }

    fn text(&self, number: u8) -> Option<&str> {
        let mut names = self.interfaces().map(|interface| &interface.name).filter(|name| !name.is_empty());
        names.nth(number.checked_sub(FIRST_NAME)?.into()).map(Name::as_str)
    }
}

impl Default for OwnRoom<'_> {
    fn default() -> Self {
        Self {
            line: Line::new(),
            configuration: [0; _],
            capabilities: [0; _],
            windows: [0; _],
            control: [0; _],
            requests: None,
        }
    }
}

impl<'d, D: Driver<'d>> Own<'d, D> {
    /// The computer sees what the shape says, and the app is at the desk. The shape is one that was
    /// [taken](Shape::take).
    pub fn start(
        driver: D,
        room: &'d mut OwnRoom<'d>,
        shape: &'d Shape,
        desk: &'d Desk,
    ) -> (Device<'d, Asks<'d, D>>, Self) {
        let OwnRoom { line, configuration, capabilities, windows, control, requests } = room;
        let line = &*line;
        let is_for_windows = shape.interfaces().any(|interface| interface.is_for_winusb);
        let driver = Asks { driver, desk, line, is_for_windows };

        let mut config = config(shape.identity.vendor, shape.identity.product);
        plain(&mut config);
        (config.device_class, config.device_sub_class, config.device_protocol) = shape.class.into();
        if shape.has_groups() {
            config.composite_with_iads = true;
            (config.device_class, config.device_sub_class, config.device_protocol) = IN_GROUPS.into();
        }
        if is_for_windows {
            // Only then Windows asks what else the device says of itself.
            config.bcd_usb = UsbVersion::TwoOne;
        }
        config.device_release = shape.version;
        let some = |text: &'d str| Some(text).filter(|text| !text.is_empty());
        config.manufacturer = some(shape.identity.manufacturer.as_str());
        config.product = some(shape.identity.name.as_str());
        config.serial_number = some(shape.serial.as_str());

        let mut builder = Builder::new(driver, config, configuration, capabilities, windows, control);
        if is_for_windows {
            builder.msos_descriptor(windows_version::WIN8_1, WINDOWS);
        }
        let mut own = Self { to_computer: [const { None }; _], from_computer: [const { None }; _], shape, line, desk };
        let (mut interfaces, mut first) = (shape.interfaces(), 0);
        while let Some(interface) = interfaces.next() {
            let [class, subclass, protocol] = interface.class;
            let mut function = builder.function(class, subclass, protocol);
            if interface.is_for_winusb {
                function.msos_feature(CompatibleIdFeatureDescriptor::new("WINUSB", ""));
                let property = PropertyData::RegMultiSz(&[FOR_PROGRAMS]);
                function.msos_feature(RegistryPropertyFeatureDescriptor::new("DeviceInterfaceGUIDs", property));
            }
            let parts = core::iter::once(interface).chain(interfaces.by_ref().take(interface.parts_after.into()));
            for part in parts {
                own.add(&mut function, part, first);
                first = part.end;
            }
        }
        (Device::new(builder, line, requests, Some(shape)), own)
    }

    fn add(&mut self, function: &mut FunctionBuilder<'_, 'd, Asks<'d, D>>, part: &Interface, first: usize) {
        let [class, subclass, protocol] = part.class;
        let mut interface = function.interface();
        let name = (!part.name.is_empty()).then(|| interface.string());
        let mut it = interface.alt_setting(class, subclass, protocol, name);
        let report = self.shape.read(part.report);
        if !report.is_empty() {
            hid::describe(&mut it, report);
        }
        for (kind, body) in self.shape.descriptors(part.extra) {
            it.descriptor(kind, body);
        }
        for End { number, way, kind, size, extra } in self.shape.ends(first, part.end) {
            let (kind, interval) = match kind {
                EndpointKind::Bulk => (EndpointType::Bulk, 0),
                EndpointKind::Interrupt { every } => (EndpointType::Interrupt, *every),
            };
            let every = EndpointInterval::from_ms(interval);
            // One place for each, or fourteen of them would not have room in the chip.
            let (size, options) = (u16::from(*size), EndpointOptions::new());
            let direction = if *way == Way::ToComputer { Direction::In } else { Direction::Out };
            let address = Some(EndpointAddress::from_parts((*number).into(), direction));
            let place = usize::from(*number) - 1;
            let info = match way {
                Way::ToComputer => {
                    let end = it.alloc_endpoint_in(kind, address, size, every, options);
                    let info = end.info();
                    self.to_computer[place] = Some(end);
                    info
                }
                Way::FromComputer => {
                    let end = it.alloc_endpoint_out(kind, address, size, every, options);
                    let info = end.info();
                    self.from_computer[place] = Some(end);
                    info
                }
            };
            let (synchronization, usage) = (SynchronizationType::NoSynchronization, UsageType::DataEndpoint);
            it.endpoint_descriptor_raw(&info, interval, synchronization, usage, &[]);
            for (kind, body) in self.shape.descriptors(*extra) {
                it.descriptor(kind, body);
            }
        }
    }

    pub const fn line(&self) -> &'d Line {
        self.line
    }

    /// Moves what the app and the computer send each other, for as long as this runs.
    pub async fn serve(&mut self) -> ! {
        let Self { to_computer, from_computer, shape, line, desk } = self;
        desk.lay_out(shape.channels());
        let mut number = 1..;
        let mut next = || number.next().unwrap_or_default();
        let sending = to_computer.each_mut().map(|end| send(desk, line, next(), end));
        let mut number = 1..;
        let mut next = || number.next().unwrap_or_default();
        let hearing = from_computer.each_mut().map(|end| {
            let number = next();
            hear(desk, line, number, shape.size(number), end)
        });
        join3(desk.watch(line), join_array(sending), join_array(hearing)).await.0
    }
}

async fn send(desk: &Desk, line: &Line, channel: u8, end: &mut Option<impl EndpointIn>) {
    let Some(end) = end else { return };
    let mut packet = [0; 64];
    let mut over = None;
    loop {
        let visit = line.visit_after(over).await;
        let sending = async {
            loop {
                let length = desk.until(|lanes| lanes.take(channel, &mut packet)).await;
                end.write_transfer(&packet[..length], false).await?;
            }
        };
        let _: Result<Infallible, _> = line.during(visit, sending).await;
        over = Some(visit);
    }
}

async fn hear(desk: &Desk, line: &Line, channel: u8, size: usize, end: &mut Option<impl EndpointOut>) {
    let Some(end) = end else { return };
    let mut packet = [0; 64];
    let mut over = None;
    loop {
        let visit = line.visit_after(over).await;
        let hearing = async {
            loop {
                desk.until(|lanes| lanes.has_room(channel, size)).await;
                let length = end.read_transfer(&mut packet[..size]).await?;
                desk.put(channel, &packet[..length]);
            }
        };
        let _: Result<Infallible, _> = line.during(visit, hearing).await;
        over = Some(visit);
    }
}
