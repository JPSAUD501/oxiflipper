// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bluetooth::{
    Beacon, FAST, FAST_SECONDS, INTERVAL, Pairing, Properties, RootKeys, SLOW, Uuid, battery,
    serial::{self, Room},
};
use oxiflipper_hid::{Lamps, Link as Way, Report, bluetooth as keyboard};

use crate::{
    Code, Device, Devices, Kind, Layout, Packet, Refusal, Role, Test, Unsupported,
    event::{LinkPace, Reader},
    layout::Tag,
    setup::{Handles, PIECE, Setup, Step, USUAL_POWER, update},
    test::strength,
};

/// What others should know.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum News<'e> {
    /// The role has begun, and others can find the device.
    Ready,
    /// The role cannot be, and nothing else will come.
    Broken(Refusal),
    /// The second core has no room for the services of an app, so the role ends as after [`Host::stop`].
    Impossible(Refusal),
    /// Somebody connected, and has not proven anything yet.
    Connected(Device),
    /// Give one with [`Host::show`], and show it to the person. The other side asks for it.
    CodeWanted,
    /// The other side shows one too. The person says if it is the same, for [`Host::answer`].
    CodesToCompare(Code),
    /// The other side is one that the person trusts, now or from before. A session begins.
    Paired,
    /// Bytes of the session. Say [`Host::emptied`] when all that came was read.
    Received(&'e [u8]),
    /// What the other device wrote to this channel of an app, or a piece of it.
    Written {
        channel: u8,
        starts: bool,
        goes_on: bool,
        bytes: &'e [u8],
    },
    /// The value from [`Host::set`] for this channel did not get out.
    Missed(u8),
    Lamps(Lamps),
    /// The computer goes to sleep, or woke up.
    Sleeps(bool),
    /// The link ended, and the session with it. Others can find the device again.
    Closed(Why),
    /// The answer to [`Host::list`].
    Known(Devices<'e>),
    /// How many packets a test sent or heard.
    Counted(u32),
    /// How strong the air is in a test, in dBm.
    Strength(i16),
    /// The second core does not do the test from [`Host::test`], so nothing goes on.
    TestRefused,
    /// The second core does not send the beacon from [`Host::beacon`], so none goes out.
    BeaconRefused,
}

/// Why a link ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    /// The other side ended it, or is too far away.
    Gone,
    /// The code was wrong, or somebody gave up.
    NotPaired,
    /// Somebody asked for it here.
    Asked,
    /// It sent more than there was room for, so bytes are missing.
    Overrun,
    /// It asked for the session to start over.
    Restart,
    /// It never said that it got a message.
    Silent,
}

/// How long the second core has to answer a command, in milliseconds.
const ANSWER_WITHIN: u64 = 5_000;
/// How long the other side has to say that it got a message. It is Bluetooth's own limit.
const GOT_WITHIN: u64 = 30_000;
/// The radio needs a moment after a link, before it is seen again. Upstream waits 1.3 ms.
const REST: u64 = 2;
/// When the second core has no memory left, until it is asked again.
const FULL_FOR: u64 = 10;
/// After it refused to be seen.
const TRY_AGAIN_AFTER: u64 = 1_000;
/// How long a stop waits for the other side.
const LEAVE_WITHIN: u64 = 2_000;
const STRENGTH_EVERY: u64 = 250;
/// The second core takes no new value while the other side did not say that it got the one before. How long that takes is
/// an assumption: a few of the slowest intervals are a tenth of this.
const TAKEN_WITHIN: u64 = 1_000;

const NO_MEMORY: u8 = 0x64;

/// What changes while the device is on, and has to be told.
const TOLD: [Tag; 4] = [
    Tag::battery(battery::Part::Level),
    Tag::battery(battery::Part::State),
    Tag::serial(serial::Part::Room),
    Tag::serial(serial::Part::Session),
];
const LEVEL: usize = 0;
const STATE: usize = 1;
const ROOM: usize = 2;
const SESSION: usize = 3;

/// What the second core answers to HCI_Read_Local_Version_Information, with the numbers of the Bluetooth standard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LocalVersion {
    /// 0 when nothing is wrong.
    pub status: u8,
    pub hci: u8,
    pub hci_revision: u16,
    pub link: u8,
    pub maker: u16,
    pub link_revision: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Starting(Step),
    Running,
    /// Everything ends, at the latest by then.
    Leaving(u64),
    Stopped,
    Broken,
}

/// What the command on its way is for.
#[derive(Clone, Copy, Debug)]
enum Asked {
    Start(Step),
    /// Nothing depends on the answer.
    Said,
    Told(usize),
    Piece(usize),
    Value(usize),
    Report,
    Show {
        is_fast: bool,
    },
    Hide,
    /// The one in [`Host::beacon_asked`].
    BeaconData,
    /// The same.
    BeaconOn,
    BeaconOff,
    Power(u8),
    TestOn(Test),
    TestOff(Test),
    Count,
    Strength,
    List,
    Version,
    Reset,
}

#[derive(Clone, Copy, Debug)]
struct Waiting {
    asked: Asked,
    command: u16,
    until: u64,
}

/// How others find the device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Seen {
    No,
    Fast { until: u64 },
    Slow,
}

#[derive(Debug)]
struct Link {
    number: u16,
    /// The most bytes in one packet (MTU).
    packet: u16,
    pace: LinkPace,
    /// How often a pace was asked for, and the longest interval that is to be asked for now.
    rounds: u8,
    slowest: Option<u16>,
    is_securing: bool,
    is_paired: bool,
    /// None once it was said.
    asks_to_pair: bool,
    lost_the_keys: bool,
    code: Option<Code>,
    is_comparing: bool,
    answer: Option<bool>,
    leaving: Option<Leaving>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Leaving {
    why: Why,
    was_said: bool,
}

/// What goes to the other side, one at a time.
#[derive(Clone, Copy, Debug)]
enum Outgoing {
    Nothing,
    /// How long it is, how much the second core has, and until when the other side has to say that it got it.
    Message {
        length: usize,
        told: usize,
        until: Option<u64>,
    },
    Report(Report),
    /// The same for a value of an app. Until then it is tried again when the second core says no.
    Value {
        channel: u8,
        length: usize,
        told: usize,
        until: Option<u64>,
    },
}

/// The device by Bluetooth, from the start of a role to its end.
pub struct Host {
    setup: Setup,
    has_tests: bool,
    stage: Stage,
    waiting: Option<Waiting>,
    /// The second core has no memory until then.
    full_until: u64,
    refusal: Option<Refusal>,
    link: Option<Link>,
    seen: Seen,
    was_fast: bool,
    hidden_until: u64,
    battery: [u8; 2],
    room: Room,
    is_untold: [bool; TOLD.len()],
    outgoing: Outgoing,
    message: [u8; Layout::LONGEST_VALUE],
    /// Since it was seen last. Upstream says what an answer has before each time, too.
    has_said_the_name: bool,
    beacon: Option<Beacon>,
    /// What the last command about it was for.
    beacon_asked: Option<Beacon>,
    beacon_data: Option<Beacon>,
    beacon_on: Option<Beacon>,
    test: Option<Test>,
    test_on: Option<Test>,
    has_count: bool,
    power: u8,
    strength_at: u64,
    lists: bool,
    forgets: Option<Device>,
    wants_version: bool,
    version: Option<LocalVersion>,
}

impl Host {
    /// `layout` is what is in [`Role::Own`], and `chip` is the number of the chip, which ST calls UDN.
    pub fn new(role: Role, layout: &Layout, keys: RootKeys, chip: u32, kind: Kind) -> Self {
        Self {
            setup: Setup::new(role, *layout, keys, chip),
            has_tests: kind == Kind::Full && role == Role::Alone,
            stage: Stage::Starting(Step::FIRST),
            waiting: None,
            full_until: 0,
            refusal: None,
            link: None,
            seen: Seen::No,
            was_fast: false,
            hidden_until: 0,
            battery: [0; 2],
            room: Room::new(role.room().unwrap_or(0)),
            is_untold: [false, false, true, true],
            outgoing: Outgoing::Nothing,
            message: [0; Layout::LONGEST_VALUE],
            has_said_the_name: false,
            beacon: None,
            beacon_asked: None,
            beacon_data: None,
            beacon_on: None,
            test: None,
            test_on: None,
            has_count: false,
            power: USUAL_POWER,
            strength_at: 0,
            lists: false,
            forgets: None,
            wants_version: false,
            version: None,
        }
    }

    pub const fn role(&self) -> &Role {
        &self.setup.role
    }

    /// Writes what to say to the second core now. False when that is nothing, as while it still owes an answer.
    #[inline(never)]
    pub fn next(&mut self, now: u64, packet: &mut Packet) -> bool {
        if self.waiting.is_some() || now < self.full_until {
            return false;
        }
        let asked = self.decide(now, packet);
        self.waiting = asked.map(|asked| Waiting { asked, command: packet.number(), until: now + ANSWER_WITHIN });
        asked.is_some()
    }

    /// When to ask for the next one, if nothing is heard before.
    pub fn deadline(&self) -> Option<u64> {
        if let Some(waiting) = &self.waiting {
            return Some(waiting.until);
        }
        let seen = match self.seen {
            Seen::Fast { until } => Some(until),
            Seen::No if self.wants_to_be_seen() => Some(self.hidden_until),
            Seen::No | Seen::Slow => None,
        };
        let got = if let Outgoing::Message { until, .. } = self.outgoing { until } else { None };
        let left = if let Stage::Leaving(until) = self.stage { Some(until) } else { None };
        let strength = self.measures().then_some(self.strength_at);
        let next = [seen, got, left, strength].into_iter().flatten().min();
        if next.is_none() && self.full_until == 0 { None } else { Some(next.unwrap_or(0).max(self.full_until)) }
    }

    /// The second core did not answer in time. It has to start over.
    pub fn is_dead(&self, now: u64) -> bool {
        self.waiting.is_some_and(|waiting| now >= waiting.until)
    }

    /// After [`Host::stop`]: nobody hears anything of the device any more.
    pub fn is_stopped(&self) -> bool {
        self.stage == Stage::Stopped
    }

    /// The last command that the second core refused and that the device can do without. For the log.
    pub fn take_refusal(&mut self) -> Option<Refusal> {
        self.refusal.take()
    }

    /// Ends all that the role does. It is over when [`Host::is_stopped`] says so.
    pub fn stop(&mut self, now: u64) {
        if matches!(self.stage, Stage::Starting(_) | Stage::Running) {
            self.stage = Stage::Leaving(now + LEAVE_WITHIN);
            (self.beacon, self.test) = (None, None);
            self.leave(Why::Asked);
        }
    }

    /// Ends the link, also when it is still pairing.
    pub fn disconnect(&mut self) {
        self.leave(Why::Asked);
    }

    /// The code for [`News::CodeWanted`].
    pub fn show(&mut self, code: Code) {
        if let Some(link) = &mut self.link {
            link.code = Some(code);
        }
    }

    /// Whether both sides show the same code, after [`News::CodesToCompare`].
    pub fn answer(&mut self, is_the_same: bool) {
        if let Some(link) = &mut self.link
            && link.is_comparing
        {
            link.is_comparing = false;
            link.answer = Some(is_the_same);
        }
    }

    /// From 0 to 100, and what [`battery::state`] makes of the rest.
    pub fn battery(&mut self, level: u8, state: u8) {
        let [old_level, old_state] = self.battery;
        self.is_untold[LEVEL] |= level != old_level;
        self.is_untold[STATE] |= state != old_state;
        self.battery = [level, state];
    }

    /// The most bytes that [`Host::send`] takes now. None while there is no session.
    pub fn longest(&self) -> Option<u16> {
        let is_serial = self.setup.role.room().is_some();
        self.open_link().filter(|_| is_serial).map(|link| serial::longest(link.packet))
    }

    /// Whether what was sent before is on its way, or got there when it was a message.
    pub fn is_free(&self) -> bool {
        matches!(self.outgoing, Outgoing::Nothing)
    }

    /// A message of the session. False when it is empty or too long, or when another one is still going.
    pub fn send(&mut self, message: &[u8]) -> bool {
        let is_short = self.longest().is_some_and(|longest| message.len() <= usize::from(longest));
        let Some(room) = self.message.get_mut(..message.len()) else { return false };
        if !is_short || message.is_empty() || !matches!(self.outgoing, Outgoing::Nothing) {
            return false;
        }
        room.copy_from_slice(message);
        self.outgoing = Outgoing::Message { length: message.len(), told: 0, until: None };
        true
    }

    /// The value of a channel of [`Role::Own`] from now on. Who asked to be told is told, and nobody has to be there. False
    /// when the role has no such channel, when it is too long, or when another one is still going.
    pub fn set(&mut self, channel: u8, value: &[u8]) -> bool {
        let is_there = matches!(self.stage, Stage::Starting(_) | Stage::Running)
            && self.setup.handles(Tag::own(channel)).is_some();
        let Some(room) = self.message.get_mut(..value.len()).filter(|_| is_there) else { return false };
        if !matches!(self.outgoing, Outgoing::Nothing) {
            return false;
        }
        room.copy_from_slice(value);
        self.outgoing = Outgoing::Value { channel, length: value.len(), told: 0, until: None };
        true
    }

    /// What is pressed on the keyboard. False when nobody is there, or when another one is still going.
    pub fn report(&mut self, report: Report) -> bool {
        let is_keyboard = matches!(self.setup.role, Role::Keyboard { .. });
        let can = is_keyboard && self.is_free() && self.open_link().is_some();
        if can {
            self.outgoing = Outgoing::Report(report);
        }
        can
    }

    /// All that [`News::Received`] gave was read.
    pub fn emptied(&mut self) {
        if self.open_link().is_some() && self.room.emptied().is_some() {
            self.is_untold[ROOM] = true;
        }
    }

    /// What [`News::Received`] gave did not fit, so bytes are missing and the session ends.
    pub fn overrun(&mut self) {
        self.leave(Why::Overrun);
    }

    /// Beside whatever the role does.
    pub fn beacon(&mut self, beacon: Option<Beacon>) {
        if matches!(self.stage, Stage::Starting(_) | Stage::Running) {
            self.beacon = beacon;
        }
    }

    /// The beacon that is in the air now.
    pub const fn beacon_on(&self) -> Option<&Beacon> {
        self.beacon_on.as_ref()
    }

    pub fn test(&mut self, test: Option<Test>) -> Result<(), Unsupported> {
        if test.is_some() && !(self.has_tests && matches!(self.stage, Stage::Starting(_) | Stage::Running)) {
            return Err(Unsupported);
        }
        self.test = test;
        Ok(())
    }

    /// The test that runs now.
    pub const fn test_on(&self) -> Option<&Test> {
        self.test_on.as_ref()
    }

    /// Which devices are kept. The answer is [`News::Known`].
    pub fn list(&mut self) {
        self.lists = true;
    }

    /// Forgets one device. It is still there when the second core refuses.
    pub fn forget(&mut self, device: Device) {
        self.forgets = Some(device);
    }

    /// Asks what the second core is. The answer is in [`Host::take_version`].
    pub fn ask_version(&mut self) {
        self.wants_version = true;
    }

    pub fn take_version(&mut self) -> Option<LocalVersion> {
        self.version.take()
    }

    fn leave(&mut self, why: Why) {
        if let Some(link) = &mut self.link {
            link.leaving.get_or_insert(Leaving { why, was_said: false });
        }
    }

    /// The link while it has a session.
    fn open_link(&self) -> Option<&Link> {
        self.link.as_ref().filter(|link| link.is_paired && link.leaving.is_none())
    }

    fn wants_to_be_seen(&self) -> bool {
        self.stage == Stage::Running && self.link.is_none() && self.setup.role.profile().is_some()
    }

    fn measures(&self) -> bool {
        matches!(self.test_on, Some(Test::Listen { .. } | Test::Strength { .. })) && self.test_on == self.test
    }

    fn decide(&mut self, now: u64, packet: &mut Packet) -> Option<Asked> {
        match self.stage {
            Stage::Stopped | Stage::Broken => return None,
            Stage::Starting(step) => return self.setup.command(step, packet).map(|_| Asked::Start(step)),
            Stage::Running => {}
            Stage::Leaving(until) => {
                let is_quiet =
                    self.link.is_none() && self.seen == Seen::No && self.beacon_on.is_none() && self.test_on.is_none();
                if is_quiet || now >= until {
                    packet.start(0x0C03);
                    return Some(Asked::Reset);
                }
            }
        }
        if let Outgoing::Message { until: Some(until), .. } = self.outgoing
            && now >= until
        {
            self.leave(Why::Silent);
        }
        None.or_else(|| self.link.as_mut()?.decide(packet).map(|()| Asked::Said))
            .or_else(|| self.decide_values(packet))
            .or_else(|| self.decide_outgoing(packet))
            .or_else(|| self.decide_beacon(packet))
            .or_else(|| self.decide_seen(now, packet))
            .or_else(|| self.decide_test(now, packet))
            .or_else(|| self.decide_devices(packet))
    }

    #[inline(never)]
    fn decide_values(&mut self, packet: &mut Packet) -> Option<Asked> {
        while let Some(value) = self.is_untold.iter().position(|is_untold| *is_untold) {
            self.is_untold[value] = false;
            let is_open = self.open_link().is_some();
            let bytes: &[u8] = match value {
                LEVEL | STATE => &self.battery[value..=value],
                ROOM => &if is_open { self.room.value() } else { [0; 4] },
                _ => &serial::session(is_open),
            };
            // This role may not have it.
            if let Some(handles) = self.setup.handles(TOLD[value]) {
                update(packet, handles, bytes);
                return Some(Asked::Told(value));
            }
        }
        None
    }

    #[inline(never)]
    fn decide_outgoing(&self, packet: &mut Packet) -> Option<Asked> {
        const TELL_NOBODY: u8 = 0;
        const TELL: u8 = 1;
        const ASK_IF_IT_CAME: u8 = 2;
        if let Outgoing::Value { channel, length, told, .. } = self.outgoing {
            let handles = self.setup.handles(Tag::own(channel))?;
            if length <= PIECE {
                update(packet, handles, self.message.get(..length)?);
                return Some(Asked::Value(length));
            }
            let layout = &self.setup.layout;
            let end = match () {
                () if layout.can(channel, Properties::NOTIFY) => TELL,
                () if layout.can(channel, Properties::INDICATE) => ASK_IF_IT_CAME,
                () => TELL_NOBODY,
            };
            return self.piece(packet, handles, [length, told], end).map(Asked::Value);
        }
        self.open_link()?;
        match self.outgoing {
            Outgoing::Message { length, told, until: None } => {
                let handles = self.setup.handles(Tag::serial(serial::Part::Send))?;
                self.piece(packet, handles, [length, told], ASK_IF_IT_CAME).map(Asked::Piece)
            }
            Outgoing::Report(report) => {
                let part = match report {
                    Report::Keyboard(_) => keyboard::Part::Keyboard,
                    Report::Mouse(_) => keyboard::Part::Mouse,
                    Report::Media(_) => keyboard::Part::Media,
                };
                let handles = self.setup.handles(Tag::keyboard(part))?;
                update(packet, handles, &report.bytes(Way::Bluetooth)?);
                Some(Asked::Report)
            }
            Outgoing::Nothing | Outgoing::Message { until: Some(_), .. } | Outgoing::Value { .. } => None,
        }
    }

    /// The next piece of what goes out, and where it ends. After the last one the other side is told, `at_the_end` how.
    fn piece(
        &self,
        packet: &mut Packet,
        handles: Handles,
        [length, told]: [usize; 2],
        at_the_end: u8,
    ) -> Option<usize> {
        let end = length.min(told + PIECE);
        let piece = self.message.get(told..end)?;
        packet
            .start(0xFD2C)
            .word(0)
            .word(handles.service)
            .word(handles.characteristic)
            .byte(if end == length { at_the_end } else { 0 })
            .word(length as u16)
            .word(told as u16)
            .counted(piece);
        Some(end)
    }

    #[inline(never)]
    fn decide_beacon(&mut self, packet: &mut Packet) -> Option<Asked> {
        if self.beacon == self.beacon_on {
            return None;
        }
        self.beacon_asked = self.beacon;
        let is_told = match (&self.beacon_on, &self.beacon) {
            // The data may change while it goes out, and nothing else.
            (Some(on), Some(wanted))
                if (on.address, on.kind, on.pace, on.power)
                    == (wanted.address, wanted.kind, wanted.pace, wanted.power) =>
            {
                false
            }
            (Some(_), _) | (_, None) => {
                packet.start(0xFCB1);
                return Some(Asked::BeaconOff);
            }
            (None, Some(wanted)) => self.beacon_data.is_some_and(|told| told.data() == wanted.data()),
        };
        let wanted = self.beacon.as_ref()?;
        if !is_told {
            packet.start(0xFCB2).counted(wanted.data());
            return Some(Asked::BeaconData);
        }
        const ALL_CHANNELS: u8 = 7;
        packet
            .start(0xFCB0)
            .word(wanted.pace.least)
            .word(wanted.pace.most)
            .byte(ALL_CHANNELS)
            .byte(wanted.kind as u8)
            .bytes(&wanted.address.reversed())
            .byte(wanted.power.step());
        Some(Asked::BeaconOn)
    }

    #[inline(never)]
    fn decide_seen(&mut self, now: u64, packet: &mut Packet) -> Option<Asked> {
        let wants_to_be_seen = self.wants_to_be_seen();
        let is_due = match self.seen {
            Seen::No => wants_to_be_seen && now >= self.hidden_until,
            Seen::Fast { until } => !wants_to_be_seen || now >= until,
            Seen::Slow => !wants_to_be_seen,
        };
        if !is_due {
            return None;
        }
        if self.seen != Seen::No {
            packet.start(0xFC81);
            return Some(Asked::Hide);
        }
        const WHOLE_NAME: u8 = 0x09;
        const SOME_SERVICES: u8 = 0x02;
        const ALL_SERVICES: u8 = 0x07;
        let profile = self.setup.role.profile()?;
        let name = profile.name.as_str().as_bytes();
        if let Uuid::Long(_) = profile.service
            && !core::mem::replace(&mut self.has_said_the_name, true)
        {
            // Both do not fit in the 31 bytes of a signal. Who sees the service asks for the name.
            const ROOM: usize = 31;
            let used = name.len() + 2;
            let rest = [0; ROOM];
            packet.start(0x2009).bytes(&[used as u8, used as u8 - 1, WHOLE_NAME]).bytes(name).bytes(rest.get(used..)?);
            return Some(Asked::Said);
        }
        let pace = if self.was_fast { SLOW } else { FAST };
        packet.start(0xFC83).byte(0).word(pace.least).word(pace.most).bytes(&[0, 0]);
        match profile.service {
            Uuid::Short(service) => {
                packet.byte(name.len() as u8 + 1).byte(WHOLE_NAME).bytes(name);
                packet.bytes(&[3, SOME_SERVICES]).word(service);
            }
            Uuid::Long(service) => _ = packet.bytes(&[0, 17, ALL_SERVICES]).bytes(&service.to_le_bytes()),
        }
        packet.bytes(&[0; 4]);
        Some(Asked::Show { is_fast: !self.was_fast })
    }

    #[inline(never)]
    fn decide_test(&mut self, now: u64, packet: &mut Packet) -> Option<Asked> {
        if self.measures() && now >= self.strength_at {
            packet.start(0xFC32);
            return Some(Asked::Strength);
        }
        if self.has_count {
            packet.start(0xFC14);
            return Some(Asked::Count);
        }
        if self.test != self.test_on
            && let Some(on) = self.test_on
        {
            packet.start(match on {
                Test::Carrier { .. } => 0xFC16,
                Test::Send { .. } | Test::Listen { .. } => 0x201F,
                Test::Strength { .. } => 0xFC34,
            });
            return Some(Asked::TestOff(on));
        }
        // From here on nothing is on, or what is on is what was wanted.
        let wanted_power = match (self.test_on, self.test) {
            (Some(_), _) => return None,
            (None, Some(Test::Carrier { power, .. })) => power.step(),
            (None, _) => USUAL_POWER,
        };
        if self.power != wanted_power {
            packet.start(0xFC0F).bytes(&[1, wanted_power]);
            return Some(Asked::Power(wanted_power));
        }
        let test = self.test?;
        match test {
            Test::Carrier { channel, .. } => packet.start(0xFC15).bytes(&[channel.number(), 0]),
            Test::Send { channel, pattern, speed } => {
                const BYTES: u8 = 0x25;
                packet.start(0x2034).bytes(&[channel.number(), BYTES, pattern as u8, speed as u8])
            }
            Test::Listen { channel, speed } => packet.start(0x2033).bytes(&[channel.number(), speed as u8, 0]),
            Test::Strength { channel } => packet.start(0xFC33).byte(channel.number()),
        };
        Some(Asked::TestOn(test))
    }

    #[inline(never)]
    fn decide_devices(&mut self, packet: &mut Packet) -> Option<Asked> {
        if let Some(Device { address, kind }) = self.forgets.take() {
            packet.start(0xFCAA).byte(kind).bytes(&address.reversed());
            return Some(Asked::Said);
        }
        if core::mem::take(&mut self.lists) {
            packet.start(0xFCA3);
            return Some(Asked::List);
        }
        if core::mem::take(&mut self.wants_version) {
            packet.start(0x1001);
            return Some(Asked::Version);
        }
        None
    }

    /// A packet from the second core, without the byte that says that it is an event. It begins with the kind of the event
    /// and its length. What does not matter, or makes no sense, changes nothing.
    pub fn heard<'e>(&mut self, packet: &'e [u8], now: u64) -> Option<News<'e>> {
        let mut packet = Reader::new(packet);
        let kind = packet.byte();
        packet.byte();
        match kind {
            0x05 => {
                let (status, number) = (packet.byte(), packet.word());
                packet.whole().filter(|_| status == 0)?;
                let link = self.link.take_if(|open| open.number == number)?;
                if !matches!(self.outgoing, Outgoing::Value { .. }) {
                    self.outgoing = Outgoing::Nothing;
                }
                self.hidden_until = now + REST;
                (self.is_untold[ROOM], self.is_untold[SESSION]) = (true, true);
                Some(News::Closed(link.leaving.map_or(Why::Gone, |leaving| leaving.why)))
            }
            // The answer to a command, 0 when all went well, and what else it says. The second says nothing else.
            0x0E | 0x0F => {
                let first = packet.byte();
                let (command, status) = if kind == 0x0E {
                    (packet.word(), packet.byte())
                } else {
                    packet.byte();
                    (packet.word(), first)
                };
                let rest = packet.whole()?;
                let waiting = self.waiting.take_if(|waiting| waiting.command == command)?;
                self.answered(waiting, status, if kind == 0x0E { rest } else { &[] }, now)
            }
            0x3E => {
                let (kind, status) = (packet.byte(), packet.byte());
                let number = packet.word();
                if status != 0 {
                    return None;
                }
                if kind == 0x03 {
                    let pace = packet.pace();
                    packet.whole()?;
                    let link = self.link.as_mut()?;
                    link.pace = pace;
                    link.check_pace();
                    return None;
                }
                if !matches!(kind, 0x01 | 0x0A) {
                    return None;
                }
                let _role = packet.byte();
                let device = packet.device();
                if kind == 0x0A {
                    // Which passing addresses the two use.
                    (0..12).for_each(|_| _ = packet.byte());
                }
                let pace = packet.pace();
                packet.whole()?;
                let asks_to_pair = self.setup.role.profile()?.pairing != Pairing::Open;
                self.link = Some(Link::new(number, pace, asks_to_pair));
                (self.seen, self.was_fast) = (Seen::No, false);
                if matches!(self.stage, Stage::Leaving(_)) {
                    self.leave(Why::Asked);
                }
                Some(News::Connected(device))
            }
            0xFF => self.heard_of_the_link(packet),
            _ => None,
        }
    }

    /// The events that only ST has.
    fn heard_of_the_link<'e>(&mut self, mut packet: Reader<'e>) -> Option<News<'e>> {
        let kind = packet.word();
        // There is memory again for what is to be sent.
        if kind == 0x0C16 {
            self.full_until = 0;
            return None;
        }
        let link = self.link.as_mut()?;
        match kind {
            // The other side starts to pair, or to use the keys that both have.
            0x0404 => {
                link.is_securing = true;
                link.check_pace();
                return None;
            }
            // It lost the keys that this side still has.
            0x0405 => {
                link.lost_the_keys = true;
                return None;
            }
            _ => {}
        }
        // The rest are about one link, and there is only one.
        packet.word();
        match kind {
            // It said yes or no to the pace that was asked for.
            0x0800 => {
                let refusal = packet.word();
                packet.whole().filter(|_| refusal != 0)?;
                link.check_pace();
            }
            0x0C03 => {
                let bytes = packet.word();
                packet.whole()?;
                link.packet = bytes;
            }
            _ if link.leaving.is_some() => {}
            0x0401 => {
                let failure = packet.byte();
                packet.whole()?;
                if failure != 0 {
                    self.leave(Why::NotPaired);
                } else if !link.is_paired {
                    (link.is_paired, link.is_securing) = (true, true);
                    link.check_pace();
                    if let Some(room) = self.setup.role.room() {
                        self.room = Room::new(room);
                    }
                    (self.is_untold[ROOM], self.is_untold[SESSION]) = (true, true);
                    return Some(News::Paired);
                }
            }
            0x0402 => return packet.whole().map(|_| News::CodeWanted),
            0x0409 => {
                let value = u32::from(packet.word()) | u32::from(packet.word()) << 16;
                packet.whole()?;
                link.is_comparing = true;
                return Some(News::CodesToCompare(Code::told(value)));
            }
            0x0C01 if link.is_paired => {
                let (place, offset, length) = (packet.word(), packet.word(), packet.word());
                let bytes = packet.whole()?.get(..length.into())?;
                // The highest bit is that more of the same is to come.
                return self.written(place, offset & 0x7FFF, offset & 0x8000 != 0, bytes);
            }
            // The other side got the message.
            0x0C17 => {
                packet.whole()?;
                if let Outgoing::Message { until: Some(_), .. } = self.outgoing {
                    self.outgoing = Outgoing::Nothing;
                }
            }
            _ => {}
        }
        None
    }

    fn written<'e>(&mut self, place: u16, offset: u16, goes_on: bool, bytes: &'e [u8]) -> Option<News<'e>> {
        const RECEIVE: Tag = Tag::serial(serial::Part::Receive);
        const RESTART: Tag = Tag::serial(serial::Part::Session);
        const LAMPS: Tag = Tag::keyboard(keyboard::Part::Lamps);
        const SLEEP: Tag = Tag::keyboard(keyboard::Part::Sleep);
        let to_an_app = |channel| Some(News::Written { channel, starts: offset == 0, goes_on, bytes });
        let is_of_an_app = matches!(self.setup.role, Role::Serial { .. });
        match self.setup.part_at(place)? {
            RECEIVE if is_of_an_app => {
                // Whoever takes these says when some of them were lost.
                _ = self.room.receive(bytes.len() as u16);
                to_an_app(0)
            }
            RECEIVE => {
                if self.room.receive(bytes.len() as u16).is_err() {
                    self.leave(Why::Overrun);
                    return None;
                }
                Some(News::Received(bytes))
            }
            RESTART if !is_of_an_app && offset == 0 && serial::wants_restart(bytes) => {
                self.leave(Why::Restart);
                None
            }
            LAMPS => Lamps::read(Way::Bluetooth, bytes).map(News::Lamps),
            SLEEP => bytes.first().map(|is_awake| News::Sleeps(*is_awake == 0)),
            tag => tag.channel().and_then(to_an_app),
        }
    }

    fn answered<'e>(&mut self, waiting: Waiting, status: u8, rest: &'e [u8], now: u64) -> Option<News<'e>> {
        let refusal = Refusal { command: waiting.command, status };
        let is_done = status == 0;
        if !is_done && status != NO_MEMORY {
            self.refusal = Some(refusal);
        }
        self.full_until = if status == NO_MEMORY { now + FULL_FOR } else { 0 };
        match waiting.asked {
            Asked::Start(step) => {
                // It can be told to stop meanwhile.
                if !matches!(self.stage, Stage::Starting(_)) {
                    return None;
                }
                if !is_done && step.is_of_a_service() && matches!(self.setup.role, Role::Own { .. }) {
                    self.stop(now);
                    return Some(News::Impossible(refusal));
                }
                if !is_done && step.is_vital() {
                    self.stage = Stage::Broken;
                    return Some(News::Broken(refusal));
                }
                self.setup.answered(step, rest);
                if let Some(next) = self.setup.after(step) {
                    self.stage = Stage::Starting(next);
                    return None;
                }
                self.stage = Stage::Running;
                return Some(News::Ready);
            }
            Asked::Said => {}
            Asked::Told(value) => self.is_untold[value] |= status == NO_MEMORY,
            Asked::Piece(end) => {
                if let Outgoing::Message { length, told, until } = &mut self.outgoing {
                    if is_done {
                        *told = end;
                        *until = (end == *length).then_some(now + GOT_WITHIN);
                    } else if status != NO_MEMORY {
                        // The other side would miss these bytes, and not know it.
                        self.leave(Why::Silent);
                    }
                }
            }
            Asked::Value(end) => return self.took_the_value(end, status, now),
            Asked::Report => {
                if status != NO_MEMORY {
                    self.outgoing = Outgoing::Nothing;
                }
            }
            Asked::Show { is_fast } => {
                self.has_said_the_name = false;
                if !is_done {
                    self.hidden_until = now + TRY_AGAIN_AFTER;
                } else if self.link.is_none() {
                    let until = now + u64::from(FAST_SECONDS) * 1000;
                    self.seen = if is_fast { Seen::Fast { until } } else { Seen::Slow };
                }
            }
            Asked::Hide => {
                // Somebody can connect just before, and then there is nothing to hide.
                self.was_fast = self.link.is_none() && matches!(self.seen, Seen::Fast { .. });
                self.seen = Seen::No;
            }
            Asked::BeaconData if is_done => {
                self.beacon_data = self.beacon_asked;
                if self.beacon_on.is_some() {
                    self.beacon_on = self.beacon_asked;
                }
            }
            Asked::BeaconOn if is_done => self.beacon_on = self.beacon_asked,
            Asked::BeaconData | Asked::BeaconOn => {
                if status != NO_MEMORY {
                    self.beacon = None;
                    return Some(News::BeaconRefused);
                }
            }
            Asked::BeaconOff => self.beacon_on = None,
            Asked::Power(step) => {
                // One that it does not have is not tried for ever.
                self.power = step;
            }
            Asked::TestOn(test) => {
                if is_done {
                    (self.test_on, self.strength_at) = (Some(test), now + STRENGTH_EVERY);
                } else {
                    self.test = None;
                    return Some(News::TestRefused);
                }
            }
            Asked::TestOff(test) => {
                self.test_on = None;
                self.has_count = matches!(test, Test::Send { .. });
                if let (Test::Listen { .. }, Some(count)) = (test, rest.first_chunk()) {
                    return Some(News::Counted(u16::from_le_bytes(*count).into()));
                }
            }
            Asked::Count => {
                self.has_count = false;
                return rest.first_chunk().map(|count| News::Counted(u32::from_le_bytes(*count)));
            }
            Asked::Strength => {
                self.strength_at = now + STRENGTH_EVERY;
                return rest.first_chunk().filter(|_| is_done).map(|raw| News::Strength(strength(*raw)));
            }
            Asked::List => return Some(News::Known(Devices(rest.get(1..).unwrap_or(&[])))),
            Asked::Version => self.version = Some(LocalVersion::read(status, rest)),
            Asked::Reset => {
                self.stage = Stage::Stopped;
                (self.link, self.seen) = (None, Seen::No);
                (self.beacon_on, self.test_on) = (None, None);
            }
        }
        None
    }

    fn took_the_value(&mut self, end: usize, status: u8, now: u64) -> Option<News<'static>> {
        let is_linked = self.open_link().is_some();
        let Outgoing::Value { channel, length, told, until } = &mut self.outgoing else { return None };
        let channel = *channel;
        if status == 0 {
            *told = end;
            if end == *length {
                self.outgoing = Outgoing::Nothing;
            }
            return None;
        }
        let asks = self.setup.layout.can(channel, Properties::INDICATE);
        let is_waiting = is_linked && asks && now < *until.get_or_insert(now + TAKEN_WITHIN);
        if status == NO_MEMORY || is_waiting {
            self.full_until = now + FULL_FOR;
            return None;
        }
        self.outgoing = Outgoing::Nothing;
        Some(News::Missed(channel))
    }
}

impl LocalVersion {
    fn read(status: u8, said: &[u8]) -> Self {
        let [hci, h0, h1, link, m0, m1, l0, l1] = said.first_chunk().copied().unwrap_or_default();
        let [hci_revision, maker, link_revision] = [[h0, h1], [m0, m1], [l0, l1]].map(u16::from_le_bytes);
        Self { status, hci, hci_revision, link, maker, link_revision }
    }
}

impl Link {
    const fn new(number: u16, pace: LinkPace, asks_to_pair: bool) -> Self {
        Self {
            number,
            packet: 23,
            pace,
            rounds: 0,
            slowest: None,
            is_securing: false,
            is_paired: false,
            asks_to_pair,
            lost_the_keys: false,
            code: None,
            is_comparing: false,
            answer: None,
            leaving: None,
        }
    }

    /// Asks for the fastest first, and then for whatever still serves. Before the other side starts to pair it is too
    /// early, and one that refuses again and again is left alone.
    const fn check_pace(&mut self) {
        const MOST_ROUNDS: u8 = 4;
        let slowest = if self.rounds == 0 { *INTERVAL.start() } else { *INTERVAL.end() };
        let is_right = self.pace.interval >= *INTERVAL.start() && self.pace.interval <= slowest;
        if self.is_securing && !is_right && self.rounds < MOST_ROUNDS {
            self.rounds += 1;
            self.slowest = Some(slowest);
        }
    }

    fn decide(&mut self, packet: &mut Packet) -> Option<()> {
        let link = self.number;
        if let Some(leaving) = &mut self.leaving {
            if leaving.was_said {
                return None;
            }
            leaving.was_said = true;
            const NOT_PROVEN: u8 = 0x05;
            const ENDED_BY_A_PERSON: u8 = 0x13;
            packet.start(0xFC93).word(link).byte(if leaving.why == Why::NotPaired {
                NOT_PROVEN
            } else {
                ENDED_BY_A_PERSON
            });
        } else if let Some(code) = self.code.take() {
            packet.start(0xFC88).word(link).long(code.value());
        } else if let Some(is_the_same) = self.answer.take() {
            packet.start(0xFCA5).word(link).byte(is_the_same.into());
        } else if core::mem::take(&mut self.lost_the_keys) {
            packet.start(0xFC95).word(link);
        } else if core::mem::take(&mut self.asks_to_pair) {
            packet.start(0xFC8D).word(link);
        } else {
            let slowest = self.slowest.take()?;
            let LinkPace { latency, timeout, .. } = self.pace;
            packet.start(0xFD81).word(link).word(*INTERVAL.start()).word(slowest).word(latency).word(timeout);
        }
        Some(())
    }
}
