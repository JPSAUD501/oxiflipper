// SPDX-License-Identifier: GPL-3.0-only

//! The same made-up cards for our reader and for Momentum's, by what each one says and by the file that it saves.

use std::cell::Cell;
use std::rc::Rc;

use oxiflipper_golden::{Case, open};
use oxiflipper_nfc::air::{Harm, meet};
use oxiflipper_nfc::file::save;
use oxiflipper_nfc::{Card, Checksum, Cycles, Dialog, Frame, Reply, Technology, Trouble};
use oxiflipper_st25tb::{Identity, Memory, Place, Reader, Reading, Writing};

fn hex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex")).collect()
}

/// A card that says what it has written down. It looks for a command from the last one on, because a block has something
/// else after it was written.
struct Script {
    says: Vec<(Vec<u8>, Vec<u8>)>,
    at: usize,
    heard: Vec<Vec<u8>>,
    /// It has nothing to say, and is not there from then on.
    has_left: Rc<Cell<bool>>,
    answer: Frame,
}

impl Script {
    fn of(case: &Case) -> Self {
        let says = case.all("says").map(|line| line.split_once(' ').unwrap_or((line, "")));
        let says = says.map(|(ask, say)| (hex(ask), hex(say))).collect();
        Self { says, at: 0, heard: Vec::new(), has_left: Rc::default(), answer: Frame::new() }
    }
}

impl Card for Script {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        self.heard.push(frame.bytes().to_vec());
        let command = frame.checked(Checksum::B).expect("each command has a checksum");
        // One whose last line is a command without an answer left right after it.
        let before = if self.says.last().is_some_and(|last| last.1.is_empty()) { 0 } else { self.at };
        let found = (self.at..self.says.len()).chain(0..before).find(|at| self.says[*at].0 == command);
        let Some(found) = found else {
            self.has_left.set(true);
            return Reply::Silence;
        };
        self.at = found;
        self.answer.clear();
        self.answer.extend(&self.says[found].1);
        if self.answer.bits() == 0 {
            return Reply::Silence;
        }
        self.answer.push_checksum(Checksum::B);
        Reply::Send { frame: &self.answer, after: Cycles::micros(310), is_last: false }
    }

    fn field_lost(&mut self) {}
}

struct Met<D> {
    result: Option<Result<(), Trouble>>,
    dialog: D,
    /// What our reader said, and what Momentum's did.
    ours: Vec<Vec<u8>>,
    theirs: Vec<Vec<u8>>,
}

fn golden(name: &str) -> Case {
    let golden = open("nfc-desfire/st25tb");
    let found = golden.cases().iter().find(|case| case.name() == name).expect("it was recorded");
    let mut case = Case::new(name);
    found.fields().for_each(|(key, value)| case.add(key, value));
    case
}

fn meet_card<D: Dialog<Identity>>(case: &Case, dialog: D) -> Met<D> {
    let mut card = Script::of(case);
    let has_left = card.has_left.clone();
    let mut reader = Reader::new(dialog);
    let harm = |_: &_| if has_left.get() { Harm::Lose } else { Harm::None };
    assert!(meet(&mut reader, &mut [(Technology::B, &mut card)], harm, 5000));
    let theirs = case.all("reader").map(|line| hex(line.split(' ').next().expect("a frame"))).collect();
    Met { result: reader.result(), dialog: reader.into_dialog(), ours: card.heard, theirs }
}

fn write(memory: &Memory) -> String {
    let mut writer = save(memory);
    let mut text = Vec::new();
    let mut piece = [0; 64];
    loop {
        match writer.fill(&mut piece) {
            0 => return String::from_utf8(text).expect("a file is text"),
            count => text.extend_from_slice(&piece[..count]),
        }
    }
}

fn lines(file: &str) -> Vec<&str> {
    file.lines().filter(|line| !line.starts_with("# Device type can be")).collect()
}

#[test]
fn both_readers_say_and_save_the_same() {
    for name in ["SRIX4K", "ST25TB512-AT"] {
        let case = golden(name);
        let met = meet_card(&case, Reading::default());
        assert_eq!(met.result, Some(Ok(())), "{name}");
        assert_eq!(met.ours, met.theirs, "{name}");
        let theirs = String::from_utf8(case.quoted("saved")).expect("it is text");
        let ours = write(met.dialog.memory().expect("it was read"));
        assert_eq!(lines(&ours), lines(&theirs), "{name}");
    }
}

/// Momentum throws the nine blocks away.
#[test]
fn what_came_before_the_card_left_stays() {
    let case = golden("a card that leaves after 9 blocks");
    assert_eq!(case.get("success"), "false");
    let met = meet_card(&case, Reading::default());
    assert_eq!(met.result, Some(Err(Trouble::Gone)));
    let memory = met.dialog.memory().expect("the start was read");
    assert_eq!(memory.missing().count(), 128 + 1 - 9);
    assert_eq!(memory.get(Place::Block(8)), Some([8, 9, 10, 11]));
}

#[test]
fn both_readers_give_up() {
    for name in ["a card that takes another name", "nobody there"] {
        let case = golden(name);
        assert_eq!(case.get("success"), "false");
        let met = meet_card(&case, Reading::default());
        assert!(matches!(met.result, Some(Err(Trouble::Unexpected | Trouble::Gone))), "{name}: {:?}", met.result);
        assert!(met.dialog.memory().is_none());
    }
}

/// Ours looks before it writes, so it says one more thing. Momentum's write is the same, and so is what follows it.
#[test]
fn both_readers_write_the_same() {
    let wanted = || {
        let identity = Identity { uid: [0xD0, 0x02, 0x0C, 0x44, 0x55, 0x66, 0x77, 0x88] };
        let mut memory = Memory::new(identity, identity.model().expect("a known one"));
        memory.set(Place::Block(7), [0x11, 0x22, 0x33, 0x44]);
        Writing::new(memory, [Place::Block(7)])
    };
    let block = |places: &mut dyn Iterator<Item = Place>| places.collect::<Vec<_>>() == [Place::Block(7)];

    let case = golden("writing");
    let mut met = meet_card(&case, wanted());
    assert_eq!((met.result, case.get("error")), (Some(Ok(())), "0"));
    assert!(block(&mut met.dialog.done()));
    met.ours.remove(3);
    assert_eq!(met.ours, met.theirs);

    // 8 is that what was read back is something else.
    let case = golden("writing a locked block");
    let met = meet_card(&case, wanted());
    assert_eq!((met.result, case.get("error")), (Some(Ok(())), "8"));
    assert!(block(&mut met.dialog.refused()));

    // 7 is silence.
    let case = golden("writing to a card that leaves");
    let met = meet_card(&case, wanted());
    assert_eq!(case.get("error"), "7");
    assert!(met.result.is_some_and(|result| result.is_err()));
    assert!(block(&mut met.dialog.left()));
}
