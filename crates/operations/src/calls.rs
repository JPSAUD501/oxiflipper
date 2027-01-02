// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;
use core::convert::Infallible;
use core::future::{Future, poll_fn};
use core::task::Poll;

use embassy_futures::select::{Either, select};
use oxiflipper_app::Needs;
use oxiflipper_console::{
    Act, Arguments, Command, Commands, Effect, Hears, List, Next, Page, Runner, Running, Shell, Wrong,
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
    /// What it waits for.
    at: At,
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

/// What somebody else has to do before it goes on.
#[derive(Clone, Copy)]
enum Do {
    /// Whoever has the code says something to this.
    Ask(Ask),
    /// They give back the memory and the drivers.
    Leave,
    /// The device lends this.
    Lend(Effect, Needs),
}

/// What it was that somebody else did.
#[derive(Clone, Copy)]
enum At {
    /// The last thing, before they leave.
    Ends(Then),
    Leaves(Then),
    Reads,
    Lends,
    /// The code came, with the drivers.
    Comes,
    Goes,
}

/// What comes once nobody is there.
#[derive(Clone, Copy)]
enum Then {
    Nothing,
    Read,
    /// The line is read, and the person may have to be asked before the rest. That can take a while.
    Started,
    /// The command did this, and said so much.
    Went(Next, usize),
}

impl Calls {
    async fn does(&self, what: Do) -> Said {
        match what {
            Do::Ask(ask) => self.meeting.ask(ask),
            Do::Leave => self.want(None),
            Do::Lend(effect, needs) => self.turns.want(effect, needs),
        }
        let _asking = self.meeting.asking();
        poll_fn(|cx| match what {
            Do::Ask(_) => self.meeting.poll_said(cx),
            Do::Leave => {
                self.caller.register(cx.waker());
                if self.is_there.get() { Poll::Pending } else { Poll::Ready(Said::Done) }
            }
            Do::Lend(..) => self.turns.poll_lent(cx).map(|lent| lent.map_or_else(Said::Refused, |()| Said::Done)),
        })
        .await
    }
}

impl<'c> Caller<'c> {
    pub const LIST: &'static List = &List::Both(&OWN, &List::Both(&RADIOS, &REST));

    pub fn new(calls: &'c Calls) -> Self {
        let pins = PinsDoor::open(&calls.turns);
        calls.pins.set(pins.as_ref().map_or(usize::MAX, PinsDoor::number));
        Self { calls, stays: None, pins, family: Family::Files, read: Read::NOTHING, now: Now::Says, at: At::Reads }
    }

    /// Ends what is there, once it did the last thing that it is asked for.
    fn finish(&mut self, last: Option<Ask>, then: Then) -> Option<Do> {
        let (at, what) = last.map_or((At::Leaves(then), Do::Leave), |last| (At::Ends(then), Do::Ask(last)));
        self.at = at;
        Some(what)
    }

    /// What is there has to let go of first.
    fn left_on(&self) -> Option<Ask> {
        matches!(self.stays, Some((_, Stays::On(_)))).then_some(Ask::Release)
    }

    fn ask(&mut self, ask: Ask, at: At) -> Option<Do> {
        self.at = at;
        Some(Do::Ask(ask))
    }

    fn bring(&self, needs: Option<Needs>, begins: Option<Effect>) {
        self.calls.bring(Wanted { family: self.family, needs, begins });
    }

    fn start(&mut self, shell: &mut Shell, now: u64) -> Option<Do> {
        let (Some(command), arguments) = shell.typed() else {
            shell.started(Err(Wrong::Unknown), 0, now);
            return None;
        };
        let Some(family) = Family::of(command, arguments) else {
            shell.started(Err(Wrong::Say(Absent::NoFile.text())), 0, now);
            return None;
        };
        self.family = family;
        if self.stays.is_some_and(|(stays, _)| stays == family) {
            return self.read(shell);
        }
        // Whoever dropped the one before did not wait for its end.
        self.finish(self.left_on(), Then::Read)
    }

    fn read(&mut self, shell: &mut Shell) -> Option<Do> {
        if let (Some(command), _) = shell.typed() {
            self.calls.meeting.put(command, shell.keep_arguments());
        }
        if self.stays.is_none() {
            self.bring(None, None);
        }
        self.ask(Ask::Read, At::Reads)
    }

    fn next(&mut self, shell: &mut Shell, now: u64) -> Option<Do> {
        if self.now != Now::Waits {
            return self.piece(shell, now);
        }
        // The one before may have been dropped where it ended.
        self.calls.turns.end();
        match self.read.needs {
            Some(needs) => {
                self.at = At::Lends;
                Some(Do::Lend(self.read.called.effect, needs))
            }
            None => self.come(),
        }
    }

    fn come(&mut self) -> Option<Do> {
        self.bring(self.read.needs, Some(self.read.called.effect));
        self.ask(Ask::Read, At::Comes)
    }

    fn piece(&mut self, shell: &mut Shell, now: u64) -> Option<Do> {
        if self.calls.turns.is_stopped() {
            // The person pressed Back, and whoever has this command line stops it in a moment.
            shell.went(Next::At(now + LOOK_EVERY), self.read.called, 0);
            return None;
        }
        self.swap(shell);
        self.ask(Ask::Next(now), At::Goes)
    }

    /// What was typed goes there, and comes back. What is typed ahead stays with the command line.
    fn swap(&self, shell: &mut Shell) {
        if self.read.called.hears == Hears::All {
            self.calls.meeting.swap(shell.around().0);
        }
    }

    /// Nobody can do it, for this reason.
    fn give_up(&mut self, why: Result<Absent, Refused>, shell: &mut Shell) -> Option<Do> {
        let mut page = shell.around().1;
        match why {
            Ok(absent) => _ = page.text(absent.text()),
            Err(refused) => say_refused(refused, self.calls.turns.holder().as_str(), &mut page),
        }
        let length = page.len();
        self.finish(None, Then::Went(Next::Done, length))
    }

    /// Goes on with what somebody else said or did, until the next thing that is theirs.
    fn go_on(&mut self, said: Said, shell: &mut Shell, now: u64) -> Option<Do> {
        let absent = self.calls.absent.get();
        match (self.at, said) {
            (At::Ends(then), _) => return self.finish(None, then),
            (At::Leaves(then), _) => {
                self.calls.meeting.end();
                self.calls.turns.end();
                self.stays = None;
                match then {
                    Then::Nothing => {}
                    Then::Read => return self.read(shell),
                    // What is wrong with the arguments is said by whoever read them.
                    Then::Started => shell.started(Ok(self.read.called), 0, now),
                    Then::Went(next, length) => shell.went(next, self.read.called, length),
                }
            }
            (At::Reads, Said::Nobody) => {
                self.stays = None;
                shell.started(Err(Wrong::Say(absent.text())), 0, now);
            }
            (At::Reads, Said::Read(read)) => {
                self.read = read;
                self.now = Now::GoesOn;
                if !self.family.has_no_drivers() && !(self.stays.is_some() && read.goes_on) {
                    self.now = Now::Waits;
                    return self.finish(self.left_on(), Then::Started);
                }
                shell.started(Ok(read.called), 0, now);
            }
            (At::Reads, _) => {
                (self.read, self.now) = (Read::NOTHING, Now::Says);
                shell.started(Ok(self.read.called), 0, now);
            }
            (At::Lends, Said::Refused(why)) => return self.give_up(Err(why), shell),
            (At::Lends, _) => return self.come(),
            (At::Comes | At::Goes, Said::Nobody) => {
                if let At::Goes = self.at {
                    self.swap(shell);
                }
                return self.give_up(Ok(absent), shell);
            }
            (At::Comes, _) => {
                self.now = Now::GoesOn;
                return self.piece(shell, now);
            }
            (At::Goes, said) => {
                self.swap(shell);
                let Said::Next(mut next, read) = said else { return None };
                self.read = read;
                let length = self.calls.meeting.length();
                let stays = match (next, self.stays) {
                    // The display goes on to show what is on.
                    (Next::Done, Some((_, Stays::On(effect)))) if self.now == Now::Says => {
                        self.read.called.effect = effect;
                        next = Next::Keeps;
                        self.stays
                    }
                    (Next::Keeps, _) => Some((self.family, Stays::On(read.called.effect))),
                    (Next::Done, _) if self.family.has_no_drivers() => {
                        Some((self.family, Stays::Until(now + STAYS_FOR)))
                    }
                    (Next::Done, _) => return self.finish(None, Then::Went(next, length)),
                    (_, stays) => stays,
                };
                self.stays = stays;
                shell.went(next, self.read.called, length);
            }
        }
        None
    }
}

impl Runner for Caller<'_> {
    async fn act(&mut self, act: Act, shell: &mut Shell, now: u64) {
        let mut what = match act {
            Act::Start => self.start(shell, now),
            Act::Next => self.next(shell, now),
            Act::Stop => self.finish((self.now != Now::Waits).then_some(Ask::Stop), Then::Nothing),
            Act::Release | Act::Leave => {
                if act == Act::Leave
                    && let Some(pins) = &mut self.pins
                {
                    pins.let_go();
                }
                self.stays.and_then(|_| self.finish(self.left_on(), Then::Nothing))
            }
            Act::GiveBack => return shell.give_back_line(self.calls.meeting.line().await),
        };
        while let Some(wanted) = what {
            if let Do::Ask(Ask::Read | Ask::Next(_)) = wanted {
                self.calls.meeting.lend(shell.lend_line());
            }
            let said = self.calls.does(wanted).await;
            if shell.is_line_lent() {
                shell.give_back_line(self.calls.meeting.line().await);
            }
            what = self.go_on(said, shell, now);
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
    pub const LIST: &'static List = &List::Both(<BasicCommands<D, C> as Commands>::LIST, Caller::LIST).with_ours();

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
