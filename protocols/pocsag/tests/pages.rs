// SPDX-License-Identifier: GPL-3.0-only

//! Pages against what was sent, and against what the app of Momentum heard and wrote.

use oxiflipper_files::{Error, Fault, Line, Writer, parts};
use oxiflipper_golden::{Case, Golden, unquote};
use oxiflipper_pocsag::{
    Added, Alphabet, Call, FREQUENCY, Function, Heard, History, PRESET, Page, PageFile, PageReader, Receiver, Saved,
    Speed,
};
use oxiflipper_signal::{Decoder, Level, Pulse};
use oxiflipper_subghz::{Debounce, Preset, Settings};

fn golden() -> Golden {
    oxiflipper_golden::open("apps/pocsag")
}

/// Every signal, without the case that is about the app itself.
fn signals(golden: &Golden) -> impl Iterator<Item = &Case> {
    golden.cases().iter().filter(|case| case.find("pulses").is_some())
}

fn hear(pulses: &[i32]) -> Vec<Heard> {
    let mut receiver = Receiver::new();
    let mut debounce = Debounce::default();
    let mut heard = Vec::new();
    for signed in pulses {
        let level = if *signed > 0 { Level::High } else { Level::Low };
        let pulse = debounce.feed(Pulse::new(level, signed.unsigned_abs()));
        heard.extend(pulse.and_then(|pulse| receiver.feed(pulse)));
    }
    heard.extend(debounce.silence().and_then(|pulse| receiver.feed(pulse)));
    heard.extend(receiver.silence());
    heard
}

fn text(page: &Page<'_>) -> Vec<u8> {
    page.call.function.alphabet().map_or(Vec::new(), |alphabet| {
        page.text(alphabet).map(|letter| u8::try_from(letter).expect("it is ASCII")).collect()
    })
}

/// As the golden file has it: the speed, the address, the function and the text.
fn told(line: &str) -> (Call, Vec<u8>) {
    let words: Vec<&str> = line.splitn(4, ' ').collect();
    let number = |at: usize| words[at].parse::<u32>().expect("it is a number");
    let speed = Speed::ALL.into_iter().find(|speed| speed.bits_per_second() == number(0)).expect("it is known");
    let function = Function::ALL[number(2) as usize];
    (Call { speed, address: number(1), function, is_cut: false }, unquote(words[3]))
}

fn write<'a>(lines: impl IntoIterator<Item = Line<'a>>) -> Vec<u8> {
    let mut writer = Writer::new(lines);
    let mut text = Vec::new();
    let mut piece = [0; 64];
    loop {
        match writer.fill(&mut piece) {
            0 => return text,
            length => text.extend(&piece[..length]),
        }
    }
}

fn open(file: &[u8]) -> Result<Saved, Error> {
    let mut reader = PageReader::new();
    parts(file, |part| reader.read(&part))?;
    reader.finish()
}

fn fm95() -> Preset {
    let settings: Settings = Settings::new();
    settings.presets().find(|(name, _)| *name == PRESET).expect("it is there").1
}

#[test]
fn every_page_is_heard_as_it_was_sent() {
    for case in signals(&golden()) {
        let heard: Vec<_> = hear(&case.pulses("pulses"))
            .iter()
            .map(|heard| (Call { is_cut: false, ..heard.page().call }, text(&heard.page())))
            .collect();
        assert_eq!(heard, case.all("sent").map(told).collect::<Vec<_>>(), "{}", case.name());
    }
}

#[test]
fn a_page_that_the_app_hears_is_the_same_here_and_so_is_its_file() {
    for case in signals(&golden()).filter(|case| case.find("differs").is_none()) {
        let [heard] = &hear(&case.pulses("pulses"))[..] else { panic!("{} is one page", case.name()) };
        let page = heard.page();
        let (call, theirs) = told(case.get("heard"));
        assert_eq!((page.call, [&text(&page)[..], b" "].concat()), (call, theirs), "{}", case.name());

        let file = case.quoted("file");
        let preset = fm95();
        let ours = write(PageFile::new(page, FREQUENCY, &preset).lines());
        if text(&page).iter().any(|letter| matches!(letter, b'\n' | b'\r')) {
            // There the app writes a line of the sender into its file.
            assert_eq!(ours.iter().filter(|byte| **byte == b'\n').count(), 12, "{}", case.name());
        } else {
            assert_eq!(String::from_utf8(ours), String::from_utf8(file.clone()), "{}", case.name());
        }
        let saved = open(&file).unwrap_or_else(|error| panic!("{}: {error:?}", case.name()));
        assert_eq!((saved.frequency, saved.preset), (Some(FREQUENCY), Some(preset)), "{}", case.name());
        assert_eq!((saved.page.page().call, text(&saved.page.page())), (call, text(&page)), "{}", case.name());
    }
}

/// The decoder that Momentum has in its firmware (`subghz/pages`) writes the same fields, and reads ours.
#[test]
fn a_file_of_the_firmware_opens_here_and_ours_there() {
    let firmware = oxiflipper_golden::open("subghz/pages");
    let app = golden();
    for case in firmware.cases().iter().filter(|case| case.find("saved").is_some()) {
        let signal = signals(&app).find(|signal| signal.name() == case.name()).expect("it is the same signal");
        let [heard] = &hear(&signal.pulses("pulses"))[..] else { panic!("{} is one page", case.name()) };
        let radio = b"Filetype: Flipper SubGhz Key File\nVersion: 1\nFrequency: 439987500\n\
            Preset: FuriHalSubGhzPresetOok650Async\n";
        let theirs = open(&[radio, &case.quoted("file")[..]].concat()).expect("it is a good file");
        assert_eq!(theirs.page.page().call, heard.page().call, "{}", case.name());
        assert_eq!(text(&theirs.page.page()), text(&heard.page()), "{}", case.name());

        // Momentum opened the file of the app, and wrote what it had read of it. Where a sender put the end of a line
        // into that file, ours has a space.
        if !text(&heard.page()).contains(&b'\n') {
            let ours = write(PageFile::new(heard.page(), FREQUENCY, &fm95()).lines());
            assert!(ours.ends_with(&case.quoted("saved")), "{}", case.name());
        }
    }
}

/// An older decoder of upstream did not say the speed, and the app keeps no registers until the
/// person chose a preset.
#[test]
fn an_older_file_and_one_of_upstream_are_opened() {
    let end = "Protocol: POCSAG\nRic: \x1B#RIC: 1234567\x1B# | \x1B#Num:\x1B# \nMessage: 12345 \nMsgLen: 6\n\
        Msg: 31 32 33 34 35 20\n";
    let saved = open(
        format!(
            "Filetype: Flipper SubGhz Key File\nVersion: 1\nFrequency: 439987500\n\
             Preset: FuriHalSubGhzPresetCustom\nCustom_preset_module: CC1101\nCustom_preset_data: \n{end}"
        )
        .as_bytes(),
    )
    .expect("it is a good file");
    let call = Call { speed: Speed::Baud1200, address: 1_234_567, function: Function::A, is_cut: false };
    assert_eq!(saved, Saved { frequency: Some(FREQUENCY), preset: None, page: page(call, "12345") });

    let short = format!("Filetype: Flipper POCSAG Pager Key File\nVersion: 1\n{}", end.replace(" 35 20", ""));
    assert_eq!(open(short.as_bytes()).map_err(|error| error.fault), Err(Fault::TooFew));
}

#[test]
fn a_new_app_listens_as_that_of_momentum() {
    let golden = golden();
    let case = golden.cases().iter().find(|case| case.name() == "a new app").expect("it is recorded");
    assert_eq!((case.get("frequency"), case.get("preset")), (FREQUENCY.to_string().as_str(), PRESET));
    assert_eq!(fm95().registers().bytes(), case.hex("registers"));
}

fn page(call: Call, text: &str) -> Heard {
    Heard::new(call, text.as_bytes()).expect("it is a page")
}

/// The pulses of these words, which are ones and zeros. There is no other source for what is lost in the air.
fn pulses(words: &[u32]) -> Vec<i32> {
    let start = [0xAAAA_AAAA, 0x7CD2_15D8];
    let bits = start.iter().chain(words).flat_map(|word| (0..32).rev().map(move |bit| word >> bit & 1 == 1));
    let mut pulses: Vec<i32> = Vec::new();
    for bit in bits {
        let length: i32 = if bit { -833 } else { 833 };
        match pulses.last_mut() {
            Some(last) if last.signum() == length.signum() => *last += length,
            _ => pulses.push(length),
        }
    }
    pulses
}

#[test]
fn what_is_missing_or_damaged_is_said() {
    let golden = golden();
    let case = golden.cases().iter().find(|case| case.name() == "no idle word at the end").expect("it is recorded");
    let [cut] = &hear(&case.pulses("pulses"))[..] else { panic!("it is one page") };
    assert!(cut.page().call.is_cut);

    // The pager 8, ten digits of which the last five are damaged, and the word for nothing to say.
    let address = 0x0000_3B49;
    let [heard] = &hear(&pulses(&[address, 0xFFFF_FFFF, 0xFFFF_FFFF ^ 0x0070_0000, 0x7A89_C197]))[..] else {
        panic!("it is one page")
    };
    assert_eq!((heard.page().damaged(), heard.page().call.is_cut), (1, false));
    assert_eq!(heard.page().text(Alphabet::Digits).count(), 10);
}

#[test]
fn the_same_page_again_is_kept_once() {
    let call = Call { speed: Speed::Baud1200, address: 8, function: Function::D, is_cut: false };
    let (first, second) = (page(call, "Fire in block 4"), page(call, "It is out"));
    let mut history = History::<u32, 3, 12>::new();
    assert_eq!(history.add(first.page(), FREQUENCY, u32::MAX), Added::New);
    assert_eq!(history.add(first.page(), FREQUENCY, 498), Added::Held);
    assert_eq!(history.add(first.page(), FREQUENCY, 998), Added::New);
    // There is a place for it, and no room.
    assert_eq!(history.add(second.page(), FREQUENCY, 999), Added::Full);
    history.clear();
    assert_eq!(history.add(second.page(), FREQUENCY, 1000), Added::New);
    assert_eq!(history.add(first.page(), FREQUENCY, 1001), Added::New);
    let texts: Vec<_> = history.pages().map(|(page, _)| text(&page)).collect();
    assert_eq!(texts, [b"It is out".to_vec(), b"Fire in block 4".to_vec()]);
}
