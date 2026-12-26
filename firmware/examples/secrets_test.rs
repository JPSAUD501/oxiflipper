// SPDX-License-Identifier: GPL-3.0-only

//! Puts the ports of the random numbers and of the keys that nobody can read on trial, with their drivers.
//! scripts/secrets-test/run.py runs it in the emulator, and says if it held.
//!
//! It starts the second core without its Bluetooth, so nothing is ever in the air. It uses keys and stores none.

#![no_std]
#![no_main]

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::join::join;
use embassy_stm32::{
    Peri, interrupt,
    interrupt::{InterruptExt, Priority},
    peripherals::{AES1, IPCC, RNG},
};
use embassy_time::{Duration, Instant, Timer, with_timeout};
use oxiflipper_ports::{Block, KeyDesk, KeySlot, Keys, NoCipher, NoneLeft, Pool, Random as _};
use panic_probe as _;

#[path = "../src/clock.rs"]
#[expect(dead_code, reason = "it has no date to put back")]
mod clock;
#[path = "../src/held.rs"]
#[expect(dead_code, reason = "nobody asks who holds it here")]
mod held;
#[path = "../src/ports/cipher.rs"]
mod keys_port;
#[path = "../src/random.rs"]
#[expect(dead_code, reason = "nobody pairs here")]
mod random;
#[path = "../src/ports/random.rs"]
mod random_port;
#[path = "trial/report.rs"]
#[expect(dead_code, reason = "it draws nothing")]
mod report;
#[path = "../src/second_core.rs"]
#[expect(dead_code, reason = "there is no Bluetooth here")]
mod second_core;
#[path = "../src/secrets.rs"]
#[expect(dead_code, reason = "the port says whether there is a key")]
mod secrets;
#[path = "../src/semaphore.rs"]
#[expect(dead_code, reason = "nobody only looks at one here")]
mod semaphore;
/// This one never sleeps deeply.
mod sleep {
    use crate::held::{Count, Held};

    static AWAKE: Count = Count::new();

    pub fn stay_awake() -> Held {
        AWAKE.hold()
    }
}
#[path = "../src/time.rs"]
mod time;
#[path = "../src/turns.rs"]
#[expect(dead_code, reason = "only one part rests here")]
mod turns;

use random::{Fault, Random};
use report::Findings;
use second_core::{Mailbox, SecondCore};
use secrets::Secrets;
use semaphore::Semaphore;

struct Parts {
    noise: Peri<'static, RNG>,
    aes: Peri<'static, AES1>,
    mailbox: Peri<'static, IPCC>,
}

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let (p, _) = clock::start();
    time::start(p.LPTIM1, |_| {});
    interrupt::LCD.set_priority(Priority::P15);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(Parts { noise: p.RNG, aes: p.AES1, mailbox: p.IPCC })));
    loop {
        asm::wfi();
    }
}

/// What tasks share here does not have to be `Sync`, because they all run on one executor. So one of them makes it.
#[embassy_executor::task]
async fn begin(p: Parts) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let random: &Random = defmt::unwrap!(cortex_m::singleton!(: Random = Random::new(p.noise)));
    let core: &SecondCore = defmt::unwrap!(cortex_m::singleton!(: SecondCore = SecondCore::new()));
    let secrets: &Secrets = defmt::unwrap!(cortex_m::singleton!(: Secrets = Secrets::new(p.aes)));
    let pool: &Pool = defmt::unwrap!(cortex_m::singleton!(: Pool = Pool::new()));
    let desk: &KeyDesk = defmt::unwrap!(cortex_m::singleton!(: KeyDesk = KeyDesk::new()));
    tasks.spawn(defmt::unwrap!(random_port::run(pool, random)));
    tasks.spawn(defmt::unwrap!(keys_port::run(desk, secrets, core)));
    tasks.spawn(defmt::unwrap!(judge(pool, random, desk, core, p.mailbox)));
}

#[embassy_executor::task]
async fn judge(
    pool: &'static Pool,
    random: &'static Random,
    desk: &'static KeyDesk,
    core: &'static SecondCore,
    mailbox: Peri<'static, IPCC>,
) {
    let mut findings = Findings;
    try_the_numbers(&mut findings, pool, random).await;
    try_the_keys(&mut findings, Keys::new(desk), Mailbox::new(mailbox, core)).await;
    findings.end();
}

/// Takes all that there is, and once more. It says what came, and whether that was all.
fn take_all(pool: &Pool) -> ([u8; Pool::ROOM], bool) {
    let mut bytes = [0; Pool::ROOM];
    let mut count = 0;
    while let Some(byte) = bytes.get_mut(count..=count)
        && pool.fill(byte).is_ok()
    {
        count += 1;
    }
    (bytes, count == Pool::ROOM)
}

/// How long until the pool is full, in milliseconds. It gives up after some seconds.
async fn full_after(pool: &Pool) -> u32 {
    let start = Instant::now();
    while pool.fill(&mut [0; Pool::ROOM]).is_err() && start.elapsed() < Duration::from_secs(9) {
        Timer::after_millis(1).await;
    }
    start.elapsed().as_millis() as u32
}

async fn try_the_numbers(findings: &mut Findings, pool: &Pool, random: &Random) {
    _ = full_after(pool).await;
    Timer::after_millis(50).await;
    let (first, is_all) = take_all(pool);
    findings.is("the pool is full", is_all);
    let mut key = [0x55; 16];
    findings.is("an empty one says so at once", pool.fill(&mut key) == Err(NoneLeft));
    findings.is("and it touches nothing", key == [0x55; 16]);
    findings.is("it is full again within 50 ms", full_after(pool).await <= 50);
    Timer::after_millis(50).await;
    let (second, _) = take_all(pool);
    findings.is("with others than before", first != second);
    let mut seen = [false; 256];
    first.iter().for_each(|byte| seen[usize::from(*byte)] = true);
    // There are 101 on average.
    findings.is("and with many of them", seen.iter().filter(|seen| **seen).count() > 70);

    // As when the second core stopped while it had the part.
    Timer::after_millis(50).await;
    let Some(held) = Semaphore::Random.try_take() else {
        return findings.is("both leave the semaphore free", false);
    };
    _ = take_all(pool);
    let start = Instant::now();
    let fault = random.fill(&mut key).await;
    findings.is("a part that does not come back is a fault", fault == Err(Fault::Busy));
    // The pool may have asked first, and then it has a second too.
    findings.is("after two seconds or so", start.elapsed() < Duration::from_millis(2500));
    findings.is("nothing comes meanwhile", pool.fill(&mut key[..1]) == Err(NoneLeft));
    drop(held);
    findings.is("the pool goes on after it", full_after(pool).await < 9000);
}

/// One that the factory put there, which upstream ships a certificate for.
const SLOT: KeySlot = KeySlot::new(2).unwrap();
const EMPTY: KeySlot = KeySlot::new(100).unwrap();

/// The start, a block, and what the key of [`SLOT`] makes of it, from upstream's `furi_hal_crypto.c`, with the bytes in
/// the order of the standard.
const START: Block = turned(0x38e6_6a90_5e5b_8aa6_7030_0472_c242_eaaf);
const PLAIN: Block = turned(0xc598_e917_b897_9e03_3314_138f_ce74_0d54);
const ENCRYPTED: Block = turned(0x3427_a7ea_a898_669b_ed43_d393_b5a2_878e);

/// Each four bytes the other way round, because upstream hands the chip numbers as they lie in memory.
const fn turned(block: u128) -> Block {
    // All sixteen, and then the four words.
    let block = block.swap_bytes();
    (block >> 96 | (block >> 64 & 0xffff_ffff) << 32 | (block >> 32 & 0xffff_ffff) << 64 | block << 96).to_be_bytes()
}

async fn try_the_keys(findings: &mut Findings, keys: Keys<'_>, mut mailbox: Mailbox) {
    let mut block = [PLAIN];
    let start = Instant::now();
    let answer = keys.encrypt(SLOT, &START, &mut block).await;
    findings.is("no key while the second core is off", answer == Err(NoCipher::Silent));
    findings.is("and that is said within 3 s", start.elapsed() < Duration::from_secs(3));

    let starts = async {
        Timer::after_millis(300).await;
        mailbox.start().await.is_ok()
    };
    let (answer, has_started) = join(keys.encrypt(SLOT, &START, &mut block), starts).await;
    findings.is("the second core starts", has_started);
    findings.is("who asked while it was off gets an answer", answer == Ok(()));
    findings.is("it is what upstream expects", block == [ENCRYPTED]);

    // Not with the block from above. The emulator has another key and the answer to that block, so it cannot undo it.
    let plain: [Block; 9] = core::array::from_fn(|at| [at as u8; 16]);
    let mut blocks = plain;
    let answer = keys.encrypt(SLOT, &START, &mut blocks).await;
    let has_changed = blocks.iter().zip(&plain).all(|(block, plain)| block != plain);
    findings.is("nine blocks go under it", answer == Ok(()) && has_changed);
    // Each needs only the one before, so this one knows nothing of the others.
    let [.., before, last] = blocks;
    let mut last = [last];
    let answer = keys.decrypt(SLOT, &before, &mut last).await;
    findings.is("the last of them comes back alone", answer == Ok(()) && last == [plain[8]]);
    let answer = keys.decrypt(SLOT, &START, &mut blocks).await;
    findings.is("and all of them together", answer == Ok(()) && blocks == plain);

    let answer = keys.encrypt(EMPTY, &START, &mut block).await;
    findings.is("an empty slot has no key", answer == Err(NoCipher::NoKey));

    let (mut wrong, mut dropped) = (0, 0);
    for ticks in 0..60 {
        let mut blocks = plain;
        let work = keys.encrypt(SLOT, &START, &mut blocks);
        dropped += u32::from(with_timeout(Duration::from_ticks(ticks), work).await.is_err());
        let mut block = [PLAIN];
        let is_right = keys.encrypt(SLOT, &START, &mut block).await.is_ok() && block == [ENCRYPTED];
        wrong += u32::from(!is_right);
    }
    findings.is("some were dropped halfway", dropped > 0);
    findings.check("wrong answers after one that was dropped", wrong, 0);
}
