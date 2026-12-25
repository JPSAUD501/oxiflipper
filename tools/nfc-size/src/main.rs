// SPDX-License-Identifier: GPL-3.0-only

//! Calls everything that the base of NFC has for a driver and for a family, so that the linker keeps all of it. It is only
//! measured, and never runs. When the firmware reads cards, the firmware is what to measure, and this can go.
//!
//! ```sh
//! export RUSTFLAGS="-C link-arg=--entry=_start -C target-cpu=cortex-m4"
//! cargo build --locked --release --manifest-path tools/nfc-size/Cargo.toml --target-dir target/nfc-size \
//!     --target thumbv7em-none-eabihf      # and --no-default-features --features a,files for a part of it
//! # A family is a feature too, such as desfire, with readers, facts, writers, family-cards and family-files for its parts.
//! size -A target/nfc-size/thumbv7em-none-eabihf/release/nfc-size    # .text and .rodata
//! nm -S target/nfc-size/thumbv7em-none-eabihf/release/nfc-size | grep MEMORY    # the size of each state, in hex
//! ```

#![no_std]
#![no_main]

#[cfg(feature = "desfire")]
mod desfire;
#[cfg(feature = "emv")]
mod emv;
#[cfg(feature = "st25tb")]
mod st25tb;

use core::hint::black_box;
use core::panic::PanicInfo;

use oxiflipper_nfc::apdu::{Command, Status, answer};
use oxiflipper_nfc::blocks::{self, Answering, Application, Asking, Ats, Introduced, Message, Next, Talk, Work};
use oxiflipper_nfc::file::{Load, Stored, load, save};
use oxiflipper_nfc::{Card, Dialog, Frame, Heard, Protocol, Reader, Reply, Scan, Step, Trouble, a, b};

/// As long as each of these.
macro_rules! memory {
    ($($name:ident: $type:ty),* $(,)?) => {
        $(#[used]
        static $name: [u8; size_of::<$type>()] = [0; size_of::<$type>()];)*
    };
}

memory! {
    MEMORY_FRAME: Frame,
    MEMORY_READER_3A: a::Reader<()>,
    MEMORY_READER_4A: a::Reader<Asking<()>>,
    MEMORY_READER_3B: b::Reader<()>,
    MEMORY_READER_4B: b::Reader<Asking<()>>,
    MEMORY_CARD_3A: a::Chip<()>,
    MEMORY_CARD_4A: a::Chip<Answering<Echo<0>>>,
    MEMORY_CARD_4B: b::Chip<Answering<Echo<0>>>,
    MEMORY_SCAN: Scan,
}

#[cfg(feature = "desfire")]
memory! {
    MEMORY_DESFIRE_READER: a::Reader<Asking<oxiflipper_desfire::Reading<'static>>>,
    MEMORY_DESFIRE_LOADING: oxiflipper_desfire::Loading<'static>,
}

#[cfg(feature = "emv")]
memory! {
    MEMORY_EMV_READER: a::Reader<Asking<oxiflipper_emv::Reading>>,
    MEMORY_EMV_CARD: oxiflipper_emv::Card,
    MEMORY_EMV_LOADING: oxiflipper_emv::Loading,
}

#[cfg(feature = "st25tb")]
memory! {
    MEMORY_ST25TB_READER: oxiflipper_st25tb::Reader<oxiflipper_st25tb::Reading>,
    MEMORY_ST25TB_WRITER: oxiflipper_st25tb::Reader<oxiflipper_st25tb::Writing>,
    MEMORY_ST25TB_CARD: oxiflipper_st25tb::Memory,
    MEMORY_ST25TB_CHIP: oxiflipper_st25tb::Chip,
}

/// The least that a family can be. The number makes several of them.
struct Asker<const KIND: u8>;

impl<const KIND: u8> Talk for Asker<KIND> {
    fn chosen(&mut self, card: Introduced<'_>) {
        black_box((KIND, card));
    }

    fn ask(&mut self, command: &mut Message) -> Next {
        Command::select(black_box(b"application")).write(command);
        black_box(Next::Send)
    }

    fn told(&mut self, message: Result<&[u8], Trouble>) {
        black_box(message.ok().and_then(answer));
    }
}

struct Echo<const KIND: u8>;

impl<const KIND: u8> Application for Echo<KIND> {
    fn chosen(&mut self) {
        black_box(KIND);
    }

    fn command(&mut self, command: &[u8], answer: &mut Message) -> Work {
        black_box(Command::read(command));
        Status::DONE.end(answer);
        black_box(Work::Done)
    }

    fn resume(&mut self, _: &mut Message) -> Work {
        black_box(Work::Silence)
    }
}

#[inline(never)]
fn read(reader: &mut impl Reader) {
    loop {
        match reader.next() {
            Step::Over => return,
            step => black_box(step),
        };
        reader.heard(black_box(Heard::Silence));
    }
}

#[inline(never)]
fn be(mut card: impl Card, frame: &Frame) {
    while let Reply::Send { .. } = black_box(card.heard(black_box(frame))) {
        card.field_lost();
    }
    card.chosen();
}

#[inline(never)]
fn keep<L: Load + Default, S: Stored>(text: &[u8], protocol: Protocol, card: impl Fn(&L) -> Option<S>) {
    let mut loading = L::default();
    if black_box(load(text, protocol, &mut loading)).is_err() {
        return;
    }
    if let Some(card) = card(&loading) {
        put(&card);
    }
}

#[inline(never)]
fn put(card: &impl Stored) {
    let mut writer = save(card);
    let mut piece = [0; 64];
    while writer.fill(&mut piece) != 0 {
        black_box(&piece);
    }
}

fn session<D: Dialog<a::Identity>>(dialog: D) -> a::Reader<D> {
    a::Reader::new(dialog)
}

fn run() {
    let text = black_box(&b""[..]);
    let frame = Frame::from_stream(text, black_box(9));
    let mut scan = Scan::new();
    while let Some(protocol) = scan.next() {
        scan.tried(black_box(protocol) == black_box(Protocol::Felica));
    }
    scan.found().for_each(|protocol| {
        black_box(protocol);
    });

    let uid = black_box(a::Uid::Four([0; 4]));
    let number = black_box(a::Identity { uid, atqa: [0; 2], sak: 0 });
    let number_b = black_box(b::Identity { uid: [0; 4], application: [0; 4], protocol: [0; 3] });
    let ats = Ats::new(text).unwrap_or_default();
    if cfg!(feature = "a") {
        read(&mut session(()));
    }
    if cfg!(feature = "blocks-a") {
        read(&mut session(Asking::new(Asker::<0>)));
    }
    if cfg!(feature = "b") {
        read(&mut b::Reader::new(()));
    }
    if cfg!(feature = "blocks-b") {
        read(&mut b::Reader::new(Asking::new(Asker::<0>)));
    }
    if cfg!(feature = "cards") {
        if cfg!(feature = "a") {
            be(a::Chip::new(number, ()), &frame);
        }
        if cfg!(feature = "blocks-a") {
            be(a::Chip::new(number, Answering::new(ats.clone(), Echo::<0>)), &frame);
        }
        if cfg!(feature = "blocks-b") {
            be(b::Chip::new(number_b, Answering::new(Ats::default(), Echo::<0>)), &frame);
        }
    }
    if cfg!(feature = "reader-again") {
        read(&mut session(Asking::new(Asker::<1>)));
    }
    if cfg!(feature = "card-again") {
        be(a::Chip::new(number, Answering::new(ats, Echo::<1>)), &frame);
    }
    if cfg!(feature = "files") {
        if cfg!(feature = "a") {
            keep(text, Protocol::Iso14443_3a, a::Loading::identity);
        }
        if cfg!(feature = "blocks-a") {
            keep(text, Protocol::Iso14443_4a, blocks::Loading::card);
        }
        if cfg!(feature = "b") {
            keep(text, Protocol::Iso14443_3b, b::Loading::identity);
        }
        if cfg!(feature = "blocks-b") {
            keep(text, Protocol::Iso14443_4b, |card: &b::Loading| card.identity().map(blocks::CardB));
        }
    }
    #[cfg(feature = "desfire")]
    desfire::run(text, &frame, number);
    #[cfg(feature = "emv")]
    emv::run(text, number);
    #[cfg(feature = "st25tb")]
    st25tb::run(text, &frame);
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

// SAFETY: this program has no other function with that name, and nothing calls this one.
#[unsafe(no_mangle)]
extern "C" fn _start() -> ! {
    run();
    loop {}
}
