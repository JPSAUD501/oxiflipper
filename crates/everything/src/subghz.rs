// SPDX-License-Identifier: GPL-3.0-only

use core::hint::black_box;
use core::ops::Deref;

use oxiflipper_files::{Error, Part};
use oxiflipper_signal::{Decoder as _, Encoder as _, Source as _};
use oxiflipper_subghz::{
    BinRaw, BinRawFinder, BinRawSender, Cipher, Code, Debounce, Fact, Gate, Hidden, History, Hopper, LastSettings,
    LastSettingsReader, MakerKey, Name, New, Owner, Player, Preset, Press, Protocol, Radio, RawReader, Receiver,
    Recorder, Recording, Registers, Search, Secret, SecretReader, Secrets, Selection, Sender, Settings, SettingsReader,
    Strength, SubReader, Switches, Text, is_frequency,
};

type Known = Settings<64, 16>;
type Codes = History<u32, 50>;

pub fn call() {
    keep![
        Receiver::new,
        Receiver::select,
        Receiver::feed,
        Receiver::silence,
        Receiver::reset,
        Debounce::feed,
        Debounce::silence
    ];
    keep![Sender::new, Sender::next, Sender::again];
    keep![Code::new, Code::with, Code::with_key, Code::protocol, Code::bits, Code::key, Code::extra, Code::reversed];
    keep![Code::maker, Code::is_same, code_lines, facts, Code::remote, Code::with_remote, Code::button, Code::press];
    keep![Press::of, New::code, Name::new, Name::as_str, Switches::two, Switches::position];
    keep![SubReader::new, SubReader::read, SubReader::finish, saved_lines, recording_lines, Code::update];
    keep![RawReader::at, RawReader::next, RawReader::finish, Recorder::default, Recorder::feed, Recorder::pause];
    keep![Recorder::finish, Recorder::count, Player::<Card>::new, Player::<Card>::recording, Text::deref, play];
    keep![BinRaw::pulse, BinRaw::bits, bin_raw_lines, blocks, BinRaw::play, BinRawSender::next, BinRawSender::again];
    keep![BinRawFinder::new, BinRawFinder::feed, BinRawFinder::reset, BinRawFinder::hear];
    keep![Known::new, Known::default, frequencies, hopping, presets, Known::default_frequency, SettingsReader::default];
    keep![SettingsReader::read::<64, 16>, SettingsReader::missing, is_frequency];
    keep![Codes::new, Codes::add, items, Codes::count, Codes::get, Codes::remove, Codes::clear, Codes::remove_repeats];
    keep![LastSettings::default, last_lines, LastSettingsReader::default, LastSettingsReader::read];
    keep![LastSettingsReader::missing, Hidden::has, Hidden::set, Hidden::selection];
    keep![SecretReader::default, read_secrets, SecretReader::missing];
    keep![Owner::of, Owner::name, Search::new, Search::is_over, Search::offer, Search::finish];
    keep![Preset::name, Preset::named, Preset::registers, Registers::new, Registers::bytes, pairs, Registers::power];
    keep![Protocol::name, Protocol::named, Protocol::is_rolling, Protocol::group, Protocol::can_be_saved];
    keep![Protocol::can_be_sent, Protocol::needs, Selection::with, Selection::without, Selection::has];
    keep![Gate::new, Gate::is_open, Hopper::new, Hopper::next, Strength::clone];
    black_box(MakerKey::clone as *const ());
}

fn code_lines(code: &Code) {
    crate::iterator(code.lines());
}

fn facts(code: &Code, secret: &Secret, tell: &mut dyn FnMut(Fact)) {
    code.facts(secret, tell);
}

fn saved_lines(saved: &Radio) {
    crate::iterator(saved.lines());
}

fn recording_lines(saved: &Radio) {
    crate::iterator(saved.recording_lines());
}

fn bin_raw_lines(found: &BinRaw) {
    crate::iterator(found.lines());
}

fn blocks(found: &BinRaw) {
    crate::iterator(found.blocks());
}

fn frequencies(settings: &Known) {
    crate::iterator(settings.frequencies());
}

fn hopping(settings: &Known) {
    crate::iterator(settings.hopping());
}

fn presets(settings: &Known) {
    crate::iterator(settings.presets());
}

fn items(history: &Codes) {
    crate::iterator(history.items());
}

fn last_lines(settings: &LastSettings) {
    crate::iterator(settings.lines());
}

fn pairs(registers: &Registers) {
    crate::iterator(registers.pairs());
}

fn read_secrets(reader: &mut SecretReader, part: &Part<'_>, chip: &mut Chip) -> Result<Option<Secrets>, Error> {
    reader.read(part, chip)
}

fn play(player: &mut Player<Card>, pulses: &mut [oxiflipper_signal::Pulse]) {
    crate::future(player.fill(pulses));
}

/// AES is a peripheral.
struct Chip;

impl Cipher for Chip {
    fn decrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        black_box(block)
    }
}

struct Card;

impl Recording for Card {
    type Error = Error;

    async fn read(&mut self, out: &mut [u8]) -> Result<usize, Error> {
        crate::wait(out).await;
        crate::wait(Ok(1)).await
    }
}
