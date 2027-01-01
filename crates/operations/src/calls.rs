// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;
use core::convert::Infallible;
use core::future::{Future, poll_fn};
use core::task::Poll;

use embassy_futures::select::{Either, select};
use oxiflipper_app::Needs;
use oxiflipper_console::{
    Arguments, Around, Command, Commands, Effect, Ends, Hears, List, Next, Operation, Page, Wrong,
};
use oxiflipper_device::{self as device, pins::Pins as _};
use oxiflipper_ports::{Stop, WakerSlot};
use oxiflipper_protocol::oxi::ProblemCode;

use crate::{
    PinsDoor, Turns,
    meeting::{Called, Meeting, Nobody},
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
    /// The command of that area that asks a card for all that it is.
    NfcScan,
    /// The one with the pages of an Ultralight.
    NfcPages,
    /// The commands of that area with a card and its file.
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

    fn of(command: &Command, mut arguments: Arguments<'_>) -> Option<Self> {
        let (family, _) = Self::ALL.iter().find(|(_, list)| list.has(command))?;
        Some(match (family, command.name, arguments.word()) {
            // A longer word that starts with one of these is taken for it.
            (Self::Infrared, _, Some(word)) if word.starts_with("universal") => Self::InfraredUniversal,
            (Self::Infrared, _, Some(word)) if word.starts_with("decode") => Self::InfraredFiles,
            (Self::Rfid, _, Some("write")) => Self::RfidWrites,
            (Self::Rfid, _, Some("emulate")) => Self::RfidActs,
            (Self::Rfid, _, Some("raw_read" | "raw_emulate" | "raw_analyze")) => Self::RfidRaw,
            (Self::Subghz, _, Some("tx" | "tx_carrier")) => Self::SubghzSends,
            (Self::Subghz, _, Some("tx_from_file")) => Self::SubghzFiles,
            (Self::Subghz, _, Some("chat")) => Self::SubghzChat,
            (Self::Subghz, _, Some("encrypt_keeloq" | "encrypt_raw")) => Self::SubghzKeys,
            (Self::Nfc, "scanner", _) => Self::NfcScan,
            (Self::Nfc, "mfu", _) => Self::NfcPages,
            (Self::Nfc, "dump" | "emulate", _) => Self::NfcFiles,
            (Self::Updates, _, Some("backup" | "restore")) => Self::Copies,
            _ => *family,
        })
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
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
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
}

/// Why code stays after its command.
#[derive(Clone, Copy)]
enum Stays {
    /// It left something on. The effect is that of what it left on.
    On(Effect),
    /// For the next command, until this time.
    Until(u64),
}

/// A command that is read, and how far it is.
pub struct Run {
    family: Family,
    called: Called,
    now: Now,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Now {
    /// Only what is wrong with its line is to be said, by whoever read it.
    Says,
    Waits,
    GoesOn,
}

impl<'c> Caller<'c> {
    pub fn new(calls: &'c Calls) -> Self {
        let pins = PinsDoor::open(&calls.turns);
        calls.pins.set(pins.as_ref().map_or(usize::MAX, PinsDoor::number));
        Self { calls, stays: None, pins }
    }

    async fn begin(&self, run: &Run, page: &mut Page<'_>) -> bool {
        let Calls { turns, meeting, .. } = self.calls;
        let Called { effect, needs, .. } = run.called;
        // The one before may have been dropped where it ended.
        turns.end();
        if let Some(needs) = needs
            && let Err(why) = turns.begin(effect, needs).await
        {
            say_refused(why, turns.holder().as_str(), page);
            return false;
        }
        self.calls.bring(Wanted { family: run.family, needs, begins: Some(effect) });
        if meeting.read().await == Err(Nobody) {
            page.text(self.calls.absent.get().text());
            return false;
        }
        true
    }

    async fn end(&self) {
        self.calls.send_away().await;
        self.calls.turns.end();
    }
}

impl Commands for Caller<'_> {
    type Run = Run;

    const LIST: &'static List = &List::Both(&OWN, &List::Both(&RADIOS, &REST));

    async fn start(&mut self, command: &Command, arguments: &mut Arguments<'_>) -> Result<Run, Wrong> {
        let family = Family::of(command, *arguments).ok_or(Wrong::Say(Absent::NoFile.text()))?;
        let calls = self.calls;
        if self.stays.is_some_and(|(stays, _)| stays != family) {
            self.release().await;
        }
        if self.stays.is_none() {
            // Whoever dropped the one before did not wait for its end.
            calls.send_away().await;
        }
        calls.meeting.put(command, arguments);
        if self.stays.is_none() {
            calls.bring(Wanted { family, needs: None, begins: None });
        }
        let Ok(read) = calls.meeting.read().await else {
            self.stays = None;
            return Err(Wrong::Say(calls.absent.get().text()));
        };
        let now = match read {
            None => Now::Says,
            Some(called) if family.has_no_drivers() || self.stays.is_some() && called.goes_on => Now::GoesOn,
            Some(_) => {
                self.release().await;
                // The person may have to be asked first, and that can take a while.
                calls.send_away().await;
                Now::Waits
            }
        };
        Ok(Run { family, called: read.unwrap_or(Called::NOTHING), now })
    }

    fn effect(run: &Run) -> Effect {
        run.called.effect
    }

    fn needs_yes(run: &Run) -> Option<Operation> {
        run.called.needs_yes
    }

    fn hears(run: &Run) -> Hears {
        run.called.hears
    }

    fn ends(run: &Run) -> Ends {
        run.called.ends
    }

    async fn next(&mut self, run: &mut Run, around: Around<'_, '_>) -> Next {
        let Around { now, heard, page } = around;
        let Calls { turns, meeting, .. } = self.calls;
        if run.now == Now::Waits {
            if !self.begin(run, page).await {
                self.end().await;
                return Next::Done;
            }
            run.now = Now::GoesOn;
        }
        if turns.is_stopped() {
            // The person pressed Back, and whoever has this command line stops it in a moment.
            return Next::At(now + LOOK_EVERY);
        }
        let next = match meeting.next(Around { now, heard, page }, run.called.hears).await {
            Ok((next, called)) => {
                run.called = called;
                next
            }
            Err(Nobody) => {
                page.text(self.calls.absent.get().text());
                self.end().await;
                self.stays = None;
                return Next::Done;
            }
        };
        match (next, self.stays) {
            (Next::Done, Some((_, Stays::On(effect)))) if run.now == Now::Says => {
                // The display goes on to show it.
                run.called.effect = effect;
                return Next::Keeps;
            }
            (Next::Keeps, _) => self.stays = Some((run.family, Stays::On(run.called.effect))),
            (Next::Done | Next::Unknown, _) if run.family.has_no_drivers() => {
                self.stays = Some((run.family, Stays::Until(now + STAYS_FOR)));
            }
            (Next::Done | Next::Unknown, _) => {
                self.end().await;
                self.stays = None;
            }
            _ => {}
        }
        next
    }

    async fn stop(&mut self, run: &mut Run) {
        if run.now != Now::Waits {
            self.calls.meeting.stop().await;
        }
        self.end().await;
        self.stays = None;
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

    async fn release(&mut self) {
        if let Some((_, stays)) = self.stays {
            if let Stays::On(_) = stays {
                self.calls.meeting.release().await;
            }
            self.end().await;
            self.stays = None;
        }
    }

    async fn leave(&mut self) {
        self.release().await;
        if let Some(pins) = &mut self.pins {
            pins.let_go();
        }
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
