// SPDX-License-Identifier: GPL-3.0-only

//! Calls everything that the Sub-GHz engine has for the firmware, so that the linker keeps all of it. It is only
//! measured, and never runs. When the firmware listens to remotes, the firmware is what to measure, and this can go.
//!
//! ```sh
//! export RUSTFLAGS="-C link-arg=--entry=_start -C target-cpu=cortex-m4"
//! cargo build --locked --release --manifest-path tools/subghz-size/Cargo.toml --target-dir target/subghz-size \
//!     --target thumbv7em-none-eabihf
//! size -A target/subghz-size/thumbv7em-none-eabihf/release/subghz-size    # .text and .rodata
//! nm -S target/subghz-size/thumbv7em-none-eabihf/release/subghz-size | grep SIZE_OF    # RAM
//! ```

#![no_std]
#![no_main]

use core::hint::black_box;
use core::panic::PanicInfo;
use core::pin::pin;
use core::task::{Context, Waker};

use oxiflipper_files::{Error, Line, Part, Reader, Writer};
use oxiflipper_signal::{Decoder, Encoder, Pulse, Source};
use oxiflipper_subghz::{
    BinRaw, BinRawFinder, Cipher, Code, Debounce, Gate, History, Hopper, Key, LastSettings, LastSettingsReader, New,
    Player, Press, Protocol, RawReader, Receiver, Recorder, Recording, Remote, Sealer, Search, SecretReader, Secrets,
    Selection, Sender, Settings, SettingsReader, Signal, Strength, SubReader, WhenFull,
};

/// Each has as many bytes as a value of that type.
macro_rules! sizes {
    ($($name:ident = $type:ty),* $(,)?) => {$(
        #[used]
        static $name: [u8; size_of::<$type>()] = [0; size_of::<$type>()];
    )*};
}

sizes! {
    SIZE_OF_RECEIVER = Receiver,
    SIZE_OF_CODE = Code,
    SIZE_OF_SENDER = Sender,
    SIZE_OF_SUB_READER = SubReader<'static>,
    SIZE_OF_BIN_RAW = BinRaw,
    SIZE_OF_RECORDER = Recorder,
    SIZE_OF_PLAYER = Player<()>,
    SIZE_OF_SECRET_READER = SecretReader,
    SIZE_OF_SEARCH = Search,
    SIZE_OF_SETTINGS = Settings,
    SIZE_OF_LAST_SETTINGS = LastSettings,
    SIZE_OF_HISTORY_OF_50 = History<(), 50>,
}

struct Card;

impl Recording for Card {
    type Error = Error;

    async fn read(&mut self, out: &mut [u8]) -> Result<usize, Error> {
        Ok(black_box(out).len())
    }
}

struct Chip;

impl Cipher for Chip {
    fn decrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        black_box(block)
    }

    fn encrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        black_box(block)
    }
}

fn read(mut file: &[u8], mut each: impl FnMut(&Part<'_>)) {
    let mut reader = Reader::<64>::new();
    while let Some(part) = reader.next(&mut file) {
        each(&part);
    }
    if let Some(part) = reader.finish() {
        each(&part);
    }
}

fn write<'a>(lines: impl Iterator<Item = Line<'a>>) {
    let mut writer = Writer::new(lines);
    let mut piece = [0; 64];
    while writer.fill(&mut piece) > 0 {
        black_box(&piece);
    }
}

fn send(mut pulses: impl Encoder) {
    pulses.by_ref().for_each(|pulse| {
        black_box(pulse);
    });
    pulses.again();
}

#[inline(never)]
fn listen(pulses: &[Pulse], room: &mut [Pulse], bin_raw: &mut BinRaw, history: &mut History<(), 50>) {
    let mut receiver = Receiver::new(black_box(Selection::ALL));
    let (mut debounce, mut finder) = (Debounce::default(), BinRawFinder::new(room));
    let mut recorder = Recorder::default();
    let (mut gate, mut hopper) = (Gate::new(Some(Strength(-700))), Hopper::new(4, Strength(-900)));
    for pulse in pulses.iter().filter_map(|pulse| debounce.feed(*pulse)) {
        if let Some(code) = receiver.feed(pulse).or_else(|| receiver.silence()) {
            black_box(history.add(code, (), black_box(5)));
        }
        finder.feed(pulse);
        let strength = black_box(Strength(-900));
        black_box((gate.is_open(strength), hopper.next(strength)));
        if finder.hear(strength, bin_raw) {
            write(bin_raw.lines());
            send(bin_raw.play());
        }
        black_box(&*recorder.feed(pulse));
    }
    black_box(&*recorder.pause());
    black_box(&*recorder.finish());
    history.remove_repeats();
}

#[inline(never)]
fn keys(file: &[u8], code: &Code) {
    let (mut reader, mut search) = (SecretReader::default(), Search::new(code));
    read(file, |part| {
        if let Ok(Some(Secrets::Key(key))) = black_box(reader.read(part, &mut Chip)) {
            search.offer(&key);
        }
    });
    black_box(reader.missing());
    let (table, mut sealer) = (Secrets::Table([0; 32]), Sealer::new([0; 16]));
    write(sealer.header(&table));
    black_box(sealer.seal(&table, &mut Chip).as_bytes());
    let (code, secret) = search.finish();
    code.facts(&secret, |fact| {
        black_box(fact);
    });
    if let Ok(sending) = code.press(&black_box(Press::of(Key::Up)), &secret) {
        send(sending.sender);
        let update = sending.kept.update();
        black_box(&update);
    }
    let remote = black_box(Remote { serial: 1, button: 1, counter: None });
    let new = New { protocol: black_box(Protocol::KeeLoq), bits: 64, remote, seed: None };
    black_box(new.code(&secret)).ok();
}

#[inline(never)]
fn files(file: &[u8], bin_raw: &mut BinRaw) {
    let mut reader = SubReader::new(bin_raw);
    read(file, |part| {
        black_box(reader.read(part)).ok();
    });
    if let Ok(saved) = black_box(reader.finish()) {
        write(saved.radio.lines());
        write(saved.radio.recording_lines());
        match saved.signal {
            Signal::Code(code) => {
                write(code.lines());
                keys(file, &code);
            }
            Signal::Raw(place) => {
                let mut raw = RawReader::at(place);
                while let Some(pulse) = raw.next(&mut black_box(file)) {
                    black_box(pulse).ok();
                }
                let mut player = Player::new(Card, place);
                let mut pulses = [Pulse::low(0); 64];
                let filled = pin!(player.fill(&mut pulses));
                black_box(filled.poll(&mut Context::from_waker(Waker::noop()))).is_ready();
            }
            Signal::BinRaw => {}
        }
    }

    let (mut settings, mut reader) = (Settings::<32, 8>::new(), SettingsReader::default());
    let (mut last, mut last_reader) = (LastSettings::default(), LastSettingsReader::default());
    read(file, |part| {
        black_box(reader.read(part, &mut settings)).ok();
        black_box(last_reader.read(part, &mut last)).ok();
    });
    black_box((settings.default_frequency(), settings.frequencies().count(), settings.hopping().count()));
    settings.presets().for_each(|preset| {
        black_box(preset);
    });
    write(last.lines());
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

// SAFETY: this program has no other function with that name, and nothing calls this one.
#[unsafe(no_mangle)]
extern "C" fn _start() -> ! {
    let mut bin_raw = BinRaw::EMPTY;
    let mut history = History::new(WhenFull::Stop);
    listen(black_box(&[]), black_box(&mut [Pulse::low(0); 8]), &mut bin_raw, &mut history);
    files(black_box(b"Filetype: "), &mut bin_raw);
    loop {}
}
