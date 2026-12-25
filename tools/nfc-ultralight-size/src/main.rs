// SPDX-License-Identifier: GPL-3.0-only

//! What `tools/nfc-size` is for the base of NFC, for MIFARE Ultralight, Type 4 Tags and NDEF. It never runs. When the
//! firmware reads these cards, the firmware is what to measure, and this can go.
//!
//! ```sh
//! export RUSTFLAGS="-C link-arg=--entry=_start -C target-cpu=cortex-m4"
//! cargo build --locked --release --manifest-path tools/nfc-ultralight-size/Cargo.toml --target-dir target/nfc-size \
//!     --target thumbv7em-none-eabihf      # and --no-default-features --features ndef for a part of it
//! size -A target/nfc-size/thumbv7em-none-eabihf/release/nfc-ultralight-size    # .text and .rodata
//! nm -S target/nfc-size/thumbv7em-none-eabihf/release/nfc-ultralight-size | grep MEMORY    # each state, in hex
//! ```

#![no_std]
#![no_main]

use core::hint::black_box;
use core::panic::PanicInfo;

use oxiflipper_ndef::{Area, Meaning, Record, Security, Text, Writer, wrapped};
use oxiflipper_nfc::blocks::{Answering, Application, Asking, Message, Work};
use oxiflipper_nfc::file::{Load, Stored, load, save};
use oxiflipper_nfc::{Frame, Heard, Protocol, Reader, Reply, Step, a};
use oxiflipper_type4 as type4;
use oxiflipper_ultralight as ultralight;
use oxiflipper_ultralight::{Card, Keys, Model, Secret, password};

/// As long as each of these.
macro_rules! memory {
    ($($name:ident: $type:ty),* $(,)?) => {
        $(#[used]
        static $name: [u8; size_of::<$type>()] = [0; size_of::<$type>()];)*
    };
}

memory! {
    MEMORY_ULTRALIGHT_CARD: Card,
    MEMORY_ULTRALIGHT_READER: a::Reader<ultralight::Reading<'static>>,
    MEMORY_ULTRALIGHT_WRITER: a::Reader<ultralight::Writing<'static>>,
    MEMORY_ULTRALIGHT_TAG: a::Chip<ultralight::Emulated<'static>>,
    MEMORY_TYPE_4_CARD: type4::Tag<'static>,
    MEMORY_TYPE_4_READER: a::Reader<Asking<type4::Reading<'static, 'static>>>,
    MEMORY_TYPE_4_WRITER: a::Reader<Asking<type4::Writing<'static>>>,
    MEMORY_TYPE_4_TAG: a::Chip<Answering<type4::Emulated<'static, 'static>>>,
    MEMORY_NDEF_RECORD: Record<'static>,
}

struct Silent;

impl Application for Silent {
    fn chosen(&mut self) {}

    fn command(&mut self, _: &[u8], _: &mut Message) -> Work {
        black_box(Work::Silence)
    }

    fn resume(&mut self, _: &mut Message) -> Work {
        black_box(Work::Silence)
    }
}

#[inline(never)]
fn read(mut reader: impl Reader) {
    loop {
        match reader.next() {
            Step::Over => return,
            step => black_box(step),
        };
        reader.heard(black_box(Heard::Silence));
    }
}

#[inline(never)]
fn be(mut card: impl oxiflipper_nfc::Card, frame: &Frame) {
    while let Reply::Send { .. } = black_box(card.heard(black_box(frame))) {
        card.field_lost();
    }
    card.chosen();
}

#[inline(never)]
fn opened(text: &[u8], protocol: Protocol, loading: &mut impl Load) {
    let _ = black_box(load(text, protocol, loading));
}

#[inline(never)]
fn saved(card: &impl Stored) {
    let mut writer = save(card);
    let mut piece = [0; 64];
    while writer.fill(&mut piece) != 0 {
        black_box(&piece);
    }
}

#[inline(never)]
fn base(text: &[u8], identity: a::Identity, frame: &Frame) {
    read(a::Reader::new(()));
    read(a::Reader::new(Asking::new(())));
    be(a::Chip::new(identity, ()), frame);
    be(a::Chip::new(identity, Answering::new(Default::default(), Silent)), frame);
    let mut loading = a::Loading::default();
    opened(text, Protocol::Iso14443_3a, &mut loading);
    if let Some(card) = loading.identity() {
        saved(&card);
    }
}

#[inline(never)]
fn ultralight(text: &[u8], identity: a::Identity, frame: &Frame) {
    let mut card = Card::new();
    let secret = black_box(Some(Secret::Password([0; 4])));
    if cfg!(feature = "ultralight-reads") {
        if let Some(secret) = secret {
            read(a::Reader::new(ultralight::Reading::new(&mut card).open_with(secret)));
        }
        let mut keys = Keys::default();
        text.iter().for_each(|byte| _ = black_box(keys.next(*byte)));
        if let a::Uid::Seven(uid) = &identity.uid {
            black_box((password::amiibo(uid), password::xiaomi(uid)));
        }
        card.missing().for_each(|pages| _ = black_box(pages));
    }
    if cfg!(feature = "ultralight-writes") {
        read(a::Reader::new(ultralight::Writing::new(&card, secret)));
    }
    if cfg!(feature = "ultralight-is") {
        card.renew(black_box(Model::Ntag215), black_box(true), black_box([0; 6]));
        be(a::Chip::new(identity, ultralight::Emulated::new(&mut card, black_box(1))), frame);
    }
    if cfg!(feature = "ultralight-files") {
        opened(text, Protocol::Ultralight, &mut ultralight::Loading::new(&mut card));
        saved(&card);
    }
}

#[inline(never)]
fn type_4(text: &[u8], identity: a::Identity, frame: &Frame) {
    let mut memory = [0; 64];
    let mut tag = type4::Tag::new(black_box(&mut memory));
    if cfg!(feature = "type-4-reads") {
        read(a::Reader::new(Asking::new(type4::Reading::new(&mut tag))));
        if let Some(version) = &tag.version {
            black_box((version.chip(), version.uid(), version.batch(), version.made()));
        }
    }
    if cfg!(feature = "type-4-writes") {
        read(a::Reader::new(Asking::new(type4::Writing::new(text, black_box(true)))));
    }
    if cfg!(feature = "type-4-is") {
        tag.renew(black_box([0; 6]));
        be(a::Chip::new(identity, Answering::new(tag.ats.clone(), type4::Emulated::new(&mut tag))), frame);
    }
    if cfg!(feature = "type-4-files") {
        opened(text, Protocol::Type4, &mut type4::Loading::new(&mut tag));
        saved(&tag);
    }
}

#[inline(never)]
fn letters(text: Text<'_>) {
    text.letters().for_each(|letter| _ = black_box(letter));
}

#[inline(never)]
fn mean(record: &Record<'_>) {
    match record.meaning() {
        Meaning::Link(link) => {
            black_box(link.link_kind());
            letters(link);
        }
        Meaning::Text { language, text } => [language, text].into_iter().for_each(letters),
        Meaning::Contact(contact) => contact.fields().for_each(|(field, text)| {
            black_box(field);
            letters(text);
        }),
        Meaning::Wifi(wifi) => {
            black_box(wifi.security);
            [Some(wifi.name), wifi.key].into_iter().flatten().for_each(letters);
        }
        Meaning::Bluetooth(device) => {
            black_box((device.address, device.class));
            device.name.into_iter().for_each(letters);
        }
        Meaning::AndroidApp(text) | Meaning::Media(text) | Meaning::External(text) => letters(text),
        Meaning::Nothing | Meaning::Poster | Meaning::Unknown | Meaning::Broken => {}
    }
}

#[inline(never)]
fn ndef(text: &[u8]) {
    if cfg!(feature = "ndef-reads") {
        let area = match black_box(0) {
            2 => Area::type_2(&text),
            3 => Area::type_3(&text),
            4 => Some(Area::type_4(&text, text.len())),
            5 => Area::type_5(&text),
            _ => Area::classic(&text),
        };
        for record in area.iter().flat_map(Area::messages).flat_map(|message| message.records()) {
            mean(&record);
            record.inside().for_each(|record| mean(&record));
        }
    }
    if cfg!(feature = "ndef-writes") {
        let mut memory = [0; 64];
        let word = black_box("");
        let mut writer = Writer::new(black_box(&mut memory));
        writer.link(word);
        writer.text(word, word);
        writer.poster(word, word, word);
        writer.contact(word);
        writer.wifi(word, word, black_box(Security::Wpa2));
        writer.bluetooth(black_box([0; 6]), word, black_box(true));
        writer.android_app(word);
        black_box(writer.finish());
        wrapped(&memory).for_each(|byte| _ = black_box(byte));
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

// SAFETY: this program has no other function with that name, and nothing calls this one.
#[unsafe(no_mangle)]
extern "C" fn _start() -> ! {
    let text = black_box(&b""[..]);
    let frame = Frame::from_stream(text, black_box(9));
    let identity = black_box(a::Identity { uid: a::Uid::Four([0; 4]), atqa: [0; 2], sak: 0 });
    base(text, identity, &frame);
    ultralight(text, identity, &frame);
    type_4(text, identity, &frame);
    ndef(text);
    loop {}
}
