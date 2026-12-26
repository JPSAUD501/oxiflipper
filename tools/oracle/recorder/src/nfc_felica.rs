// SPDX-License-Identifier: GPL-3.0-only

//! FeliCa, ISO15693 and SLIX: what the emulated cards say, and what a reader makes of a whole card.

use oxiflipper_golden::{Case, quote};
use oxiflipper_oracle::Oracle;
use serde::Deserialize;

use crate::{Book, bytes};

#[derive(Deserialize)]
struct Conversation {
    talk: Vec<String>,
    #[serde(default)]
    end: String,
    saved: String,
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let cases = cards(oracle, felica_cards);
    book.write("nfc-felica/felica-cards", cases);
    let cases = cards(oracle, tags);
    book.write("nfc-felica/tags", cases);
    let cases = cards(oracle, slix_tags);
    book.write("nfc-felica/slix-tags", cases);
    let cases = readings(oracle);
    book.write("nfc-felica/readings", cases);
}

const START: &str = "Filetype: Flipper NFC device\nVersion: 4\nDevice type: ";

/// A name, the card in a file, and what it hears.
type Hears<'a> = &'a mut dyn FnMut(&str, &str, &str);

fn cards(oracle: &mut Oracle, all: fn(Hears<'_>)) -> Vec<Case> {
    let mut cases = Vec::new();
    all(&mut |name, card, frames| {
        let file = format!("{START}{card}");
        let question = format!("nfc-felica card {} {frames}", quote(file.as_bytes()));
        let Ok(heard) = oracle.ask::<Conversation>(&question) else { return };
        let mut case = Case::new(name);
        case.add("file", quote(file.as_bytes()));
        add_talk(&mut case, &heard);
        cases.push(case);
    });
    cases
}

fn add_talk(case: &mut Case, heard: &Conversation) {
    for line in &heard.talk {
        match line.split_once(' ') {
            Some((who @ ("reader" | "card"), what)) => case.add(who, what),
            // The slot is the first one in every answer.
            Some(("slot", _)) => {}
            _ => case.add("then", line),
        }
    }
}

/// The start of the MC block: what can be written, if the system blocks can, and if it says that it has a message.
const OPEN: &str = "FF FF FF 01 07 00 00 00 00 00 00 00 00 00 00 00";

/// A Lite-S whose blocks have their own number in them, and a key.
fn lite(mc: &str) -> String {
    let mut file = String::from(
        "FeliCa\nUID: 01 2E 3D 4C 5B 6A 79 88\nData format version: 2\nManufacture id: 01 2E 3D 4C 5B 6A 79 88\n\
         Manufacture parameter: 00 F1 00 00 00 01 43 00\nBlocks total: 28\nBlocks read: 28\n",
    );
    let zeros = "00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00";
    for at in 0..28 {
        let data = match at {
            0..14 => vec![format!("{at:02X}"); 16].join(" "),
            14 => "05 00 00 00 05 00 00 00 01 01 01 01 01 01 01 01".into(),
            17 => "01 2E 3D 4C 5B 6A 79 88 00 00 00 00 00 00 00 00".into(),
            18 => "01 2E 3D 4C 5B 6A 79 88 00 F1 00 00 00 01 43 00".into(),
            20 => "88 B4 00 00 00 00 00 00 00 00 00 00 00 00 00 00".into(),
            22 => "00 11 22 33 44 55 66 77 88 99 AA BB CC DD EE FF".into(),
            23 => mc.into(),
            _ => zeros.into(),
        };
        file.push_str(&format!("Block {at}: 00 00 {data}\n"));
    }
    file
}

const IDM: &str = "012E3D4C5B6A7988";

fn felica_cards(hears: Hears<'_>) {
    let open = lite(OPEN);
    let read = |rest: &str| format!("+06{IDM}01{rest}");
    let write = |rest: &str| format!("+08{IDM}010900{rest}");
    let data = "0102030405060708090A0B0C0D0E0F10";

    hears("a search for a Lite", &open, "+0088B40000 +0088B40100 +0088B40200");
    hears("a search for a message", &open, "+0012FC0000 +0012FC0100 +0012FF0100 +00FFFC0100");
    hears("a search in slots", &open, "+0088B40003 +0088B4000F");
    let silent = lite("FF FF FF 00 07 00 00 00 00 00 00 00 00 00 00 00");
    hears("a search for a message that it has not", &silent, "+0012FC0000");
    hears("a search for another system", &open, "+00FE000000");
    hears("a search with a wrong checksum", &open, "060088B400000000");

    hears("one block", &open, &read("0B00018000"));
    hears("one block, with a number of two bytes", &open, &read("0B0001000000"));
    hears("four blocks", &open, &read("0B00048000800180858088"));
    hears("five blocks", &open, &read("0B000580008001800280038004"));
    hears("no block", &open, &read("0B0000"));
    hears("a block that no Lite has", &open, &read("0B0001800F"));
    hears("the second block does not exist", &open, &read("0B00028000808F"));
    hears("another service", &open, &read("0F00018000"));
    hears("the service for writing", &open, &read("0900018000"));
    hears("two services", &open, &format!("+06{IDM}020B000900018000"));
    hears("a wrong mode", &open, &read("0B0001A000"));
    hears("a block of a second service", &open, &read("0B00018100"));
    hears("the key and the challenge", &open, &read("0B000280878080"));
    hears("a proof without a challenge", &open, &read("0B000280008091"));
    hears("the list is cut", &open, &read("0B00028000"));
    hears("another card", &open, "+060102030405060708010B00018000");
    hears("an unknown command", &open, &format!("+04{IDM} +0C{IDM} +0A{IDM}0000"));
    let closed = lite("FF FF FF 01 07 00 01 00 00 00 00 00 00 00 00 00");
    hears("a block that needs a login", &closed, &read("0B00018000"));

    hears("a write", &open, &format!("{} {}", write(&format!("018000{data}")), read("0B000280008090")));
    let locked = lite("FE FF FF 01 07 00 00 00 00 00 00 00 00 00 00 00");
    hears("a write to a closed block", &locked, &write(&format!("018000{data}")));
    hears("a write to what is only read", &open, &write(&format!("018090{data}")));
    let proven = lite("FF FF FF 01 07 00 00 00 00 00 01 00 00 00 00 00");
    hears("a write that needs a proof", &proven, &write(&format!("018000{data}")));
    let known = lite("FF FF FF 01 07 00 00 00 01 00 00 00 00 00 00 00");
    hears("a write that needs a login", &known, &write(&format!("018000{data}")));
    hears("a write to two blocks", &open, &write(&format!("0280008001{data}{data}")));
    hears("a write with a wrong proof", &open, &write(&format!("0280008091{data}{data}")));
    hears("a write with too little data", &open, &write("0180000102"));
    let reg = "0400000005000000FFFFFFFFFFFFFFFF";
    hears("a lower number in REG", &open, &format!("{} {}", write(&format!("01800E{reg}")), read("0B0001800E")));
    let reg = "0600000004000000FFFFFFFFFFFFFFFF";
    hears("a higher number in REG", &open, &format!("{} {}", write(&format!("01800E{reg}")), read("0B0001800E")));
    hears("a write to ID", &open, &format!("{} {}", write(&format!("018082{data}")), read("0B00018082")));
    let taken = "FEFFFF010700000000000000000000FF";
    let after = format!("{} {}", read("0B00018088"), write(&format!("018000{data}")));
    hears("a permission taken away", &open, &format!("{} {after} off {after}", write(&format!("018088{taken}"))));
    let challenge = "0F0E0D0C0B0A09080706050403020100";
    let rc = write(&format!("018080{challenge}"));
    hears("a proof after a challenge", &open, &format!("{rc} {}", read("0B0003800080018091")));
    hears("two blocks after the proof", &open, &format!("{rc} {}", read("0B0003800080918001")));
    hears("the old proof", &open, &format!("{rc} {}", read("0B000280828081")));
    hears("both proofs", &open, &format!("{rc} {}", read("0B0003808280818091")));
    hears("the challenge is forgotten", &open, &format!("{rc} off {}", read("0B000280008091")));
}

/// 8 blocks of 4 bytes, with their number in them. The one with number 2 is locked.
fn tag(kind: &str, uid: &str, locks: &str) -> String {
    let blocks: Vec<String> = (0..8).map(|at| format!("{at:02X} 01 02 03")).collect();
    format!(
        "{kind}\nUID: {uid}\nDSFID: 12\nAFI: 34\nIC Reference: 56\n{locks}Block Count: 8\nBlock Size: 04\nData Content: \
         {}\nSecurity Status: 00 00 01 00 00 00 00 00\n",
        blocks.join(" ")
    )
}

fn tags(hears: Hears<'_>) {
    let open = tag("ISO15693-3", "E0 07 22 33 44 55 66 77", "Lock DSFID: false\nLock AFI: false\n");
    let locked = tag("ISO15693-3", "E0 07 22 33 44 55 66 77", "Lock DSFID: true\nLock AFI: true\n");
    let me = "77665544332207E0";

    hears("a search", &open, "+260100");
    hears("a search for its application", &open, "+36013400 +36010000");
    hears("a search for another application", &open, "+36013500");
    hears("a search for its family of applications", &open, "+36013000");
    hears("a search with the end of its number", &open, "+26010877");
    hears("a search with the end of another number", &open, "+26010876");
    hears("a search in 16 slots", &open, "+060100 end end end end end end end end");
    hears("a question about itself", &open, &format!("+022B +222B{me}"));
    hears("a question to another tag", &open, "+222B0102030405060708");
    hears("one block", &open, "+022000 +022007");
    hears("one block with its lock", &open, "+422001 +422002");
    hears("a block that is not there", &open, "+022008");
    hears("a block without a number", &open, "+0220");
    hears("some blocks", &open, "+02230001");
    hears("one block of some", &open, "+02230000");
    hears("the last blocks", &open, "+02230602 +02230700");
    hears("some blocks with their locks", &open, "+42230101");
    hears("some blocks that are not there", &open, "+02230800");
    hears("a write", &open, "+022101AABBCCDD +022001");
    hears("a write that waits", &open, "+422101AABBCCDD end +022001");
    hears("a write to a locked block", &open, "+022102AABBCCDD");
    hears("a write that is too long", &open, "+022101AABBCCDDEE");
    hears("a write to a block that is not there", &open, "+022108AABBCCDD");
    hears("a write to the first two blocks", &open, "+02240001AABBCCDD11223344 +022000 +022001");
    hears("a write to two others", &open, "+02240401AABBCCDD112233445566778899AABBCC +022004");
    hears("a write to two blocks", &open, "+02240401AABBCCDD11223344 +022004");
    hears("a write to some blocks, one of them locked", &open, "+02240101AABBCCDD11223344 +022001");
    hears("a lock", &open, "+022201 +022C0007 +022101AABBCCDD");
    hears("a second lock", &open, "+022202");
    hears("locks", &open, "+022C0007 +022C0600");
    hears("locks beyond the end", &open, "+022C0008");
    hears("be quiet", &open, &format!("+2202{me} +260100 +022000 +222000{me}00"));
    hears("be quiet, by its number", &open, &format!("+2202{me} +2220{me}00"));
    hears("be quiet, and then not", &open, &format!("+2202{me} +2226{me} +260100"));
    hears("a selection", &open, &format!("+2225{me} +122000"));
    hears("a question to the selected tag", &open, "+122000");
    hears("a selection of another tag", &open, &format!("+2225{me} +22250102030405060708 +122000"));
    hears("the AFI", &open, "+0227AA +022B");
    hears("the AFI in two bytes", &open, "+0227AABB +022B");
    hears("the AFI is locked", &locked, "+0227AABB +0228");
    hears("the DSFID", &open, "+0229AA +022B");
    hears("the DSFID in two bytes", &open, "+0229AABB +022B");
    hears("the DSFID is locked", &locked, "+0229AABB +022A");
    hears("both are locked now", &open, "+0228 +022A +0228 +022A");
    hears("an unknown command", &open, "+022D +0230");
    hears("a command of the maker", &open, "+02A007 +02A004");
    hears("a wrong checksum", &open, "0220000000");
}

/// The same tag of NXP, with passwords that say which one they are.
fn slix(uid: &str, more: &str) -> String {
    let mut file = tag("SLIX", uid, "Lock DSFID: false\nLock AFI: false\n");
    file.push_str(&format!(
        "Capabilities: Default\nPassword Read: 11 11 11 01\nPassword Write: 22 22 22 02\nPassword Privacy: 33 33 33 \
         03\nPassword Destroy: 44 44 44 04\nPassword EAS: 55 55 55 05\n{more}"
    ));
    file
}

/// What comes after that in the file of a SLIX2. The condition has two bits for reading and writing the part before the
/// pointer, and four bits further up the same for the rest.
fn slix2(is_hidden: bool, pointer: u8, condition: u8, is_settled: bool) -> String {
    format!(
        "Signature: {}\nPrivacy Mode: {is_hidden}\nProtection Pointer: {pointer:02X}\nProtection Condition: \
         {condition:02X}\nLock EAS: false\nLock PPL: {is_settled}\n",
        ["5A"; 32].join(" ")
    )
}

fn slix_tags(hears: Hears<'_>) {
    let uid = "E0 04 01 08 44 55 66 77";
    let me = "77665544080104E0";
    let open = slix(uid, &slix2(false, 4, 0x32, false));
    let hidden = slix(uid, &slix2(true, 0, 0, false));
    let settled = slix(uid, &slix2(false, 4, 0x32, true));
    // The random number is the same every time, 01 02. The last byte of a password in a file is the first on the air.
    let set = |id: u8, password: [u8; 4]| {
        let hidden: Vec<String> =
            password.iter().rev().zip([1, 2, 1, 2]).map(|(byte, random)| format!("{:02X}", byte ^ random)).collect();
        format!("+02B304{id:02X}{}", hidden.concat())
    };
    let set_mine = |id: u8, password: [u8; 4]| set(id, password).replace("+02B304", &format!("+22B304{me}"));

    hears("a search", &open, "+260100");
    hears("a search for a hidden tag", &hidden, "+260100");
    hears("a question to a hidden tag", &hidden, "+022B +022000");
    let privacy = set(4, [0x33, 0x33, 0x33, 3]);
    hears("a hidden tag is opened", &hidden, &format!("+02B204 {privacy} +260100"));
    hears("a wrong password", &hidden, &format!("+02B204 {} +260100 {privacy} +260100", set(4, [9; 4])));
    hears("a password for all", &open, &format!("+02B204 {}", set(1, [0x11, 0x11, 0x11, 1])));
    hears("a password that nobody has", &open, &format!("+02B204 {}", set_mine(0x40, [9; 4])));
    hears("what it says about itself", &open, "+02AB04");
    hears("its signature", &open, "+02BD04");
    hears("a command of another maker", &open, "+02AB07");
    hears("a command that it has not", &open, "+02A804");
    let read = set_mine(1, [0x11, 0x11, 0x11, 1]);
    let write = set_mine(2, [0x22, 0x22, 0x22, 2]);
    hears("a protected page is read", &open, &format!("+022000 +022004 +2220{me}04 +02B204 {read} +022004"));
    hears("a protected page is written", &open, &format!("+022100AABBCCDD +02B204 {write} +022100AABBCCDD"));
    hears("some blocks, one of them protected", &open, "+02230300 +02230301");
    hears("a write to some blocks", &open, "+02240000AABBCCDD");
    hears("the AFI", &open, &format!("+0227AA +02B204 {} +0227AA", set_mine(0x10, [0x55, 0x55, 0x55, 5])));
    let both = format!("+02B204 {read} {write}");
    hears("a page is protected", &open, &format!("+02B6040100 {both} +02B6040100 +02AB04 +02B6044F00"));
    hears("a page cannot be protected any more", &settled, &format!("{both} +02B6040100"));
    hears("a new password", &open, &format!("+02B204 {read} +22B404{me}0104030201 +022004"));
    hears("a new password without the old one", &open, &format!("+22B404{me}0104030201"));
    let hide = privacy.replace("+02B30404", "+02BA04");
    hears("a tag is hidden", &open, &format!("+02B204 {hide} +260100"));
    hears("the alarm", &open, "+02A204 +02A504");
    let small = slix("E0 04 01 10 44 55 66 77", "Lock EAS: false\n");
    hears("a SLIX", &small, "+02AB04 +02BD04");
    let small = slix("E0 04 03 00 44 55 66 77", "Privacy Mode: true\nLock EAS: false\n");
    hears("a SLIX-L is opened", &small, &format!("+260100 +02B204 {privacy} +260100"));
}

/// Momentum's reader with Momentum's card, so that both sides of the conversation are its own.
fn readings(oracle: &mut Oracle) -> Vec<Case> {
    let mut cases = Vec::new();
    let mut read = |name: &str, kind: &str, secret: &str, card: &str| {
        let file = format!("{START}{card}");
        let mut questions: Vec<String> = Vec::new();
        let mut answers: Vec<String> = Vec::new();
        let heard = loop {
            let words = answers.join(" ");
            let Ok(heard) = oracle.ask::<Conversation>(&format!("nfc-felica read {kind} {secret} {words}")) else {
                return;
            };
            let question = heard.talk.iter().filter_map(|line| line.strip_prefix("reader ")).nth(answers.len());
            let Some(question) = question.and_then(|line| line.split(' ').next()) else { break heard };
            questions.push(question.into());
            let words = questions.join(" ");
            let last = questions.last().map_or("", String::as_str);
            // The chip answers the search, and not the program. And for the last block of a Lite the card reads behind the
            // end of its memory, so it says here what its file has.
            if last.starts_with("0600FFFF0000") {
                answers.push(format!("+01{IDM}00F1000000014300"));
                continue;
            }
            if last.starts_with(&format!("1006{IDM}010B000180A0")) {
                answers.push(format!("+07{IDM}000001{}", "00".repeat(16)));
                continue;
            }
            let question = format!("nfc-felica card {} {words}", quote(file.as_bytes()));
            let Ok(card) = oracle.ask::<Conversation>(&question) else { return };
            let last = card.talk.last().and_then(|line| line.strip_prefix("card "));
            answers.push(last.map_or("-".into(), String::from));
        };
        let mut case = Case::new(name);
        case.add("file", quote(file.as_bytes()));
        case.add("secret", secret);
        add_talk(&mut case, &heard);
        case.add("end", &heard.end);
        let saved = bytes(&heard.saved);
        let start = saved.windows(13).position(|part| part == b"\nDevice type:").map_or(0, |at| at + 1);
        case.add("saved", quote(&saved[start..]));
        cases.push(case);
    };

    let open = lite("FF FF FF 01 07 00 01 00 00 00 00 00 00 00 00 00");
    read("a Lite", "felica", "-", &open);
    read("a Lite with its key", "felica", "00112233445566778899AABBCCDDEEFF", &open);
    read("a Lite with a wrong key", "felica", "FF112233445566778899AABBCCDDEEFF", &open);
    read(
        "a tag",
        "iso15693",
        "-",
        &tag("ISO15693-3", "E0 07 22 33 44 55 66 77", "Lock DSFID: false\nLock AFI: false\n"),
    );
    read("a SLIX2", "slix", "-", &slix("E0 04 01 08 44 55 66 77", &slix2(false, 0, 0, false)));
    read("a hidden SLIX2", "slix", "0909090903333333", &slix("E0 04 01 08 44 55 66 77", &slix2(true, 0, 0, false)));
    cases
}
