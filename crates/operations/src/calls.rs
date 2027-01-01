// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;
use core::convert::Infallible;
use core::future::{Future, poll_fn};
use core::task::Poll;

use embassy_futures::select::{Either, select};
use oxiflipper_app::Needs;
use oxiflipper_console::{
    Act, Arguments, Called, Command, Commands, Effect, Heard, Hears, List, Next, Page, Runner, Running, Shell, Wrong,
};
use oxiflipper_device::{self as device, BasicCommands, Card, Device, pins::Pins as _};
use oxiflipper_ports::{Stop, WakerSlot};
use oxiflipper_protocol::oxi::ProblemCode;

use crate::{
    PinsDoor, Turns,
    meeting::{Ask, Meeting, Read, Said},
    turns::Refused,
};

/// How often a command that waits for the person looks whether they stopped it, in milliseconds.
const LOOK_EVERY: u64 = 50;

/// How long the code of a [`Family`] without drivers stays for the next command, in milliseconds. A script sends one right
/// after the other.
const STAYS_FOR: u64 = 300;

/// Commands that are in one file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Family {
    /// The one with the files of the card.
    Files,
    /// Those about the device itself that can do without it when there is no card.
    Device,
    Infrared,
    /// The command of that area with the remotes for many devices.
    InfraredUniversal,
    /// The command of that area with the signals of a file.
    InfraredFiles,
    Rfid,
    /// The command of that area that writes a tag.
    RfidWrites,
    /// The command of that area that acts as one.
    RfidActs,
    /// The commands of that area with the pulses of a tag.
    RfidRaw,
    Ibutton,
    Subghz,
    /// The commands of that area that send what is in no file.
    SubghzSends,
    /// The one that sends a file.
    SubghzFiles,
    /// The one that talks with others.
    SubghzChat,
    /// Those that make a file with the keys of makers.
    SubghzKeys,
    Buzzer,
    Pins,
    Bluetooth,
    Nfc,
    /// The one with the pages of an Ultralight.
    NfcPages,
    /// The commands of that area that say what a card is, or have to do with its file.
    NfcFiles,
    /// The command that installs a package of a firmware.
    Updates,
    /// The same one with a copy of the settings.
    Copies,
}

const OWN: List = List::Both(&device::FILES, &List::Both(&device::DEVICE, &device::ABOUT));
const RADIOS: List = List::Both(&device::infrared::LIST, &List::Both(&device::rfid::LIST, &CONTACTS));
const CONTACTS: List = List::Both(&device::contacts::LIST, &device::subghz::LIST);
const REST: List = List::Both(&NEAR, &List::Both(&SOUNDS, &device::updates::LIST));
const SOUNDS: List = List::Both(&device::buzzer::LIST, &device::pins::LIST);
const NEAR: List = List::Both(&device::nfc::LIST, &device::bluetooth::LIST);

impl Family {
    const ALL: [(Self, &'static List); 12] = [
        (Self::Files, &device::FILES),
        (Self::Device, &device::DEVICE),
        (Self::Device, &device::ABOUT),
        (Self::Infrared, &device::infrared::LIST),
        (Self::Rfid, &device::rfid::LIST),
        (Self::Ibutton, &device::contacts::LIST),
        (Self::Subghz, &device::subghz::LIST),
        (Self::Buzzer, &device::buzzer::LIST),
        (Self::Pins, &device::pins::LIST),
        (Self::Bluetooth, &device::bluetooth::LIST),
        (Self::Nfc, &device::nfc::LIST),
        (Self::Updates, &device::updates::LIST),
    ];

    /// The commands that are in a file beside that of their area: by the first word after the name, or for NFC by the name
    /// itself.
    const APART: [(Self, &'static str, Self); 15] = [
        (Self::Infrared, "universal", Self::InfraredUniversal),
        (Self::Infrared, "decode", Self::InfraredFiles),
        (Self::Rfid, "write", Self::RfidWrites),
        (Self::Rfid, "emulate", Self::RfidActs),
        (Self::Rfid, "raw_read", Self::RfidRaw),
        (Self::Rfid, "raw_emulate", Self::RfidRaw),
        (Self::Rfid, "raw_analyze", Self::RfidRaw),
        (Self::Subghz, "tx", Self::SubghzSends),
        (Self::Subghz, "tx_carrier", Self::SubghzSends),
        (Self::Subghz, "tx_from_file", Self::SubghzFiles),
        (Self::Subghz, "chat", Self::SubghzChat),
        (Self::Subghz, "encrypt_keeloq", Self::SubghzKeys),
        (Self::Subghz, "encrypt_raw", Self::SubghzKeys),
        (Self::Updates, "backup", Self::Copies),
        (Self::Updates, "restore", Self::Copies),
    ];
    const NFC_APART: [(Self, &'static str, Self); 4] = [
        (Self::Nfc, "mfu", Self::NfcPages),
        (Self::Nfc, "scanner", Self::NfcFiles),
        (Self::Nfc, "dump", Self::NfcFiles),
        (Self::Nfc, "emulate", Self::NfcFiles),
    ];

    fn of(command: Command, mut arguments: Arguments<'_>) -> Option<Self> {
        let (family, _) = *Self::ALL.iter().find(|(_, list)| list.has(command))?;
        let (word, apart) = match family {
            Self::Nfc => (command.name(), &Self::NFC_APART[..]),
            _ => (arguments.word().unwrap_or_default(), &Self::APART[..]),
        };
        // In infrared a longer word that starts with one of these is taken for it.
        let is_it = |name| word == name || family == Self::Infrared && word.starts_with(name);
        let part = apart.iter().find(|(of, name, _)| *of == family && is_it(*name));
        Some(part.map_or(family, |(.., part)| *part))
    }

    /// Nobody else can have what it needs, so what read the line goes on with it.
    const fn has_no_drivers(self) -> bool {
        matches!(self, Self::Files | Self::Device)
    }
}

/// Which commands are to be there, and with what.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Wanted {
    pub family: Family,
    /// What was lent for them. It is none where they only read the line, or files.
    pub needs: Option<Needs>,
    /// What they are there to do. There is none when they only read the line.
    pub begins: Option<Effect>,
}

/// Why the code of a command is not there.
#[derive(Clone, Copy, PartialEq, Eq, Debug, oxiflipper_ui::Stays)]
#[stays(oxiflipper_ui::Stays)]
pub enum Absent {
    NoCard,
    /// It is not on the card, or it is that of another firmware.
    NoFile,
    /// It is damaged, or the card did not give it.
    Unread,
    NoRoom,
    /// This firmware has no file with it.
    NotYet,
    /// The device never got the key that it asks for.
    NoKey,
    /// Somebody else has the card, or took what the command had.
    Busy,
    /// The device turns off, or starts again.
    Ends,
}

impl Absent {
    pub const fn text(self) -> &'static str {
        match self {
            Self::NoCard => "\x1b[31mthis command is on the SD card, and there is none in the Flipper\x1b[0m",
            Self::NoFile => {
                "\x1b[31mthis command is not on the SD card. Copy the files of this firmware to it again\x1b[0m"
            }
            Self::Unread => {
                "\x1b[31mthe file of this command cannot be read. Copy the files of this firmware to the SD card \
                 again\x1b[0m"
            }
            Self::NoRoom => {
                "\x1b[31mthere is no memory for this command now. Close what is open on the Flipper first\x1b[0m"
            }
            Self::NotYet => "\x1b[31mthis firmware cannot do that yet\x1b[0m",
            Self::NoKey => "\x1b[31mthis Flipper does not have the key that these files are encrypted with\x1b[0m",
            Self::Busy => "\x1b[31msomething else on the Flipper has what this command needs. Try it again\x1b[0m",
            Self::Ends => "\x1b[31mthe Flipper is turning off\x1b[0m",
        }
    }
}

/// Where the command line, which is always there, and commands that are only there when somebody uses them come together.
///
/// The command line has a [`Caller`]. The task of the one who [keeps](Calls::keep) the commands brings those that are
/// wanted, and gives them the drivers. It lives in a `static` of the firmware, and there is one, because one command runs
/// at a time.
pub struct Calls {
    pub turns: Turns,
    pub(crate) meeting: Meeting,
    wanted: Cell<Option<Wanted>>,
    /// Another one each time that something else is wanted.
    number: Cell<u32>,
    /// Somebody has the drivers, or the memory.
    is_there: Cell<bool>,
    absent: Cell<Absent>,
    /// The [`PinsDoor`] of the command line, by its number.
    pub(crate) pins: Cell<usize>,
    keeper: WakerSlot,
    caller: WakerSlot,
}

impl Default for Calls {
    fn default() -> Self {
        Self::new()
    }
}

impl Calls {
    pub const fn new() -> Self {
        Self {
            turns: Turns::new(),
            meeting: Meeting::new(),
            wanted: Cell::new(None),
            number: Cell::new(0),
            is_there: Cell::new(false),
            absent: Cell::new(Absent::NoFile),
            pins: Cell::new(usize::MAX),
            keeper: WakerSlot::new(),
            caller: WakerSlot::new(),
        }
    }

    fn want(&self, wanted: Option<Wanted>) {
        self.number.set(self.number.get().wrapping_add(1));
        self.wanted.set(wanted);
        self.keeper.wake();
    }

    fn bring(&self, wanted: Wanted) {
        self.meeting.begin();
        self.want(Some(wanted));
    }

    /// Until whoever was there gave back the memory and the drivers.
    async fn send_away(&self) {
        self.want(None);
        poll_fn(|cx| {
            self.caller.register(cx.waker());
            if self.is_there.get() { Poll::Pending } else { Poll::Ready(()) }
        })
        .await;
        self.meeting.end();
    }

    /// Answers for a command whose code is not there while `work` goes on for it. Back stops that at once.
    pub(crate) async fn hold<T>(&self, until: Option<u64>, stop: &Stop, work: impl Future<Output = T>) -> T {
        let back = poll_fn(|cx| {
            if self.turns.poll_stopped(cx).is_ready() {
                stop.stop();
            }
            Poll::<Infallible>::Pending
        });
        match select(back, self.meeting.hold(until, stop, work)).await {
            Either::First(never) => match never {},
            Either::Second(done) => done,
        }
    }

    /// Has the commands there that are wanted, one family after the other, and drops them once they are not wanted any
    /// more. `does` gives them all that they need, and is over when they cannot come.
    pub async fn keep(&self, mut does: impl AsyncFnMut(Wanted) -> Absent) -> ! {
        loop {
            let wanted = poll_fn(|cx| {
                self.keeper.register(cx.waker());
                self.wanted.take().map_or(Poll::Pending, Poll::Ready)
            })
            .await;
            let number = self.number.get();
            let is_unwanted = poll_fn(|cx| {
                self.keeper.register(cx.waker());
                if self.number.get() == number { Poll::Pending } else { Poll::Ready(()) }
            });
            self.is_there.set(true);
            if let Either::Second(absent) = select(is_unwanted, does(wanted)).await {
                self.absent.set(absent);
                self.meeting.end();
            }
            self.is_there.set(false);
            self.caller.wake();
        }
    }
}

/// All commands that are not always there, for the command line.
pub struct Caller<'c> {
    calls: &'c Calls,
    /// Whose code is still there after its command.
    stays: Option<(Family, Stays)>,
    /// The pins that its commands set. They stay so while other commands come and go.
    pins: Option<PinsDoor<'c>>,
    /// The command that is read, and how far it is.
    family: Family,
    read: Read,
    now: Now,
}

/// Why code stays after its command.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stays {
    /// It left something on. The effect is that of what it left on.
    On(Effect),
    /// For the next command, until this time.
    Until(u64),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Now {
    /// Only what is wrong with its line is to be said, by whoever read it.
    Says,
    Waits,
    GoesOn,
}

impl<'c> Caller<'c> {
    pub const LIST: &'static List = &List::Both(&OWN, &List::Both(&RADIOS, &REST));

    pub fn new(calls: &'c Calls) -> Self {
        let pins = PinsDoor::open(&calls.turns);
        calls.pins.set(pins.as_ref().map_or(usize::MAX, PinsDoor::number));
        Self { calls, stays: None, pins, family: Family::Files, read: Read::NOTHING, now: Now::Says }
    }

    /// Ends what is there, once it did the last thing that it is asked for, and waits until the memory and what was lent are
    /// free.
    async fn finish(&mut self, last: Option<Ask>) {
        if let Some(last) = last {
            self.calls.meeting.ask(last).await;
        }
        self.calls.send_away().await;
        self.calls.turns.end();
        self.stays = None;
    }

    /// What is there has to let go of first.
    fn left_on(&self) -> Option<Ask> {
        matches!(self.stays, Some((_, Stays::On(_)))).then_some(Ask::Release)
    }

    fn bring(&self, needs: Option<Needs>, begins: Option<Effect>) {
        self.calls.bring(Wanted { family: self.family, needs, begins });
    }

    async fn start(&mut self, command: Option<Command>, arguments: Arguments<'_>) -> Result<Called, Wrong> {
        let Some(command) = command else { return Err(Wrong::Unknown) };
        let calls = self.calls;
        self.family = Family::of(command, arguments).ok_or(Wrong::Say(Absent::NoFile.text()))?;
        // Whoever dropped the one before did not wait for its end.
        let is_there = self.stays.is_some_and(|(stays, _)| stays == self.family);
        if !is_there {
            self.finish(self.left_on()).await;
        }
        calls.meeting.put(command, &arguments);
        if !is_there {
            self.bring(None, None);
        }
        (self.read, self.now) = match calls.meeting.ask(Ask::Read).await {
            Said::Read(read) => {
                if self.family.has_no_drivers() || is_there && read.goes_on {
                    (read, Now::GoesOn)
                } else {
                    // The person may have to be asked first, and that can take a while.
                    self.finish(self.left_on()).await;
                    (read, Now::Waits)
                }
            }
            Said::Nobody => {
                self.stays = None;
                return Err(Wrong::Say(calls.absent.get().text()));
            }
            _ => (Read::NOTHING, Now::Says),
        };
        Ok(self.read.called)
    }

    /// Does a piece. There is none when nobody can do it, and the page says why.
    async fn piece(&mut self, now: u64, heard: &mut Heard, page: &mut Page<'_>) -> Option<Next> {
        let Calls { turns, meeting, absent, .. } = self.calls;
        let Read { called: Called { effect, hears, .. }, needs, .. } = self.read;
        if self.now == Now::Waits {
            // The one before may have been dropped where it ended.
            turns.end();
            if let Some(needs) = needs
                && let Err(why) = turns.begin(effect, needs).await
            {
                say_refused(why, turns.holder().as_str(), page);
                return None;
            }
            self.bring(needs, Some(effect));
            if let Said::Nobody = meeting.ask(Ask::Read).await {
                page.text(absent.get().text());
                return None;
            }
            self.now = Now::GoesOn;
        }
        if turns.is_stopped() {
            // The person pressed Back, and whoever has this command line stops it in a moment.
            return Some(Next::At(now + LOOK_EVERY));
        }
        // What is typed ahead stays with the command line.
        let takes = hears == Hears::All;
        if takes {
            meeting.swap(heard);
        }
        let said = meeting.ask(Ask::Next(now)).await;
        if takes {
            meeting.swap(heard);
        }
        let Said::Next(next, read) = said else {
            page.text(absent.get().text());
            return None;
        };
        meeting.give(page);
        self.read = read;
        Some(next)
    }

    async fn next(&mut self, now: u64, heard: &mut Heard, page: &mut Page<'_>) -> Next {
        let next = self.piece(now, heard, page).await;
        let stays = match (next, self.stays) {
            (Some(Next::Done), Some((_, Stays::On(effect)))) if self.now == Now::Says => {
                // The display goes on to show it.
                self.read.called.effect = effect;
                return Next::Keeps;
            }
            (Some(Next::Keeps), _) => Stays::On(self.read.called.effect),
            (Some(Next::Done), _) if self.family.has_no_drivers() => Stays::Until(now + STAYS_FOR),
            (None | Some(Next::Done), _) => {
                self.finish(None).await;
                return next.unwrap_or(Next::Done);
            }
            (Some(next), _) => return next,
        };
        self.stays = Some((self.family, stays));
        next.unwrap_or(Next::Done)
    }
}

impl Runner for Caller<'_> {
    async fn act(&mut self, act: Act, shell: &mut Shell, now: u64) {
        let last = match act {
            Act::Start => {
                let (command, arguments) = shell.typed();
                let called = self.start(command, arguments).await;
                // What is wrong with the arguments is said by whoever read them.
                return shell.started(called, 0, now);
            }
            Act::Next => {
                let (heard, mut page) = shell.around();
                let next = self.next(now, heard, &mut page).await;
                let length = page.len();
                return shell.went(next, self.read.called, length);
            }
            Act::Stop => (self.now != Now::Waits).then_some(Ask::Stop),
            Act::Release | Act::Leave => self.left_on(),
        };
        if act == Act::Stop || self.stays.is_some() {
            self.finish(last).await;
        }
        if act == Act::Leave
            && let Some(pins) = &mut self.pins
        {
            pins.let_go();
        }
    }

    fn rest(&mut self, now: u64) -> Option<u64> {
        let Some((_, Stays::Until(until))) = self.stays else { return None };
        if now < until {
            return Some(until);
        }
        self.calls.want(None);
        self.stays = None;
        None
    }
}

/// All that a person can type: what has to work without a card, and who brings the rest from it.
pub struct Typed<'c, D: Device, C: Card> {
    basics: Running<BasicCommands<D, C>>,
    caller: Caller<'c>,
    /// The command that is there is one of the first.
    is_basic: bool,
}

impl<'c, D: Device, C: Card> Typed<'c, D, C> {
    pub const LIST: &'static List =
        &List::Both(<BasicCommands<D, C> as Commands>::LIST, Caller::LIST).with_ours();

    pub fn new(basics: BasicCommands<D, C>, calls: &'c Calls) -> Self {
        Self { basics: Running::new(basics), caller: Caller::new(calls), is_basic: false }
    }
}

impl<D: Device, C: Card> Runner for Typed<'_, D, C> {
    async fn act(&mut self, act: Act, shell: &mut Shell, now: u64) {
        if act == Act::Start {
            let (command, arguments) = shell.typed();
            self.is_basic = command.is_some_and(|command| BasicCommands::<D, C>::takes(command, arguments));
        }
        match act {
            Act::Start | Act::Next | Act::Stop if self.is_basic => self.basics.act(act, shell, now).await,
            _ => self.caller.act(act, shell, now).await,
        }
    }

    fn rest(&mut self, now: u64) -> Option<u64> {
        self.caller.rest(now)
    }
}

fn say_refused(why: Refused, holder: &str, page: &mut Page<'_>) {
    match why {
        Refused::ByJob => _ = page.text("The device is busy with ").text(holder).text(". Stop that there first.\r\n"),
        Refused::ByService => {
            _ = page.text("Something that runs beside on the device has it. Turn that off first.\r\n")
        }
        Refused::Now(ProblemCode::Locked) => _ = page.text("The device is locked.\r\n"),
        Refused::Now(_) => _ = page.text("Somebody pressed Back on the device. Ask them before you go on.\r\n"),
    }
}
