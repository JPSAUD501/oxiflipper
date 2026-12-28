// SPDX-License-Identifier: GPL-3.0-only

//! Puts the chip half of the security key on trial: the curve against the one of RustCrypto and the examples of
//! RFC 6979, and a login from its first packet to its last, with a computer and a card that are only memory.
//! scripts/login-test/run.py runs it in the emulator, with a made-up key in slot 11, and says if it held.
//!
//! It starts the second core without its Bluetooth, so nothing is ever in the air. It writes no slot and no card.

#![no_std]
#![no_main]

use core::{
    pin::{Pin, pin},
    sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    task::{Context, Poll, Waker},
};

use cortex_m::{asm, interrupt as interrupts};
use defmt_rtt as _;
use ecdsa::hazmat::sign_prehashed;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::yield_now;
use embassy_stm32::{
    Peri, interrupt,
    interrupt::{InterruptExt, Priority},
    pac::TIM2,
    peripherals::{self, AES1, IPCC, RNG},
    rcc,
};
use embassy_time::{Duration, Instant, Timer};
use heapless::Vec;
use oxiflipper_firmware_modules::LoginChip;
use oxiflipper_ports::{KeyDesk, Keys, Pool};
use oxiflipper_u2f::{Card, Chip, ChipFault, File, Hid, Opened, Packet, Received, Reply, Start, Token, Trouble};
use p256::{
    NonZeroScalar,
    ecdsa::{Signature, SigningKey, VerifyingKey, signature::Verifier},
};
use panic_probe as _;

#[path = "../src/arena.rs"]
#[expect(dead_code, reason = "nobody asks what is free here")]
mod arena;
/// The key takes its date as a number here.
mod calendar {
    use oxiflipper_services::calendar::{Stamp, at};

    pub fn now() -> Stamp {
        at(0)
    }
}
#[path = "../src/clock.rs"]
#[expect(dead_code, reason = "it has no date to put back")]
mod clock;
#[path = "../src/curve/mod.rs"]
mod curve;
#[path = "../src/ports/curve.rs"]
mod curve_port;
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
#[path = "../src/ports/clock.rs"]
mod time_port;
#[path = "../src/turns.rs"]
#[expect(dead_code, reason = "only one part rests here")]
mod turns;
#[path = "../src/wait_room.rs"]
mod wait_room;

use arena::Arena;
use curve::PrivateKey;
use curve_port::Curve;
use random::Random;
use report::Findings;
use second_core::{Mailbox, SecondCore};
use secrets::Secrets;
use time_port::Ticking;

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
    // It counts the beats of the chip.
    rcc::enable_and_reset::<peripherals::TIM2>();
    TIM2.arr().write_value(u32::MAX);
    TIM2.cr1().write(|w| w.set_cen(true));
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
    let program = defmt::unwrap!(cortex_m::singleton!(: Program = Program::new()));
    tasks.spawn(defmt::unwrap!(random_port::run(pool, random)));
    tasks.spawn(defmt::unwrap!(keys_port::run(desk, secrets, core)));
    tasks.spawn(defmt::unwrap!(neighbor()));
    tasks.spawn(defmt::unwrap!(judge(pool, desk, program, Mailbox::new(p.mailbox, core))));
}

static IS_WATCHED: AtomicBool = AtomicBool::new(false);
static LONGEST_WAIT: AtomicU32 = AtomicU32::new(0);

/// Always has something to do while it is watched, and keeps the longest that it had to wait for a turn, in beats.
#[embassy_executor::task]
async fn neighbor() {
    loop {
        if IS_WATCHED.load(Relaxed) {
            let before = beats();
            yield_now().await;
            LONGEST_WAIT.fetch_max(beats().wrapping_sub(before), Relaxed);
        } else {
            Timer::after_millis(1).await;
        }
    }
}

fn beats() -> u32 {
    TIM2.cnt().read()
}

/// What came of it, how long it took and the longest that the neighbor waited, both in microseconds.
async fn watched<T>(work: Pin<&mut impl Future<Output = T>>) -> (T, u32, u32) {
    IS_WATCHED.store(true, Relaxed);
    Timer::after_millis(3).await;
    LONGEST_WAIT.store(0, Relaxed);
    let before = beats();
    let value = work.await;
    let took = beats().wrapping_sub(before);
    // The neighbor also waited for the last piece.
    Timer::after_millis(1).await;
    IS_WATCHED.store(false, Relaxed);
    (value, took / 64, LONGEST_WAIT.load(Relaxed) / 64)
}

/// Runs work that waits for nobody to its end with nothing in between, and counts its beats.
fn alone<T>(work: impl Future<Output = T>) -> (T, u32) {
    let mut work = pin!(work);
    let mut context = Context::from_waker(Waker::noop());
    interrupts::free(|_| {
        let before = beats();
        loop {
            if let Poll::Ready(value) = work.as_mut().poll(&mut context) {
                return (value, beats().wrapping_sub(before));
            }
        }
    })
}

#[embassy_executor::task]
async fn judge(pool: &'static Pool, desk: &'static KeyDesk, program: &'static mut Program, mut mailbox: Mailbox) {
    let mut findings = Findings;
    try_the_curve(&mut findings).await;

    let keys = Keys::new(desk);
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let mut curve = defmt::unwrap!(Curve::new(arena));
    let mut chip = LoginChip { keys, random: pool, clock: &Ticking, curve: &mut curve };
    let opened = Token::open(&mut program.card, &mut chip, Start::AsItIs, DATE, &mut [0; 256]).await;
    findings.is("no key opens while the second core is off", matches!(opened, Err(Trouble::Chip(ChipFault::Failed))));
    let has_started = mailbox.start().await.is_ok();
    findings.is("the second core starts", has_started);

    let (empty, mut curve) = (Pool::new(), defmt::unwrap!(Curve::new(arena)));
    let chip_without_numbers = LoginChip { keys, random: &empty, clock: &Ticking, curve: &mut curve };
    try_a_login(&mut findings, chip, chip_without_numbers, program).await;
    findings.end();
}

/// The figure, and that it is no higher than this.
fn at_most(findings: &mut Findings, what: &str, got: u32, limit: u32) {
    findings.check(what, got, got.min(limit));
}

const fn bytes(high: u128, low: u128) -> [u8; 32] {
    let (high, low) = (high.to_be_bytes(), low.to_be_bytes());
    let mut bytes = [0; 32];
    let mut at = 0;
    while at < 16 {
        (bytes[at], bytes[at + 16]) = (high[at], low[at]);
        at += 1;
    }
    bytes
}

/// How many points the curve has, but for its last bits.
const ORDER_HIGH: u128 = 0xFFFFFFFF_00000000_FFFFFFFF_FFFFFFFF;
const ORDER_LOW: u128 = 0xBCE6FAAD_A7179E84_F3B9CAC2_FC632551;

/// RFC 6979, A.2.5: the key and its x and y.
const KEY: [u8; 32] = bytes(0xC9AFA9D845BA75166B5C215767B1D693, 0x4E50C3DB36E89B127B8A622B120F6721);
const PUBLIC: [[u8; 32]; 2] = [
    bytes(0x60FED4BA255A9D31C961EB74C6356D68, 0xC049B8923B61FA6CE669622E60F29FB6),
    bytes(0x7903FE1008B8BC99A41AE9E95628BC64, 0xF2F1B20C2D7E9F5177A3C294D4462299),
];

/// The two of its signatures that are with SHA-256.
struct Example {
    digest: [u8; 32],
    number: [u8; 32],
    signature: [[u8; 32]; 2],
}

const EXAMPLES: [Example; 2] = [
    Example {
        digest: bytes(0xAF2BDBE1AA9B6EC1E2ADE1D694F41FC7, 0x1A831D0268E9891562113D8A62ADD1BF),
        number: bytes(0xA6E3C57DD01ABE90086538398355DD4C, 0x3B17AA873382B0F24D6129493D8AAD60),
        signature: [
            bytes(0xEFD48B2AACB6A8FD1140DD9CD45E81D6, 0x9D2C877B56AAF991C34D0EA84EAF3716),
            bytes(0xF7CB1C942D657C41D436C7A1B6E29F65, 0xF3E900DBB9AFF4064DC4AB2F843ACDA8),
        ],
    },
    Example {
        digest: bytes(0x9F86D081884C7D659A2FEAA0C55AD015, 0xA3BF4F1B2B0B822CD15D6C15B0F00A08),
        number: bytes(0xD16B6AE827F17175E040871A1C7EC350, 0x0192C4C92677336EC2537ACAEE0008E0),
        signature: [
            bytes(0xF1ABB023518351CD71D881567B1EA663, 0xED3EFCF6C5132B354F28D3B0B7D38367),
            bytes(0x019F4113742A2B14BD25926B49C64915, 0x5F267E60D3814B4C0CC84250E46F0083),
        ],
    },
];

/// The ends of what a key can be, and some with long rows of equal bits.
const ODD_ONES: [[u8; 32]; 8] = [
    bytes(0, 1),
    bytes(0, 2),
    bytes(0, 3),
    bytes(ORDER_HIGH, ORDER_LOW - 1),
    bytes(ORDER_HIGH, ORDER_LOW - 2),
    bytes(1 << 127, 0),
    bytes(0x0000_0000_FFFF_FFFF_FFFF_FFFF_0000_0000, u128::MAX),
    bytes(0x7FFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF, u128::MAX),
];

async fn try_the_curve(findings: &mut Findings) {
    let key = defmt::unwrap!(PrivateKey::new(&KEY));
    let is_right = |got: &[u8; 64], wanted: &[[u8; 32]; 2]| got == wanted.as_flattened();
    let (public, took, waited) = watched(pin!(key.public_key())).await;
    findings.is("the public key of RFC 6979", is_right(&public, &PUBLIC));
    at_most(findings, "a public key takes, in us", took, 8000);
    at_most(findings, "and a neighbor waits at most, in us", waited, 2000);
    for Example { digest, number, signature } in &EXAMPLES {
        let (signed, took, waited) = watched(pin!(key.sign(digest, number))).await;
        findings.is("a signature of RFC 6979", signed.is_some_and(|signed| is_right(&signed, signature)));
        at_most(findings, "a signature takes, in us", took, 8000);
        at_most(findings, "and a neighbor waits at most, in us", waited, 2000);
    }
    at_most(findings, "bytes of a signature that waits", size_of_val(&key.sign(&KEY, &KEY)) as u32, 512);

    findings.is("zero is no key", PrivateKey::new(&[0; 32]).is_none());
    findings.is("nor is what the curve has", PrivateKey::new(&bytes(ORDER_HIGH, ORDER_LOW)).is_none());
    findings.is("nor all ones", PrivateKey::new(&[0xFF; 32]).is_none());
    findings.is("and none signs with zero", key.sign(&KEY, &[0; 32]).await.is_none());

    let (mut wrong_keys, mut wrong_signatures) = (0, 0);
    let mut times = [Range::EMPTY; 2];
    let mut state = 0x9E37_79B9_7F4A_7C15;
    let others: [[u8; 32]; 12] = core::array::from_fn(|_| made_up(&mut state));
    for (at, private) in ODD_ONES.iter().chain(&others).enumerate() {
        // The digests of the first ones are above what the curve has.
        let digest = if at < 4 { [0xFF - at as u8; 32] } else { made_up(&mut state) };
        let number = if at < 8 { ODD_ONES[7 - at] } else { made_up(&mut state) };
        let ours = defmt::unwrap!(PrivateKey::new(private));
        let theirs = defmt::unwrap!(SigningKey::from_slice(private).ok());
        let (public, for_key) = alone(ours.public_key());
        let (signature, for_signature) = alone(ours.sign(&digest, &number));
        let expected = scalar(private)
            .zip(scalar(&number))
            .and_then(|(private, number)| sign_prehashed::<p256::NistP256>(&private, &number, &digest).ok());
        wrong_keys += u32::from(theirs.verifying_key().to_sec1_point(false).as_bytes()[1..] != public);
        wrong_signatures += u32::from(signature != expected.map(|(signature, _)| signature.to_bytes().into()));
        times[0].take(for_key);
        times[1].take(for_signature);
        yield_now().await;
    }
    findings.check("of twenty keys RustCrypto has others for", wrong_keys, 0);
    findings.check("of twenty signatures it has others for", wrong_signatures, 0);
    // One instruction is a little more than one beat here, and where it falls between two is left to chance.
    at_most(findings, "beats between the fastest and slowest key", times[0].width(), 2);
    at_most(findings, "beats between the fastest and slowest signature", times[1].width(), 2);
    at_most(findings, "beats of the slowest key", times[0].most, 400_000);
    at_most(findings, "beats of the slowest signature", times[1].most, 450_000);
}

fn scalar(bytes: &[u8; 32]) -> Option<NonZeroScalar> {
    NonZeroScalar::try_from(&bytes[..]).ok()
}

#[derive(Clone, Copy)]
struct Range {
    least: u32,
    most: u32,
}

impl Range {
    const EMPTY: Self = Self { least: u32::MAX, most: 0 };

    fn take(&mut self, value: u32) {
        *self = Self { least: self.least.min(value), most: self.most.max(value) };
    }

    const fn width(self) -> u32 {
        self.most - self.least
    }
}

/// Some number below what the curve has, the same in each run.
fn made_up(state: &mut u64) -> [u8; 32] {
    let mut bytes = [0; 32];
    for word in bytes.as_chunks_mut::<8>().0 {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        *word = state.to_be_bytes();
    }
    bytes[0] &= 0x7F;
    bytes
}

/// A card that is only memory.
struct Memory {
    files: Vec<(File, Vec<u8, 512>), 4>,
}

impl Card for Memory {
    type Fault = Full;

    async fn read(&mut self, file: File, into: &mut [u8]) -> Result<Option<usize>, Full> {
        let Some((_, text)) = self.files.iter().find(|(name, _)| *name == file) else { return Ok(None) };
        into.iter_mut().zip(text).for_each(|(place, byte)| *place = *byte);
        Ok(Some(text.len()))
    }

    async fn save(&mut self, file: File, text: &[u8]) -> Result<(), Full> {
        self.set_aside(file).await?;
        let text = Vec::from_slice(text).map_err(|_| Full)?;
        self.files.push((file, text)).map_err(|_| Full)
    }

    async fn set_aside(&mut self, file: File) -> Result<(), Full> {
        self.files.retain(|(name, _)| *name != file);
        Ok(())
    }
}

#[derive(Debug)]
struct Full;

/// A program on a computer, with its channel on the cable, and the card that the key has.
struct Program {
    hid: Hid,
    channel: u32,
    card: Memory,
    /// The last answer.
    data: Vec<u8, 1024>,
}

const EVERYONE: u32 = u32::MAX;
const INIT: u8 = 0x86;
const MESSAGE: u8 = 0x83;

/// How many bytes the work on an answer has, and how long it took and the longest that a neighbor waited, both in
/// microseconds.
#[derive(Default)]
struct Cost {
    size: u32,
    took: u32,
    waited: u32,
}

impl Program {
    const fn new() -> Self {
        Self { hid: Hid::new(0x0101_0101), channel: 0, card: Memory { files: Vec::new() }, data: Vec::new() }
    }

    fn start(&mut self) {
        let hello = packet(EVERYONE, INIT, &[0, 8, 1, 2, 3, 4, 5, 6, 7, 8]);
        if let Received::Answer(packets) = self.hid.receive(&hello, now()) {
            let channel = packets.last().and_then(|answer| answer[15..].first_chunk().copied());
            self.channel = channel.map_or(0, u32::from_be_bytes);
        }
    }

    fn status(&self) -> u32 {
        self.data.last_chunk().map_or(0, |status| u16::from_be_bytes(*status).into())
    }

    /// Asks once, lets the person agree and asks again, as programs do. It says whether the first time was only a
    /// question to the person.
    async fn ask(&mut self, token: &mut Token, chip: &mut LoginChip<'_>, how: [u8; 2], data: &[&[u8]]) -> (bool, Cost) {
        let mut answers = [(0, Cost::default()), (0, Cost::default())];
        for answer in &mut answers {
            let cost = self.send(token, chip, how, data).await;
            *answer = (self.status(), cost);
            if let Some(question) = token.question(now()) {
                token.reply(question, Reply::Agree, now());
            }
        }
        let [(first, _), (_, cost)] = answers;
        (first == NOBODY_AGREED, cost)
    }

    /// Sends a message of U2F, lets the key work on it, and puts the packets of its answer together.
    async fn send(
        &mut self,
        token: &mut Token,
        chip: &mut LoginChip<'_>,
        [command, consent]: [u8; 2],
        data: &[&[u8]],
    ) -> Cost {
        let length: usize = data.iter().map(|part| part.len()).sum();
        let mut sent: Vec<u8, 256> = Vec::new();
        // The length of all, the message with the length of its data, and that any length of answer will do.
        let start = [0, 7 + length as u8 + 2, 0, command, consent, 0, 0, 0, length as u8];
        for part in [&start[..]].iter().chain(data).chain(&[&[0, 0][..]]) {
            defmt::unwrap!(sent.extend_from_slice(part).ok());
        }
        let (first, rest) = sent.split_at(59);
        let rest = rest.chunks(59).enumerate().map(|(place, part)| packet(self.channel, place as u8, part));
        let mut cost = Cost::default();
        self.data.clear();
        for packet in [packet(self.channel, MESSAGE, first)].into_iter().chain(rest) {
            if let Received::Message(message) = self.hid.receive(&packet, now()) {
                let work = token.answer(&mut self.card, chip, message.room, message.length, now());
                let size = size_of_val(&work) as u32;
                let (answer, took, waited) = watched(pin!(work)).await;
                cost = Cost { size, took, waited };
                for (at, packet) in message.answer(answer.length).enumerate() {
                    let start = if at == 0 { 7 } else { 5 };
                    defmt::unwrap!(self.data.extend_from_slice(&packet[start..]).ok());
                }
                self.data.truncate(answer.length);
            }
        }
        cost
    }
}

fn packet(channel: u32, command: u8, data: &[u8]) -> Packet {
    let mut packet = [0; 64];
    packet[..4].copy_from_slice(&channel.to_be_bytes());
    packet[4] = command;
    packet[5..5 + data.len()].copy_from_slice(data);
    packet
}

fn now() -> u64 {
    Instant::now().as_millis()
}

const DATE: u32 = 1_700_000_000;
const CHALLENGE: [u8; 32] = [0xCC; 32];
const SITE: [u8; 32] = [0xAA; 32];
const REGISTER: [u8; 2] = [1, 3];
const SIGN_IN: [u8; 2] = [2, 3];
const DONE: u32 = 0x9000;
const NOBODY_AGREED: u32 = 0x6985;
const TROUBLE: u32 = 0x6F00;

/// Whether this is the signature of these parts, as a site checks it.
fn is_signed(key: &VerifyingKey, parts: &[&[u8]], signature: &[u8]) -> bool {
    let signed: Vec<u8, 256> = parts.iter().flat_map(|part| part.iter().copied()).collect();
    Signature::from_der(signature).is_ok_and(|signature| key.verify(&signed, &signature).is_ok())
}

/// What a site keeps of a registration, if all in it is right.
fn check_registration(data: &[u8]) -> Option<(VerifyingKey, [u8; 64])> {
    let (public, rest) = data.strip_prefix(&[5])?.split_first_chunk::<65>()?;
    let (handle, rest) = rest.strip_prefix(&[64])?.split_first_chunk::<64>()?;
    let length = match rest {
        [0x30, 0x81, length, ..] => 3 + usize::from(*length),
        [0x30, 0x82, high, low, ..] => 4 + usize::from(u16::from_be_bytes([*high, *low])),
        _ => return None,
    };
    let signature = rest.get(length..)?.strip_suffix(&[0x90, 0])?;
    // There is no certificate on the card, so the new key signs for itself.
    let key = VerifyingKey::from_sec1_bytes(public).ok()?;
    is_signed(&key, &[&[0], &SITE, &CHALLENGE, handle, public], signature).then_some((key, *handle))
}

/// The counter of a sign-in that is right.
fn check_sign_in(key: &VerifyingKey, data: &[u8]) -> Option<u32> {
    let (said, signature) = data.strip_suffix(&[0x90, 0])?.split_first_chunk::<5>()?;
    let [1, counter @ ..] = said else { return None };
    is_signed(key, &[&SITE, said, &CHALLENGE], signature).then(|| u32::from_be_bytes(*counter))
}

async fn try_a_login(
    findings: &mut Findings,
    mut chip: LoginChip<'_>,
    mut chip_without_numbers: LoginChip<'_>,
    program: &mut Program,
) {
    let room = &mut [0; 256];
    let work = Token::open(&mut program.card, &mut chip, Start::AsItIs, DATE, room);
    at_most(findings, "bytes of a start that waits", size_of_val(&work) as u32, 2560);
    let (opened, _, waited) = watched(pin!(work)).await;
    let Ok(Opened { mut token, is_new, .. }) = opened else {
        return findings.is("the key starts", false);
    };
    findings.is("the key makes its files with slot 11", is_new && program.card.files.len() == 2);
    at_most(findings, "a neighbor waits for that at most, in us", waited, 2000);

    program.start();
    findings.is("a program gets a channel", program.channel == 0x0101_0101);
    let (asks, cost) = program.ask(&mut token, &mut chip, REGISTER, &[&CHALLENGE, &SITE]).await;
    findings.is("a site gets no key before somebody agrees", asks);
    findings.check("and then it gets one", program.status(), DONE);
    at_most(findings, "bytes of an answer that waits", cost.size, 2560);
    at_most(findings, "a registration takes, in us", cost.took, 60_000);
    at_most(findings, "and a neighbor waits at most, in us", cost.waited, 8000);
    let registered = check_registration(&program.data);
    findings.is("all in it is right", registered.is_some());
    let Some((key, handle)) = registered else { return };

    // The second time as after a restart, with what is on the card.
    for counter in 1..=2 {
        let (asks, cost) = program.ask(&mut token, &mut chip, SIGN_IN, &[&CHALLENGE, &SITE, &[64], &handle]).await;
        findings.is("nobody signs in before somebody agrees", asks);
        let counted = check_sign_in(&key, &program.data).unwrap_or(0);
        findings.check("the signature is right, with the counter", counted, counter);
        at_most(findings, "a sign-in takes, in us", cost.took, 40_000);
        at_most(findings, "and a neighbor waits at most, in us", cost.waited, 8000);
        let opened = Token::open(&mut program.card, &mut chip, Start::AsItIs, DATE, room).await;
        findings.is("the same key starts again", opened.as_ref().is_ok_and(|opened| !opened.is_new));
        let Ok(opened) = opened else { return };
        token = opened.token;
    }

    let mut number = [0x55; 32];
    let start = Instant::now();
    let answer = chip_without_numbers.random(&mut number).await;
    let took = start.elapsed();
    findings.is("without random numbers there is a fault", answer == Err(ChipFault::Failed));
    // The clock that a part gets counts whole milliseconds.
    findings.is("after a second", took > Duration::from_millis(998) && took < Duration::from_millis(1100));
    findings.is("and no zeros", number == [0x55; 32]);
    let (asks, _) = program.ask(&mut token, &mut chip_without_numbers, REGISTER, &[&CHALLENGE, &SITE]).await;
    findings.check("so a site gets no key", program.status(), if asks { TROUBLE } else { 0 });
    findings.check("and only hears that", program.data.len() as u32, 2);
}
