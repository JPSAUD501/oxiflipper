// SPDX-License-Identifier: GPL-3.0-only

//! What a person does with a tag, by the parts of the area that do it on the device, and with the antenna that the firmware
//! lends them. The files of the parts are in flash here, and no SD card is in.

use core::{
    alloc::Layout,
    cell::Cell,
    future::pending,
    mem::MaybeUninit,
    task::{Context, Poll},
};

use embassy_futures::{join::join, select::select};
use embassy_time::{Instant, Timer};
use oxiflipper_app::{Job as AppJob, Needs, News, Runner, Why};
use oxiflipper_area_nfc::{As, Copied, Found, Held, InHand, Nfc, Role, Source, Speaks, Uid, Where, Work};
use oxiflipper_firmware_modules::{Errand, LentAntenna, Listed, Marked, NfcPorts};
use oxiflipper_modules::{self as modules, Beside, Ground, read};
use oxiflipper_nfc::Protocol;
use oxiflipper_ports::{Ask, Card, Files, Pool};
use oxiflipper_storage::{Error, File};
use oxiflipper_ui::{Cases as _, Ending, Language, Memory as _, Permit, Settings, Shell, Work as _, oxi::Effect, sort};

use crate::{
    DROPS, LATER,
    arena::Arena,
    bench::Bench,
    in_flash::{InFlash, in_flash},
    keys::Keys,
    line::Straight,
    loader::Loaded,
    ok,
    ports::{
        antenna::{Disguise, Reader},
        clock::Ticking,
        near,
    },
    report::Findings,
    rooms::Room,
    signals::Rings,
    wait_room::WaitRoom,
};

mod made {
    include!(concat!(env!("OUT_DIR"), "/modules.rs"));
}

/// The parts that read a tag, are one and write one.
const READS: u8 = 0;
const ACTS: u8 = 25;
const COPIES: u8 = 28;
/// The one that finds out which card is there, and the one that goes on with a card that takes commands.
const SCANS: u8 = 32;
const SCANS_BLOCKS: u8 = 37;

/// The flash has no room for all that there are.
static FILES: [(&str, &[u8]); 5] =
    [file("nfc.mod"), file("nfc-act.mod"), file("nfc-copy.mod"), file("nfc-scan.mod"), file("nfc-scan-blocks.mod")];

/// It is empty when `cargo modules` did not build this.
const fn file(name: &'static str) -> (&'static str, &'static [u8]) {
    const fn is_same(one: &[u8], other: &[u8]) -> bool {
        match (one, other) {
            ([], []) => true,
            ([a, one @ ..], [b, other @ ..]) => *a == *b && is_same(one, other),
            _ => false,
        }
    }
    let mut at = 0;
    while at < made::FILES.len() {
        if is_same(made::FILES[at].0.as_bytes(), name.as_bytes()) {
            return (name, made::FILES[at].1);
        }
        at += 1;
    }
    (name, &[])
}

/// A file that is there at once.
struct Stored(&'static [u8]);

impl modules::Source for Stored {
    type Error = ();

    fn read(&mut self, into: &mut [u8], beside: Beside<'_>) -> Result<usize, ()> {
        while beside() {}
        let (now, later) = self.0.split_at(into.len().min(self.0.len()));
        into[..now.len()].copy_from_slice(now);
        self.0 = later;
        Ok(now.len())
    }
}

struct NoCard;

impl Card for NoCard {
    fn poll_ask(&self, _: &mut Context<'_>, _: &mut Ask<'_>, _: Option<&mut File>) -> Poll<Result<(), Error>> {
        Poll::Ready(Err(Error::Gone))
    }

    fn give_up(&self) {}
}

mod nobody {
    oxiflipper_ui::areas! {
        first front: Front = oxiflipper_ui::Planned;
        // It has to have one more.
        other: Other = oxiflipper_ui::Planned;
    }
}

/// What the works need from the start on.
pub struct Lent {
    pub arena: &'static Arena,
    /// For a work that is a tag, and for one that writes one. Only a shell gives them, for something that it was told of.
    permits: [Permit; 2],
    held: Room<Held>,
}

/// Only once.
#[inline(never)]
pub fn lent(arena: &'static Arena) -> Lent {
    type Place = MaybeUninit<Shell<nobody::System<InFlash>>>;
    let block = defmt::unwrap!(arena.block(Layout::new::<Place>()));
    // SAFETY: the block is as large as this and nobody else's, and whatever is there is one of these.
    let place = unsafe { block.start().cast::<Place>().as_mut() };
    let mut memory = in_flash(arena);
    let held = defmt::unwrap!(memory.place().ok());
    let shell = Shell::new_in(place, || nobody::System::new(memory), Settings::default());
    let permits = [Effect::Sends, Effect::WritesTag].map(|effect| {
        defmt::assert!(shell.terminal(Some(effect)).is_ok());
        defmt::unwrap!(shell.permit_terminal())
    });
    Lent { arena, permits, held }
}

/// Both tags of scripts/radios-test/nfc.py: the one that is read, and the one that gets what is on it.
const TAG: [u8; 7] = [0x04, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66];
const OTHER: [u8; 7] = [0x04, 0xA1, 0xB2, 0xC3, 0xD4, 0xE5, 0xF6];

/// Whoever does one work after the other.
struct Desk<'a> {
    arena: &'static Arena,
    bench: &'a mut Bench,
    rings: &'a mut Rings<'static>,
    held: Room<Held>,
    random: &'static Pool,
    permits: [Permit; 2],
    jobs: Runner<(), Found, 2>,
}

impl Desk<'_> {
    async fn bring(&self, part: u8) -> Loaded {
        let what = defmt::unwrap!(Listed::file_of("nfc", part));
        let file = FILES.iter().find(|(name, _)| *name == what).map_or(&[][..], |(_, file)| file);
        let part = defmt::unwrap!(made::MANIFEST.find(what));
        let mut block = defmt::unwrap!(self.arena.block_for(part));
        let (bytes, base) = <&Arena as Ground>::bytes(&mut block);
        let read = read(&made::MANIFEST, part, &mut Stored(file), bytes, base);
        defmt::assert!(read.is_ok(), "{} is refused", what);
        self.arena.begin(part, block)
    }

    /// Does this until it ends or somebody stops it, which is the same to a part, and gives how it ended.
    async fn does(
        &mut self,
        part: &Loaded,
        work: &Work,
        stop: impl Future<Output = ()>,
        mut hears: impl FnMut(Found),
    ) -> Option<Ending> {
        const NUMBER: u32 = 1;
        let Self { arena, bench, rings, held, random, permits, jobs } = self;
        let job = AppJob { number: NUMBER, effect: work.effect(), needs: Needs::NOTHING, work: () };
        defmt::assert!(jobs.start(job).is_ok());
        let (running, ()) = jobs.next().await;
        let done = async {
            let running = running;
            let (mut reader, mut disguise);
            let antenna = if work.role() == Some(Role::Card) {
                let room = defmt::unwrap!(WaitRoom::new(arena), "there is no memory for the antenna");
                disguise = Disguise::new(near::Parts::new(bench, rings.reborrow(), *random), room);
                LentAntenna::Card(&mut disguise)
            } else {
                let room = defmt::unwrap!(WaitRoom::new(arena), "there is no memory for the antenna");
                reader = Reader::new(near::chip(bench), room);
                LentAntenna::Reader(&mut reader)
            };
            let ports =
                NfcPorts { files: Files::new(&NoCard), antenna, clock: &Ticking, ticks: &Ticking, random: *random };
            let errand = Errand {
                work: Marked::see::<Nfc, sort::Work>(work),
                held: Marked::lend::<Nfc, sort::Held>(held),
                permit: permits.iter().find(|permit| permit.effect() == work.effect()),
                stop: running.stop(),
                line: &Straight::<Nfc>(running.tell()),
            };
            let place = part.room().and_then(|room| arena.block(room));
            let place = defmt::unwrap!(place, "there is no memory for the work");
            let begun =
                defmt::unwrap!(part.clone().begin::<Nfc>(place, errand, ports), "it is the code of another area");
            running.run(&Ticking, || begun).await
        };
        let told = async {
            loop {
                match jobs.news().await {
                    (_, News::Fact(found)) => hears(found),
                    (_, News::Progress(_)) => {}
                    (_, News::Ended(_)) => return,
                }
            }
        };
        let stopped = async {
            stop.await;
            jobs.stop(NUMBER, Why::Person);
            pending::<()>().await;
        };
        join(done, select(told, stopped)).await.0
    }

    /// The number of the tag that was read, and how many of its pages. All of a tag is too large to go from hand to hand
    /// on the stack. It says when that was pulled away before it was over.
    async fn read(&mut self, mut away: impl FnMut()) -> Option<(Uid, u32)> {
        let mut card = None;
        let part = self.bring(READS).await;
        self.does(&part, &Work::read(As::Best), pending(), |found| match found {
            Found::Card(InHand { uid, read, .. }) => card = Some((uid, read.into())),
            Found::Place(Where::Away) => away(),
            _ => {}
        })
        .await;
        card
    }

    /// Every way in which a card answers, and how many parts it took. This goes on `between` two of them.
    async fn scan(&mut self, mut between: impl AsyncFnMut(Option<&Speaks>)) -> (Speaks, u32) {
        let (mut scanned, mut parts) = (None, 0);
        loop {
            let (mut next, mut all) = (None, None);
            let part = self.bring(if scanned.is_some() { SCANS_BLOCKS } else { SCANS }).await;
            parts += 1;
            self.does(&part, &Work::Scan { seconds: 0, scanned }, pending(), |found| match found {
                Found::Scanned(now) => next = now,
                Found::Speaks(speaks) => all = Some(speaks),
                _ => {}
            })
            .await;
            if let Some(all) = all {
                return (all, parts);
            }
            between(next.as_ref()).await;
            scanned = next;
        }
    }
}

/// How many pages an NTAG215 has.
const PAGES: u32 = 135;

pub async fn works(
    lent: Lent,
    (bench, rings): (&mut Bench, &mut Rings<'static>),
    random: &'static Pool,
    findings: &mut Findings,
    keys: &mut Keys,
) {
    let Lent { arena, permits, held } = lent;
    let mut desk = Desk { arena, bench, rings, held, random, permits, jobs: Runner::new() };
    let free = arena.free();
    let is_whole = |card: Option<(Uid, u32)>, number: [u8; 7]| card == Some((Uid::new(&number), PAGES));

    let card = desk.read(|| {}).await;
    findings.is("a part reads a tag", is_whole(card, TAG));
    ok(keys).await;
    let part = desk.bring(READS).await;
    let mut goes_on = true;
    for late in 1..=DROPS {
        let ended = desk.does(&part, &Work::read(As::Best), Timer::after_micros(late * LATER), |_| {}).await;
        goes_on &= ended == Some(Ending::Done);
    }
    drop(part);
    findings.is("many readings are stopped halfway", goes_on);
    ok(keys).await;
    let card = desk.read(|| findings.is("it is pulled away while a part reads it", true)).await;
    findings.is("and is read when it is back", is_whole(card, TAG));

    ok(keys).await;
    let part = desk.bring(COPIES).await;
    let copied = Cell::new(None);
    let copy = Work::Copy { to: Uid::new(&OTHER), password: None, prepares: false };
    desk.does(&part, &copy, pending(), |found| match found {
        Found::Place(Where::Away) => findings.is("it is pulled away while a part writes it", true),
        Found::Copied(how) => copied.set(Some(how)),
        _ => {}
    })
    .await;
    drop(part);
    findings.is("and is written when it is back", copied.get() == Some(Copied::Done));
    let card = desk.read(|| {}).await;
    findings.is("a part reads what was written", is_whole(card, OTHER));

    ok(keys).await;
    let part = desk.bring(ACTS).await;
    let is = Work::Use { of: Source::Hand, language: Language::English, seconds: 0 };
    for late in 1..=DROPS {
        goes_on &= desk.does(&part, &is, Timer::after_micros(late * LATER), |_| {}).await == Some(Ending::Done);
    }
    findings.is("many tags that a part is are stopped", goes_on);
    let ended = desk.does(&part, &is, ok(keys), |_| {}).await;
    findings.is("a part is that tag until OK", ended == Some(Ending::Done));
    drop(part);

    ok(keys).await;
    let speaks = |speaks: &Speaks, protocol| speaks.scan.found().eq([protocol]);
    let (tag, parts) = desk.scan(async |_| {}).await;
    findings.is("one part finds all that a tag is", parts == 1 && speaks(&tag, Protocol::Ultralight));
    ok(keys).await;
    let since = Instant::now();
    let mut known = since;
    let (card, parts) = desk.scan(async |_| known = Instant::now()).await;
    findings.note("milliseconds until a card with commands is known", (known - since).as_millis() as u32);
    findings.note("and until all is found that it is", known.elapsed().as_millis() as u32);
    findings.is("two find what one with commands is", parts == 2 && speaks(&card, Protocol::Desfire));
    let mut stays = false;
    let (card, parts) = desk
        .scan(async |scanned| match scanned {
            Some(_) if stays => {}
            Some(_) => {
                stays = true;
                findings.is("it is pulled away before the second one is there", true);
                ok(keys).await;
            }
            None => findings.is("and the first one looks for it again", true),
        })
        .await;
    findings.is("until it is back", parts == 4 && speaks(&card, Protocol::Desfire));
    findings.check("bytes free after the parts", arena.free() as u32, free as u32);
}
