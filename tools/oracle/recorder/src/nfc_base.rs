// SPDX-License-Identifier: GPL-3.0-only

//! What every family of NFC cards stands on: how a card of ISO14443 is chosen, how it takes messages, and the start of a
//! file.

use oxiflipper_golden::{Case, quote};
use oxiflipper_oracle::Oracle;
use serde::Deserialize;

use crate::{Book, bytes};

#[derive(Deserialize)]
struct Conversation {
    talk: Vec<String>,
    #[serde(default)]
    uid: Option<String>,
    #[serde(default)]
    atqa: String,
    #[serde(default)]
    sak: String,
}

#[derive(Deserialize)]
struct Card {
    protocol: Option<String>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    saved: String,
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let cases = readers(oracle);
    book.write("nfc-base/readers", cases);
    let cases = cards(oracle);
    book.write("nfc-base/cards", cases);
    let cases = files(oracle);
    book.write("nfc-base/files", cases);
}

/// The answers that choose a card with 4 bytes, and one that takes messages of any length.
const FOUR: &str = "0400 DEADBEEF22 +08";
const BLOCKS: &str = "4403 88041122BF +04 334455C2E0 +20";
/// Frames of 256 bytes, 2 to the power of 8 times 302 microseconds to answer, nothing about numbers and addresses.
const ATS: &str = "+0578807100";
const CARD_B: &str = "+501122334401020304008171 +00";

fn readers(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    let mut ask = |name: &str, kind: &str, what: &str, answers: &str| {
        let Ok(heard) = oracle.ask::<Conversation>(&format!("nfc-base ask {kind} {what} {answers}")) else { return };
        let mut case = Case::new(name);
        case.add("type", kind);
        case.add("asked", what);
        add_talk(&mut case, &heard);
        cases.push(case);
    };

    ask("4 bytes", "a", "choose", FOUR);
    ask("7 bytes", "a", "choose", "4400 88041122BF +04 334455C2E0 +00");
    ask("10 bytes", "a", "choose", "8400 880401028F +04 880304058A +04 0607080900 +00");
    ask("nobody there", "a", "choose", "-");
    ask("half an ATQA", "a", "choose", "04");
    ask("a broken ATQA", "a", "choose", "!");
    ask("silent after the ATQA", "a", "choose", "0400 -");
    ask("a number without its check", "a", "choose", "0400 DEADBEEF");
    ask("a number with a wrong check", "a", "choose", "0400 DEADBEEF23 +08");
    ask("a SAK that does not come", "a", "choose", "0400 DEADBEEF22 -");
    ask("a SAK with a wrong checksum", "a", "choose", "0400 DEADBEEF22 08B6DE");
    ask("a SAK of two bytes", "a", "choose", "0400 DEADBEEF22 +0800");

    let mut talk = |name: &str, what: &str, answers: &str| {
        ask(name, "a", &format!("choose,ats,{what}"), &format!("{BLOCKS} {ATS} {answers}"));
    };
    talk("a command", "send=00A4", "+029000");
    talk("three commands", "send=00A4,send=01,send=02", "+029000 +039100 +029200");
    talk("a card that needs time", "send=00A4", "+F203 +F201 +029000");
    talk("a card that needs 59 times as long", "send=00A4", "+F23B +029000");
    talk("a card that needs 60 times as long", "send=00A4", "+F23C +029000");
    talk("a card that needs no time", "send=00A4", "+F200 +029000");
    talk("an answer in two parts", "send=00A4,send=01", "+120102 +0304 +029000");
    talk("a block that is not the next one", "send=00A4", "+039000");
    talk("a broken answer", "send=00A4", "!");
    talk("no answer", "send=00A4", "-");
    talk("an answer with a wrong checksum", "send=00A4", "0290000000");
    talk("a card that asks for a block again", "send=00A4", "+B2 +029000");
    talk("a card that asks for time, to the other command", "wait=00A4", "+F203 +029000");
    talk("a card that is asked if it is there", "send=00A4,presence", "+029000 +A2");
    talk("a goodbye", "deselect", "+C2");
    talk("an answer of 253 bytes", "send=00A4", &format!("+02{}", "5A".repeat(253)));

    // Its frames have 16 bytes, so 13 of a command fit into one.
    let what = "choose,ats,more=00D60000100001020304050607,send=08090A0B0C0D0E0F10";
    ask("a command in two parts", "a", what, &format!("{BLOCKS} +0570807100 +A2 +039000"));

    let mut introduce = |name: &str, ats: &str| {
        ask(name, "a", "choose,ats,send=00A4", &format!("{BLOCKS} {ats} +029000"));
    };
    introduce("a card that says nothing about itself", "+01");
    introduce("a card that only says how long a frame is", "+0205");
    introduce("a card without waiting times", "+04588000");
    introduce("a card with 15 as its waiting time", "+0468F000");
    introduce("a card that wants to be left alone", "+04687800");
    introduce("a card with the longest waiting time", "+0468E000");
    introduce("a card with a number and history", "+0A7577810280C1052F2F");
    introduce("an ATS that is too short", "+0578");
    introduce("an ATS with a wrong length", "+0678807100");
    introduce("an ATS that does not come", "-");

    ask("type B", "b", "choose", CARD_B);
    ask("type B, nobody there", "b", "choose", "-");
    ask("type B, broken", "b", "choose", "!");
    ask("type B with 13 bytes", "b", "choose", "+50112233440102030400817100 +00");
    ask("type B that is not chosen", "b", "choose", "+501122334401020304008171 -");
    ask("type B that takes another number", "b", "choose", "+501122334401020304008171 +01");
    ask("type B that says how long a chain can be", "b", "choose", "+501122334401020304008171 +30");
    ask("type B, two commands", "b", "choose,send=00A4,send=01", &format!("{CARD_B} +029000 +039100"));
    ask("type B that needs time", "b", "choose,send=00A4", &format!("{CARD_B} +F201 +029000"));
    ask("type B, a goodbye", "b", "choose,halt", &format!("{CARD_B} +00"));
    cases
}

const START: &str = "Filetype: Flipper NFC device\nVersion: 4\nDevice type: ";
const NUMBER: &str = "ISO14443-3A\nUID: DE AD BE EF\nATQA: 00 04\nSAK: 08\n";
/// It takes numbers, as TC(1) says.
const NUMBERED: &str = "ISO14443-4A\nUID: 04 11 22 33 44 55 80\nATQA: 03 44\nSAK: 20\nT0: 75\nTA(1): 77\nTB(1): \
                        81\nTC(1): 02\nT1...Tk: 80\n";
/// The same one, which takes addresses too.
const ADDRESSED: &str = "ISO14443-4A\nUID: 04 11 22 33 44 55 80\nATQA: 03 44\nSAK: 20\nT0: 45\nTC(1): 03\n";
const SIMPLE: &str = "ISO14443-4A\nUID: 04 11 22 33 44 55 80\nATQA: 03 44\nSAK: 20\nT0: 78\nTA(1): 80\nTB(1): \
                      71\nTC(1): 00\n";
const SILENT: &str = "ISO14443-4A\nUID: 04 11 22 33 44 55 80\nATQA: 03 44\nSAK: 20\n";

/// The card that answers each command with the command and 90 00.
fn cards(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    let mut be = |name: &str, card: &str, frames: &str| {
        let file = format!("{START}{card}");
        let question = format!("nfc-base card {} {frames}", quote(file.as_bytes()));
        let Ok(heard) = oracle.ask::<Conversation>(&question) else { return };
        let mut case = Case::new(name);
        case.add("file", quote(file.as_bytes()));
        case.add("uid", heard.uid.as_deref().unwrap_or_default());
        case.add("atqa", &heard.atqa);
        case.add("sak", &heard.sak);
        add_talk(&mut case, &heard);
        cases.push(case);
    };

    be("a number", NUMBER, "+30 +6000 +E080");
    be("a number that is sent to sleep", NUMBER, "+5000 +30");
    be("a goodbye with a wrong checksum", NUMBER, "50000000 +5000");
    be("commands", SIMPLE, "+E080 +0200A4 +0301 +0202");
    be("commands without an introduction", SIMPLE, "+0200A4");
    be("two introductions", SIMPLE, "+E080 +E080 +0200A4");
    be("a card without an ATS", SILENT, "+E080 +0200A4");
    be("a goodbye", SIMPLE, "+E080 +0200A4 +C2");
    be("sleep in the middle", SIMPLE, "+E080 +0200A4 +5000");
    be("numbers", NUMBERED, "+E081 +0A0100A4 +0B0101 +0A0202 +0203 +CA01");
    be("number 0", NUMBERED, "+E080 +0200A4 +0B0001");
    be("a card without numbers", SIMPLE, "+E081 +0200A4 +0B0101");
    be("the usual bit rate", NUMBERED, "+E080 +D01100 +0200A4");
    be("a faster bit rate", NUMBERED, "+E080 +D01105");
    be("a bit rate for another card", NUMBERED, "+E080 +D11100 +0200A4");
    be("a bit rate for a card without numbers", SIMPLE, "+E081 +D11100 +0200A4");
    be("a bit rate too late", NUMBERED, "+E080 +0200A4 +D01100");
    be("a question if it is there", SIMPLE, "+E080 +0200A4 +B3 +B3");
    be("an answer that was lost", SIMPLE, "+E080 +0200A4 +B2");
    be("a command in two parts", SIMPLE, "+E080 +1200A4 +030400");
    be("a wrong checksum", SIMPLE, "+E080 0200A40000 +0200A4");
    be("an address", SIMPLE, "+E080 +060000A4");
    be("an address that the card takes", ADDRESSED, "+E080 +062100A4 +0301 +E080");
    be("a number and an address", ADDRESSED, "+E081 +0E012100A4 +0F013201 +0A0102");
    be("nothing to say again", SIMPLE, "+E080 +B3");
    be("a block for another card", NUMBERED, "+E081 +0A0100A4 +B3");
    be("a goodbye and more", SIMPLE, "+E080 +C20102");
    be("what is no block", SIMPLE, "+E080 +E3 +C301");
    cases
}

fn add_talk(case: &mut Case, heard: &Conversation) {
    for line in &heard.talk {
        match line.split_once(' ') {
            Some((who @ ("reader" | "card" | "did"), what)) => case.add(who, what),
            _ => case.add("then", line),
        }
    }
}

/// The names that versions 2 and 3 have for an Ultralight or an NTAG, with how many pages each has.
const OLD_NAMES: [(&str, usize); 12] = [
    ("Mifare Ultralight", 16),
    ("Mifare Ultralight C", 48),
    ("NTAG203", 42),
    ("Mifare Ultralight 11", 20),
    ("Mifare Ultralight 21", 41),
    ("NTAG213", 45),
    ("NTAG215", 135),
    ("NTAG216", 231),
    ("NTAG I2C 1K", 231),
    ("NTAG I2C 2K", 485),
    ("NTAG I2C Plus 1K", 236),
    ("NTAG I2C Plus 2K", 492),
];

/// The names of kinds that versions 2 and 3 have, where `nfc/files` has no file so old, with what comes after the UID.
const OLD_KINDS: [(&str, &str, &str); 4] = [
    (
        "Mifare Plus",
        "04 11 22 33 44 55 80",
        "ATQA: 03 44\nSAK: 20\nT0: 00\nPICC Version: 04 01 01 01 00 18 05 04 01 01 02 01 11 05 04 11 22 33 44 55 80 00 11 \
         22 33 44 01 21\nCard Type: Mifare Plus EV1\nSecurity Level: SL3\nMemory Size: 2K\n",
    ),
    (
        "Mifare DESFire",
        "04 11 22 33 44 55 80",
        "ATQA: 03 44\nSAK: 20\nT0: 00\nPICC Version: 04 01 01 01 00 18 05 04 01 01 02 01 11 05 04 11 22 33 44 55 80 00 11 \
         22 33 44 01 21\nPICC Change Key ID: 00\nPICC Config Changeable: true\nPICC Free Create Delete: false\nPICC Free \
         Directory List: true\nPICC Key Changeable: true\nPICC Flags: 00\nPICC Max Keys: 01\nPICC Key 0 Version: \
         10\nApplication Count: 0\n",
    ),
    (
        "ST25TB",
        "D0 02 11 22 33 44 55 66",
        "ST25TB Type: 512AT\nBlock 0: 00 00 00 00\nBlock 1: 00 00 00 00\nBlock 2: 00 00 00 00\nBlock 3: 00 00 00 00\nBlock \
         4: 00 00 00 00\nBlock 5: 00 00 00 00\nBlock 6: 00 00 00 00\nBlock 7: 00 00 00 00\nBlock 8: 00 00 00 00\nBlock 9: \
         00 00 00 00\nBlock 10: 00 00 00 00\nBlock 11: 00 00 00 00\nBlock 12: 00 00 00 00\nBlock 13: 00 00 00 00\nBlock \
         14: 00 00 00 00\nBlock 15: 00 00 00 00\nSystem OTP Block: FF FF FF FF\n",
    ),
    (
        "EMV",
        "04 11 22 33 44 55 80",
        "ATQA: 03 44\nSAK: 20\nT0: 00\nCardholder name: NOBODY\nApplication name: MADE UP\nApplication label: MADE \
         UP\nPAN length: 8\nPAN: 00 00 00 00 00 00 00 00\nAID length: 7\nAID: A0 00 00 00 03 10 10\nApplication \
         interchange profile: 20 00\nCountry code: 00 76\nCurrency code: 09 86\nExpiration year: 30\nExpiration month: \
         12\nExpiration day: 31\nEffective year: 25\nEffective month: 01\nEffective day: 01\nPIN try counter: 3\n",
    ),
];

fn files(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    let mut whole = Case::new("whole files");
    for card in [NUMBER, SIMPLE] {
        let Ok(card) = oracle.ask::<Card>(&format!("nfc file {}", quote(format!("{START}{card}").as_bytes()))) else {
            continue;
        };
        whole.add("saved", quote(&bytes(&card.saved)));
    }
    cases.push(whole);

    for (name, pages) in OLD_NAMES {
        let mut text = format!(
            "Filetype: Flipper NFC device\nVersion: 3\nDevice type: {name}\nUID: 04 11 22 33 44 55 80\nATQA: 00 \
             44\nSAK: 00\nData format version: 1\nSignature: {}\nMifare version: 00 00 00 00 00 00 00 00\n",
            ["00"; 32].join(" ")
        );
        for counter in 0..3 {
            text.push_str(&format!("Counter {counter}: 0\nTearing {counter}: 00\n"));
        }
        text.push_str(&format!("Pages total: {pages}\nPages read: {pages}\n"));
        (0..pages).for_each(|page| text.push_str(&format!("Page {page}: 00 00 00 00\n")));
        text.push_str("Failed authentication attempts: 0\n");
        let Ok(card) = oracle.ask::<Card>(&format!("nfc file {}", quote(text.as_bytes()))) else { continue };
        let mut case = Case::new(name);
        case.add("protocol", card.protocol.as_deref().unwrap_or("none"));
        case.add("name", &card.name);
        cases.push(case);
    }

    for (name, uid, rest) in OLD_KINDS {
        let text = format!("Filetype: Flipper NFC device\nVersion: 3\nDevice type: {name}\nUID: {uid}\n{rest}");
        let Ok(card) = oracle.ask::<Card>(&format!("nfc file {}", quote(text.as_bytes()))) else { continue };
        let mut case = Case::new(name);
        case.add("protocol", card.protocol.as_deref().unwrap_or("none"));
        cases.push(case);
    }
    cases
}
