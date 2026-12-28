// SPDX-License-Identifier: GPL-3.0-only

//! The jobs of the 125 kHz area over the coil of the device. A paired program asks for each one, because its yes is the
//! only one that there is without a finger on the right row.

use core::{
    cell::{Cell, RefCell},
    fmt,
    mem::MaybeUninit,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use embassy_futures::select::{Either, Either3, select, select3};
use oxiflipper_app::{Job, Needs, News, Runner, Tell, Why};
use oxiflipper_area_rfid as rfid;
use oxiflipper_design::{Key, Line, Text, Turn};
use oxiflipper_firmware_modules::Marked;
use oxiflipper_ports::{Clock, DeskOf, Files, NoneLeft, Random, Sheet, serve};
use oxiflipper_protocol::oxi::{
    Effect, JobFound, ProblemCode, Request, RfidUnlock, TagCopy, TagRead, TagReadTechnology, TagReadWay, TagUse,
};
use oxiflipper_rfid::t5577::PASSWORDS;
use oxiflipper_storage::{Block, Blocks, Fault, Storage};
use oxiflipper_ui::{Cases as _, Ending, Language, Order, Settings, Shell, Told, Work as _, settings::LockAfter, sort};

use crate::{
    BACK, OK,
    arena::Arena,
    in_flash::{InFlash, in_flash},
    jobs::rfid::{Lent, work},
    ports::clock::Ticking,
    shared::Shared,
    signals::Rings,
    slips,
};

oxiflipper_ui::areas! {
    first home: Home = oxiflipper_area_home::Home;
    rfid: Rfid = oxiflipper_area_rfid::Rfid;
}

/// The slot of the SD card is empty.
struct Empty;

impl Blocks for Empty {
    async fn start(&mut self) -> Result<(), Fault> {
        Err(Fault::Gone)
    }

    fn count(&self) -> u32 {
        0
    }

    async fn read(&mut self, _: u32, _: &mut [Block]) -> Result<(), Fault> {
        Err(Fault::Gone)
    }

    async fn write(&mut self, _: u32, _: &[Block]) -> Result<(), Fault> {
        Err(Fault::Gone)
    }

    async fn zero(&mut self, _: u32, _: u32) -> Result<(), Fault> {
        Err(Fault::Gone)
    }
}

/// No job here asks for a number that nobody knows.
struct NoNumbers;

impl Random for NoNumbers {
    fn fill(&self, _: &mut [u8]) -> Result<(), NoneLeft> {
        Err(NoneLeft)
    }
}

/// What a person does with a card, one step for each OK. Back stops the one that goes on, and it starts again.
#[derive(Clone, Copy)]
pub enum Steps {
    /// It is read, a blank gets it, and the device is that card until the next OK.
    Copy,
    /// It is read, another one is written over it, and once more with a password that copiers use. That is found among
    /// them, and looked for again.
    Lock,
}

type Jobs = Runner<Order<slips::Work>, slips::Found, 2>;

pub type Screens = Shell<System<InFlash>>;

pub fn prepare(arena: &'static Arena, place: &'static mut MaybeUninit<Screens>) -> &'static mut Screens {
    let settings = Settings::new(Language::English, Turn::Landscape);
    let shell = Shell::new_in(place, || System::new(in_flash(arena)), settings);
    // It gets no keys.
    shell.settings.lock.after = LockAfter::Never;
    shell
}

pub async fn run(steps: Steps, shell: &mut Screens, shared: &'static Shared, rings: &mut Rings<'static>, say: Say) {
    let (jobs, ending) = (Jobs::new(), Cell::new(None));
    let (storage, sheet) = (RefCell::new(Storage::new(Empty)), &Sheet::new());
    let desk = &DeskOf::new();
    let doing = async {
        loop {
            let (running, Order { work: given, permit, .. }) = jobs.next().await;
            let Some(it) = given.look::<Rfid>() else { continue };
            let part = given.part().map_or(0, |part| part.part);
            let telling = given.telling::<Rfid>(running.tell());
            let (stop, tell) = (running.stop(), Tell::new(&telling));
            let lent = Lent { files: Files::new(desk), random: &NoNumbers, permit: permit.as_ref() };
            ending.set(running.run(&Ticking, || work(part, it, lent, shared, rings, stop, &tell)).await);
        }
    };
    let mut asking = Asking { shell, jobs: &jobs, ending: &ending, say, later: 0 };
    let asking = async {
        loop {
            BACK.reset();
            let is_whole = match steps {
                Steps::Copy => asking.copy().await,
                Steps::Lock => asking.lock().await,
            };
            asking.go_home();
            if is_whole.is_none() {
                say(format_args!("stopped\n"));
                crate::over();
            }
        }
    };
    select3(asking, doing, serve(async || storage.borrow_mut(), &[desk], sheet, &Ticking)).await;
}

/// Of the last job.
static NUMBER: AtomicU32 = AtomicU32::new(0);

type Say = fn(fmt::Arguments<'_>);

struct Asking<'r> {
    shell: &'r mut Screens,
    jobs: &'r Jobs,
    ending: &'r Cell<Option<Result<(), ProblemCode>>>,
    say: Say,
    /// How far the clock of the shell is ahead.
    later: u32,
}

/// A card as a program has it.
struct Read {
    kind: Text<32>,
    number: [u8; 16],
    length: usize,
}

impl Read {
    fn number(&self) -> &[u8] {
        &self.number[..self.length]
    }
}

/// None once Back was pressed.
type Whole<T> = Option<T>;

impl Asking<'_> {
    async fn copy(&mut self) -> Whole<()> {
        let card = self.read().await?;
        self.write(&card, &[], None).await?;
        loop {
            let is_it = TagUse { kind: card.kind.as_str(), uid: card.number(), ..TagUse::default() };
            self.ask(Request::TagUse(is_it), true).await?;
        }
    }

    async fn lock(&mut self) -> Whole<()> {
        const OTHER: [u8; 5] = [0xC0, 0xFF, 0xEE, 0x12, 0x34];
        let was = self.read().await?;
        let mut other = Read { kind: Text::of("EM4100"), number: [0; 16], length: OTHER.len() };
        other.number[..OTHER.len()].copy_from_slice(&OTHER);
        self.write(&other, was.number(), None).await?;
        self.write(&other, other.number(), PASSWORDS.get(4).copied()).await?;
        for _ in 0..2 {
            let open = RfidUnlock { and_known: true, over: other.number(), ..RfidUnlock::default() };
            self.ask(Request::RfidUnlock(open), false).await?;
        }
        Some(())
    }

    /// There is no SD card, so the card that was read is only in its area, which stays open for it until somebody leaves.
    /// Who leaves stops the program too, and it asks again only once that is forgotten, which is later for the shell.
    fn go_home(&mut self) {
        const FORGOTTEN: u32 = 60_000;
        for _ in 0..4 {
            self.shell.down(Key::Back, self.now());
            self.shell.up(Key::Back, self.now());
        }
        self.later += FORGOTTEN;
    }

    fn now(&self) -> u32 {
        Ticking.now() as u32 + self.later
    }

    async fn read(&mut self) -> Whole<Read> {
        let read = TagRead { technology: TagReadTechnology::Rfid, way: TagReadWay::AnyWay };
        self.ask(Request::TagRead(read), false).await?;
        let mut card = Read { kind: Text::default(), number: [0; 16], length: 0 };
        if let JobFound::TagRead(found) = self.shell.found() {
            card.kind = Text::of(found.kind);
            for (at, two) in found.id.as_bytes().chunks(2).enumerate() {
                let two = core::str::from_utf8(two).ok().and_then(|two| u8::from_str_radix(two, 16).ok());
                (card.number[at], card.length) = (two.unwrap_or_default(), at + 1);
            }
        }
        Some(card)
    }

    async fn write(&mut self, card: &Read, over: &[u8], lock: Option<u32>) -> Whole<()> {
        let lock = lock.map(u32::to_be_bytes);
        let lock = lock.as_ref().map_or(&[][..], |lock| lock);
        let copy = TagCopy { kind: card.kind.as_str(), uid: card.number(), over, lock, ..TagCopy::default() };
        self.ask(Request::TagCopy(copy), false).await
    }

    /// Waits for OK, asks for it, and says how it ended. What `lasts` ends with the next OK.
    async fn ask(&mut self, request: Request<'_>, lasts: bool) -> Whole<()> {
        let Either::First(()) = select(OK.wait(), BACK.wait()).await else { return None };
        self.shell.tick(self.now());
        let number = NUMBER.fetch_add(1, Relaxed) + 1;
        let order = match self.shell.ask(number, &request, None) {
            Ok(order) => order,
            Err(code) => return self.end(format_args!("refused with {code:?}")),
        };
        let effect = order.work.effect();
        let Ok(order) = self.shell.whole(order) else { return self.end(format_args!("nothing to do")) };
        let job = Job { number, effect, needs: Needs::RFID, work: order };
        if self.jobs.start(job).is_err() {
            return self.end(format_args!("another one goes on"));
        }
        let mut is_stopped = false;
        let ending = loop {
            let next = async {
                match lasts {
                    true => OK.wait().await,
                    false => core::future::pending().await,
                }
            };
            let news = match select3(self.jobs.news(), next, BACK.wait()).await {
                Either3::First((_, news)) => news,
                key => {
                    is_stopped |= matches!(key, Either3::Third(()));
                    // As whoever runs the jobs tells it: what sends has the time to end what it is at.
                    self.jobs.stop(number, if effect > Effect::Listens { Why::LetGo } else { Why::Person });
                    continue;
                }
            };
            match news {
                News::Fact(found) => {
                    if let slips::Found::Of(fact) = &found
                        && let Some(rfid::Found::Reader(is_there)) = Marked::look::<Rfid, sort::Found>(fact.seen())
                    {
                        (self.say)(format_args!("a reader {}\n", if *is_there { "came" } else { "went" }));
                    }
                    self.shell.tell(number, Told::Found(found));
                }
                News::Progress(progress) => {
                    self.shell.tell(number, Told::Progress { done: progress.done, total: progress.total });
                }
                News::Ended(_) => {
                    break match self.ending.take() {
                        Some(Ok(())) => Ending::Done,
                        Some(Err(code)) => Ending::Failed(code),
                        None => Ending::Stopped,
                    };
                }
            }
        };
        self.shell.tell(number, Told::Over(ending));
        if is_stopped {
            return None;
        }
        if let Ending::Failed(code) = ending {
            return self.end(format_args!("failed with {code:?}"));
        }
        match self.shell.found() {
            JobFound::TagRead(found) => self.end(format_args!("{} {}", found.kind, found.id)),
            JobFound::TagCopy(copy) => {
                let locked = if copy.is_locked { " locked" } else { "" };
                self.end(format_args!("{:?} {}{locked}", copy.end, copy.blank))
            }
            JobFound::RfidUnlock(open) => {
                let password = open.password.iter().fold(0, |all, byte| all << 8 | u32::from(*byte));
                self.end(format_args!("{:?} {password:08X} {}", open.end, open.kept_number))
            }
            JobFound::TagUse(used) => self.end(format_args!("asked {} times", used.asked)),
            _ => self.end(format_args!("nothing")),
        }
    }

    fn end(&self, how: fmt::Arguments<'_>) -> Whole<()> {
        (self.say)(format_args!("{}\n", Line::from_format(how).as_str()));
        crate::over();
        Some(())
    }
}
