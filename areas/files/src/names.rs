// SPDX-License-Identifier: GPL-3.0-only

//! What a name says: its place in a list, what kind of file it is, and whether it is what somebody looks for.

use core::cmp::Ordering;
use core::iter::Peekable;
use core::str::Chars;

use oxiflipper_design::{Icon, Line, Text};
use oxiflipper_storage::Stamp;
use oxiflipper_ui::{Both, Kinds, Language, settings::Order};

/// The end of a name that says what kind of file it is, with its dot. ".draft" is a hidden file and no ending.
pub fn ending(name: &str) -> &str {
    match name.rfind('.') {
        Some(at) if at > 0 && at + 1 < name.len() => &name[at..],
        _ => "",
    }
}

pub fn ends_with(name: &str, end: &str) -> bool {
    let (name, end) = (name.as_bytes(), end.as_bytes());
    name.len().checked_sub(end.len()).is_some_and(|at| name[at..].eq_ignore_ascii_case(end))
}

/// Whether a path is this one, or of something in it.
pub fn is_in(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// A folder as a person says it: without the name that the whole card has. Empty for the card itself.
pub fn on_card(folder: &str) -> &str {
    folder.strip_prefix("/ext").map_or(folder, |rest| rest.trim_start_matches('/'))
}

/// The disk image that a path goes to, or into, and the rest of the path. There is none in another one.
pub fn split_image(path: &str) -> Option<(&str, &str)> {
    let mut at = 0;
    path.split('/').find_map(|part| {
        at += part.len() + 1;
        (part.len() > IMAGE.len() && ends_with(part, IMAGE)).then(|| path.split_at(at - 1))
    })
}

/// The end of the name of a disk image.
pub const IMAGE: &str = ".img";

/// The disk image that something is in.
pub fn image_of(path: &str) -> Option<&str> {
    split_image(path).filter(|(_, rest)| rest.len() > 1).map(|(image, _)| image)
}

/// Whether it is a disk image that can be opened.
pub fn is_image(path: &str) -> bool {
    split_image(path).is_some_and(|(_, rest)| rest.is_empty())
}

/// Whether it is the file of a mod where the device looks for them, so that it may have files of its own.
pub fn is_mod(path: &str) -> bool {
    is_in(path, "/ext/apps") && ends_with(path, ".oxi") && image_of(path).is_none()
}

/// Which of two names comes first. Upper and lower case are the same, and a number counts as a number: "gate 2" is before
/// "gate 10".
pub fn before(one: (&str, bool), other: (&str, bool), order: Order) -> Ordering {
    let by_kind = if order == Order::FoldersFirst { other.1.cmp(&one.1) } else { Ordering::Equal };
    // Two that differ only in that still have an order, so that no place in the list is the place of both.
    by_kind.then_with(|| by_name(one.0, other.0)).then_with(|| one.0.cmp(other.0))
}

fn by_name(one: &str, other: &str) -> Ordering {
    let (mut one, mut other) = (one.chars().peekable(), other.chars().peekable());
    loop {
        let (Some(a), Some(b)) = (one.peek().copied(), other.peek().copied()) else {
            return one.peek().is_some().cmp(&other.peek().is_some());
        };
        let order = if a.is_ascii_digit() && b.is_ascii_digit() {
            number(&mut one).cmp(&number(&mut other))
        } else {
            one.next();
            other.next();
            a.to_lowercase().cmp(b.to_lowercase())
        };
        if order.is_ne() {
            return order;
        }
    }
}

/// How long a number is without its zeros, and its first digits, which is all that it takes to compare two.
fn number(digits: &mut Peekable<Chars<'_>>) -> (usize, u128) {
    let (mut length, mut value) = (0, 0);
    while let Some(digit) = digits.next_if(char::is_ascii_digit).and_then(|digit| digit.to_digit(10)) {
        if length > 0 || digit > 0 {
            length += 1;
        }
        if length <= 38 {
            value = value * 10 + u128::from(digit);
        }
    }
    (length, value)
}

/// Whether a part of the name is what somebody typed. Accents and case do not count.
pub fn has(name: &str, part: &str) -> bool {
    let plain = |text| str::chars(text).flat_map(char::to_lowercase).map(without_accent);
    name.char_indices().any(|(at, _)| {
        let mut rest = plain(&name[at..]);
        plain(part).all(|letter| rest.next() == Some(letter))
    })
}

fn without_accent(letter: char) -> char {
    match letter {
        'à'..='å' => 'a',
        'ç' => 'c',
        'è'..='ë' => 'e',
        'ì'..='ï' => 'i',
        'ñ' => 'n',
        'ò'..='ö' => 'o',
        'ù'..='ü' => 'u',
        'ý' | 'ÿ' => 'y',
        _ => letter,
    }
}

/// What a file is, by its name and by the folder that it is in.
#[derive(Clone, Copy)]
pub struct Kind {
    pub words: Both,
    pub icon: Icon,
    /// The mod that opens it, for a kind that only a mod is for.
    pub of_mod: Option<&'static str>,
}

const fn kind(words: Both, icon: Icon) -> Kind {
    Kind { words, icon, of_mod: None }
}

pub fn kind_of(path: &str) -> Option<Kind> {
    let of_mod = |words, icon, name| Kind { of_mod: Some(name), ..kind(words, icon) };
    let is_in = |folder: &str| path.strip_prefix("/ext/").is_some_and(|path| path.starts_with(folder));
    let kinds = [
        (".sub", kind(Both("Radio signal", "Sinal de rádio"), Icon::Radio)),
        (".nfc", kind(Both("NFC card", "Cartão NFC"), Icon::Card)),
        (".shd", kind(Both("Changes of a card", "Mudanças de cartão"), Icon::Card)),
        (".rfid", kind(Both("125 kHz badge", "Crachá 125 kHz"), Icon::Badge)),
        (".ibtn", kind(Both("Contact key", "Chave de contato"), Icon::Contact)),
        (".picopass", of_mod(Both("PicoPass badge", "Crachá PicoPass"), Icon::Badge, "PicoPass")),
        (".mag", of_mod(Both("Magnetic stripe", "Tarja magnética"), Icon::Badge, "Magspoof")),
        (".ir", kind(Both("Infrared remote", "Controle remoto"), Icon::Remote)),
        (".xr", of_mod(Both("Infrared remote", "Controle remoto"), Icon::Remote, "XRemote")),
        (".wav", of_mod(Both("Sound", "Som"), Icon::Sound, "WAV Player")),
        (".fuf", kind(Both("Firmware", "Firmware"), Icon::Update)),
        (".oxi", kind(Both("Mod", "Mod"), Icon::App)),
        (".fap", kind(Both("Mod of others", "Mod de outros"), Icon::Mod)),
        (IMAGE, kind(Both("Disk image", "Imagem de disco"), Icon::Disk)),
        (".js", kind(Both("Script", "Script"), Icon::Program)),
        (".tar", kind(Both("Archive", "Pacote"), Icon::File)),
        (".gz", kind(Both("Archive", "Pacote"), Icon::File)),
        (".tgz", kind(Both("Archive", "Pacote"), Icon::File)),
        (".ths", kind(Both("Archive", "Pacote"), Icon::File)),
        (".bmp", kind(Both("Picture", "Imagem"), Icon::File)),
        (".png", kind(Both("Picture", "Imagem"), Icon::File)),
    ];
    if is_in("u2f/") {
        return Some(kind(Both("Login key", "Chave de login"), Icon::Key));
    }
    if is_in("badusb/") && ends_with(path, ".txt") {
        return Some(kind(Both("Typed script", "Script de teclado"), Icon::Keyboard));
    }
    if is_in("infrared/remote/") && ends_with(path, ".txt") {
        return Some(of_mod(Both("Map of a remote", "Mapa de controle"), Icon::Remote, "IR Remote"));
    }
    if is_in("subghz/remote/") && ends_with(path, ".txt") {
        return Some(of_mod(Both("Map of a remote", "Mapa de controle"), Icon::Remote, "Sub-GHz Remote"));
    }
    if is_in("subghz/playlist/") && ends_with(path, ".txt") {
        return Some(of_mod(Both("Playlist", "Sequência"), Icon::Radio, "Sub-GHz Playlist"));
    }
    if ends_with(path, ".txt") {
        return Some(kind(Both("Text", "Texto"), Icon::Read));
    }
    kinds.into_iter().find(|(end, _)| ends_with(path, end)).map(|(_, kind)| kind)
}

/// The ends of the names of all files of the same thing: see [`Thing`](oxiflipper_ui::Thing).
pub fn parts_of(path: &str) -> Kinds {
    const CARD: &[&str] = &[".nfc", ".shd"];
    const BADGE: &[&str] = &[".rfid", ".shd"];
    const RECORDING: &[&str] = &[".ask.raw", ".psk.raw"];
    const LOGIN: &[&str] = &["key.u2f", "cnt.u2f"];
    Kinds::of(if ends_with(path, ".nfc") {
        CARD
    } else if ends_with(path, ".rfid") {
        BADGE
    } else if RECORDING.iter().any(|end| ends_with(path, end)) {
        RECORDING
    } else if is_login(path) {
        LOGIN
    } else {
        &[]
    })
}

/// Whether it is the key that sites know this device by, or its counter.
pub fn is_login(path: &str) -> bool {
    ["/ext/u2f/key.u2f", "/ext/u2f/cnt.u2f"].iter().any(|file| path.eq_ignore_ascii_case(file))
}

/// "12.4 KB". With a comma in Portuguese.
pub fn size(bytes: u64, language: Language) -> Text<16> {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return Text::from_format(format_args!("{bytes} B"));
    }
    // In tenths of the unit.
    let (mut tenths, mut unit) = (bytes.saturating_mul(10) / 1024, 0);
    while tenths >= 10_240 && unit + 1 < UNITS.len() {
        (tenths, unit) = (tenths / 1024, unit + 1);
    }
    let (whole, tenth, unit) = (tenths / 10, tenths % 10, UNITS[unit]);
    if whole >= 100 || tenth == 0 {
        return Text::from_format(format_args!("{whole} {unit}"));
    }
    let point = if language == Language::Portuguese { ',' } else { '.' };
    Text::from_format(format_args!("{whole}{point}{tenth} {unit}"))
}

/// "12,712", and "12.712" in Portuguese.
pub fn grouped(number: u64, language: Language) -> Text<32> {
    let mark = if language == Language::Portuguese { '.' } else { ',' };
    let digits = Text::<20>::from_format(format_args!("{number}"));
    let count = digits.count();
    let mut text = Text::default();
    for (at, digit) in digits.as_str().chars().enumerate() {
        if at > 0 && (count - at).is_multiple_of(3) {
            text.push(mark);
        }
        text.push(digit);
    }
    text
}

/// "25 Dec 2026, 14:30".
pub fn moment(Stamp { year, month, day, hour, minute, .. }: Stamp, language: Language) -> Line {
    const MONTHS: [Both; 12] = [
        Both("Jan", "jan"),
        Both("Feb", "fev"),
        Both("Mar", "mar"),
        Both("Apr", "abr"),
        Both("May", "mai"),
        Both("Jun", "jun"),
        Both("Jul", "jul"),
        Both("Aug", "ago"),
        Both("Sep", "set"),
        Both("Oct", "out"),
        Both("Nov", "nov"),
        Both("Dec", "dez"),
    ];
    let month = MONTHS.get(usize::from(month).saturating_sub(1)).map_or("?", |month| month.of(language));
    Line::from_format(format_args!("{day} {month} {year}, {hour:02}:{minute:02}"))
}

#[cfg(test)]
mod tests {
    use std::borrow::ToOwned as _;

    use super::*;

    #[test]
    fn a_list_is_in_the_order_that_a_person_counts_in() {
        let order = |names: &[&str]| {
            names.windows(2).all(|two| before((two[0], false), (two[1], false), Order::ByName).is_lt())
        };
        assert!(order(&["Ar", "casa", "Gate", "gate 2.sub", "Gate 10.sub", "gate 010.sub.txt", "Zoo", "área"]));
        assert!(before(("z", true), ("a", false), Order::FoldersFirst).is_lt());
        assert!(before(("z", true), ("a", false), Order::ByName).is_gt());
    }

    #[test]
    fn a_name_is_found_without_its_accents() {
        assert!(has("Portão da garagem.sub", "PORTAO"));
        assert!(has("Portao.sub", "ão.s"));
        assert!(!has("Portão.sub", "portas"));
    }

    #[test]
    fn a_size_says_no_more_than_it_has_to() {
        let sizes = [0, 1023, 1024, 12_712, 1_048_575, 40 << 20, u64::from(u32::MAX) + 1];
        let words = sizes.map(|bytes| size(bytes, Language::English).as_str().to_owned());
        assert_eq!(words, ["0 B", "1023 B", "1 KB", "12.4 KB", "1023 KB", "40 MB", "4 GB"]);
        assert_eq!(grouped(1_212_712, Language::Portuguese).as_str(), "1.212.712");
    }
}
