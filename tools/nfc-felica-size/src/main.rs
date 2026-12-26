// SPDX-License-Identifier: GPL-3.0-only

//! Calls everything that FeliCa, ISO15693 and SLIX have for a driver and for an app, so that the linker keeps all of it. It
//! is only measured, and never runs. When the firmware reads these cards, the firmware is what to measure, and this can go.
//!
//! ```sh
//! export RUSTFLAGS="-C link-arg=--entry=_start -C target-cpu=cortex-m4"
//! cargo build --locked --release --manifest-path tools/nfc-felica-size/Cargo.toml --target-dir target/nfc-size \
//!     --target thumbv7em-none-eabihf      # and --no-default-features --features felica-read,felica-file for a part of it
//! size -A target/nfc-size/thumbv7em-none-eabihf/release/nfc-felica-size    # .text and .rodata
//! nm -S target/nfc-size/thumbv7em-none-eabihf/release/nfc-felica-size | grep MEMORY    # the size of each state, in hex
//! ```

#![no_std]
#![no_main]

use core::hint::black_box;
use core::panic::PanicInfo;

use oxiflipper_felica as felica;
use oxiflipper_iso15693::{self as tag, Order};
use oxiflipper_nfc::file::{Load, Stored, load, save};
use oxiflipper_nfc::{Card, Frame, Heard, Protocol, Reader, Reply, Step, a};
use oxiflipper_slix::{self as slix, Password, Slix};

/// Bytes of a Standard: enough for 10 systems, 30 areas, 60 services and 150 blocks.
const STANDARD: usize = 3400;
/// A SLIX2 with its counter, and the largest tag that has a UID of this kind: 256 blocks of 32 bytes.
const SLIX2: usize = 80 * 5;
const LARGEST: usize = 256 * 33;

/// As long as each of these.
macro_rules! memory {
    ($($name:ident: $type:ty),* $(,)?) => {
        $(#[used]
        static $name: [u8; size_of::<$type>()] = [0; size_of::<$type>()];)*
    };
}

memory! {
    MEMORY_FELICA_LITE: felica::Card<[u8; felica::ROOM_OF_LITE]>,
    MEMORY_FELICA_READER: felica::Reader<felica::Reading<'static>>,
    MEMORY_FELICA_WRITER: felica::Reader<felica::Writing<'static>>,
    MEMORY_FELICA_CARD: felica::Chip<'static>,
    MEMORY_FELICA_LOADING: felica::Loading<'static>,
    MEMORY_TAG_SLIX2: tag::Card<[u8; SLIX2]>,
    MEMORY_TAG_LARGEST: tag::Card<[u8; LARGEST]>,
    MEMORY_TAG_READER: tag::Reader<tag::Reading<'static>>,
    MEMORY_TAG_EVERYONE: tag::Reader<tag::Everyone<16>>,
    MEMORY_TAG_WRITER: tag::Reader<tag::Writing<'static>>,
    MEMORY_TAG_CARD: tag::Chip<'static>,
    MEMORY_SLIX: Slix,
    MEMORY_SLIX_READER: slix::Reader<'static, slix::Knowing<'static, slix::Reading<'static>>>,
    MEMORY_SLIX_CARD: slix::Chip<'static>,
}

#[inline(never)]
fn read(reader: &mut dyn Reader) {
    loop {
        match reader.next() {
            Step::Over => return,
            step => black_box(step),
        };
        reader.heard(black_box(Heard::Silence));
    }
}

#[inline(never)]
fn be(card: &mut dyn Card, frame: &Frame) {
    while let Reply::Send { .. } = black_box(card.heard(black_box(frame))) {
        card.field_lost();
    }
    card.chosen();
}

fn write<S: Stored>(card: &S) {
    let mut writer = save(card);
    let mut piece = [0; 64];
    while writer.fill(&mut piece) != 0 {
        black_box(&piece);
    }
}

fn open(text: &[u8], protocol: Protocol, card: &mut dyn Load) -> bool {
    black_box(load(text, protocol, card)).is_ok()
}

#[inline(never)]
fn of_felica(text: &[u8], frame: &Frame) {
    let mut card = black_box(felica::Card::<[u8; STANDARD]>::new());
    if cfg!(feature = "felica-file") && open(text, Protocol::Felica, &mut felica::Loading::new(&mut card)) {
        write(&felica::Saving::new(&card));
    }
    let login = black_box(Some(felica::Login { key: [0; 16], challenge: [0; 16] }));
    if cfg!(feature = "felica-read") {
        let mut reader = felica::Reader::new(felica::Reading::with(&mut card, login));
        read(&mut reader);
        black_box(reader.dialog().trust());
    }
    if cfg!(feature = "felica-write") {
        let mut reader = felica::Reader::new(felica::Writing::new(&card, login));
        read(&mut reader);
        black_box(reader.dialog().outcome());
    }
    if cfg!(feature = "felica-card") {
        be(&mut felica::Chip::new(&mut card, black_box(1)), frame);
    }
}

#[inline(never)]
fn of_tag(text: &[u8], frame: &Frame) {
    let mut card = black_box(tag::Card::<[u8; LARGEST]>::new());
    if cfg!(feature = "tag-file") && open(text, Protocol::Iso15693_3, &mut tag::Loading::new(&mut card)) {
        write(&tag::Saving::new(&card));
    }
    if cfg!(feature = "tag-read") {
        read(&mut tag::Reader::new(tag::Reading::new(&mut card)));
    }
    if cfg!(feature = "tag-everyone") {
        let mut reader = tag::Reader::new(tag::Everyone::<16>::default());
        read(&mut reader);
        reader.dialog().found().for_each(|found| {
            black_box(found);
        });
    }
    if cfg!(feature = "tag-write") {
        let mut reader = tag::Reader::new(tag::Writing::new(&card));
        read(&mut reader);
        black_box(reader.dialog().outcome());
        read(&mut tag::Reader::new(tag::Orders::new(&[black_box(Order::write_afi(0))])));
    }
    if cfg!(feature = "tag-card") {
        be(&mut tag::Chip::new(&mut card), frame);
    }
}

#[inline(never)]
fn of_slix(text: &[u8], frame: &Frame) {
    let mut card = black_box(tag::Card::<[u8; SLIX2]>::new());
    let mut more = black_box(Slix::new());
    if cfg!(feature = "slix-file")
        && open(text, Protocol::Slix, &mut slix::Loading::new(&mut card, &mut more))
        && let Some(saving) = slix::Saving::new(&card, &more)
    {
        write(&saving);
    }
    let hidden = black_box(slix::TONIEBOX);
    let known = black_box([(Password::Read, [0; 4]), (Password::Write, [0; 4])]);
    if cfg!(feature = "slix-read") {
        let reading = slix::Knowing::new(&known, slix::Reading::new(&mut card, &mut more)).and_hide([0; 4]);
        read(&mut slix::Reader::looking_for(slix::Opening::with(&hidden), reading));
    }
    if cfg!(feature = "slix-write") {
        let writing = slix::Knowing::new(&known, tag::Writing::new(&card));
        read(&mut slix::Reader::looking_for(slix::Opening::with(&hidden), writing));
    }
    if cfg!(feature = "slix-card")
        && let Some(model) = black_box(slix::Model::of(card.uid))
    {
        be(&mut slix::Chip::with(&mut card, slix::Nxp::new(model, &mut more, 1)), frame);
    }
}

fn run() {
    let text = black_box(&b""[..]);
    let frame = Frame::from_stream(text, black_box(9));

    let mut card = a::Loading::default();
    if open(text, Protocol::Iso14443_3a, &mut card)
        && let Some(card) = card.identity()
    {
        write(&card);
    }
    read(&mut a::Reader::new(()));

    if cfg!(any(feature = "felica-read", feature = "felica-write", feature = "felica-card", feature = "felica-file")) {
        of_felica(text, &frame);
    }
    if cfg!(any(
        feature = "tag-read",
        feature = "tag-everyone",
        feature = "tag-write",
        feature = "tag-card",
        feature = "tag-file"
    )) {
        of_tag(text, &frame);
    }
    if cfg!(any(feature = "slix-read", feature = "slix-write", feature = "slix-card", feature = "slix-file")) {
        of_slix(text, &frame);
    }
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
