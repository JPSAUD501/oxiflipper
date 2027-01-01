// SPDX-License-Identifier: GPL-3.0-only

//! An app with whole cards, on a radio that is only air. What each family says is tested with it.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use oxiflipper_kit::{
    Ban, Came, Family, News, Nfc, Part, Refusal,
    nfc::{
        Blocks, Card, Checksum, Cycles, Frame, Front, Heard, KnownTag, Prepared, Reader, Reply, Step, Technology,
        Trouble, Weight, a,
        air::{Harm, meet},
        b,
        blocks::{Answering, Asking, Introduced, Message, Next, Talk},
    },
};
use oxiflipper_kit_nfc::{CardId, Dump, Program, Seen, Written, can_be, can_write, families, introduction};
use oxiflipper_stage::Slot;
use oxiflipper_ultralight::Model;

const ALL: u16 = families(&[
    Family::TypeA,
    Family::TypeB,
    Family::Iso15693,
    Family::Felica,
    Family::Ultralight,
    Family::Type4,
    Family::St25tb,
]);

type Cards = oxiflipper_kit_nfc::Cards<ALL>;

type Near = (Technology, Box<dyn Card>);

/// The firmware, with the cards that lie on it.
struct Radio {
    near: Vec<Near>,
    known: KnownTag,
    /// A key began it, so more than looks goes out.
    is_reader: bool,
    card: Option<Prepared>,
}

struct Once<'a>(Option<Step<'a>>, Came, &'a mut Frame);

impl Reader for Once<'_> {
    fn next(&mut self) -> Step<'_> {
        self.0.take().unwrap_or(Step::Over)
    }

    fn heard(&mut self, heard: Heard<'_>) {
        self.1 = Came::of(heard, self.2);
    }
}

impl Radio {
    const fn new() -> Self {
        Self { near: vec![], known: KnownTag::NONE, is_reader: false, card: None }
    }

    fn with(near: Near) -> Self {
        Self { near: vec![near], ..Self::new() }
    }

    fn card(&mut self) -> Result<&mut Prepared, Refusal> {
        self.card.as_mut().ok_or(Refusal::NotAllowed(Ban::Key))
    }
}

impl Nfc for Radio {
    fn look(&mut self) -> Result<(), Refusal> {
        Ok(())
    }

    fn be_reader(&mut self) -> Result<(), Refusal> {
        self.is_reader = true;
        Ok(())
    }

    fn step(&mut self, step: Step<'_>, into: &mut Frame) -> Result<Came, Refusal> {
        let sent = if let Step::Send(send) = &step { Some((send.technology, send.frame.clone())) } else { None };
        match sent.as_ref().map_or(Weight::Looks, |(technology, frame)| self.known.weigh(*technology, frame)) {
            Weight::Looks => {}
            Weight::Changes if self.is_reader => {}
            weight => panic!("{weight:?} for {:02X?}", sent.map(|(_, frame)| frame.bytes().to_vec())),
        }
        let cards = self.near.iter_mut();
        let mut cards: Vec<(Technology, &mut dyn Card)> =
            cards.map(|(technology, card)| (*technology, &mut **card as &mut dyn Card)).collect();
        let mut once = Once(Some(step), Came::Silence, into);
        meet(&mut once, &mut cards, |_| Harm::None, 1);
        let came = once.1;
        if let Some((technology, frame)) = sent {
            self.known.heard(technology, &frame, into);
        }
        Ok(came)
    }

    fn watch_field(&mut self) -> Result<(), Refusal> {
        Ok(())
    }

    fn hold_field(&mut self) -> Result<(), Refusal> {
        Ok(())
    }

    fn be(&mut self, front: Front) -> Result<(), Refusal> {
        self.card = Some(Prepared::new(front));
        Ok(())
    }

    fn prepare(&mut self, start: &[u8], answer: Option<&Frame>) -> Result<(), Refusal> {
        self.card()?.prepare(start, answer).map_err(|_| Refusal::NotPossible)
    }

    fn prepare_once(&mut self, start: &[u8], answer: &Frame) -> Result<(), Refusal> {
        self.card()?.prepare_once(start, answer).map_err(|_| Refusal::NotPossible)
    }

    fn prepare_pages(&mut self, pages: &[u8]) -> Result<(), Refusal> {
        self.card()?.prepare_pages(pages).map_err(|_| Refusal::NotPossible)
    }

    fn prepare_blocks(&mut self, blocks: Blocks<'_>) -> Result<(), Refusal> {
        self.card()?.prepare_blocks(blocks).map_err(|_| Refusal::NotPossible)
    }
}

/// The app is this card. It hears each question when the answer is out, as on the device.
struct Shown<F> {
    radio: Radio,
    tell: F,
    answer: Frame,
}

impl<F: FnMut(&News<'_>, &mut Radio)> Card for Shown<F> {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        let card = self.radio.card.as_mut().expect("it is a card");
        let was_chosen = card.is_chosen();
        // The radio answers the search for a FeliCa by itself.
        if let (Front::F { number, abilities, .. }, [_, 0x00, ..], false) = (card.front(), frame.bytes(), was_chosen) {
            card.chosen();
            (self.tell)(&News::Chosen, &mut self.radio);
            self.answer.clear();
            self.answer.extend(&[18, 0x01]);
            self.answer.extend(&number);
            self.answer.extend(&abilities);
            self.answer.push_checksum(Checksum::F);
            return Reply::Send { frame: &self.answer, after: Cycles(4096), is_last: false };
        }
        let reply = match card.heard(frame) {
            Reply::Send { frame, after, is_last } => {
                self.answer = frame.clone();
                Some((after, is_last))
            }
            Reply::Silence | Reply::Sleep => None,
        };
        if was_chosen && !card.was_for_memory() {
            (self.tell)(&News::Frame(frame), &mut self.radio);
        } else if card.is_chosen() {
            (self.tell)(&News::Chosen, &mut self.radio);
        }
        reply.map_or(Reply::Silence, |(after, is_last)| Reply::Send { frame: &self.answer, after, is_last })
    }

    fn field_lost(&mut self) {
        self.radio.card.as_mut().expect("it is a card").field_lost();
        (self.tell)(&News::Field(Part::Nfc, None), &mut self.radio);
    }
}

fn leak<T>(value: T) -> &'static mut T {
    Box::leak(Box::new(value))
}

const BADGE: a::Identity = a::Identity { uid: a::Uid::Four([1, 2, 3, 4]), atqa: [0x00, 0x04], sak: 0x20 };

fn ntag(last: u8, fill: u8) -> Near {
    tag(Model::Ntag213, 40, last, fill)
}

fn tag(model: Model, pages: u16, last: u8, fill: u8) -> Near {
    let card = leak(oxiflipper_ultralight::Card::new());
    card.renew(model, false, [1, 2, 3, 4, 5, last]);
    (4..pages).for_each(|at| card.set(at, [(at as u8).wrapping_mul(fill), fill, fill, fill]));
    let identity = card.identity;
    (Technology::A, Box::new(a::Chip::new(identity, oxiflipper_ultralight::Emulated::new(card, 9))))
}

fn vicinity(last: u8, fill: u8) -> Near {
    let mut tag = oxiflipper_iso15693::Card::<[u8; 256]>::new();
    tag.uid = [0xE0, 0x07, 1, 2, 3, 4, 5, last];
    tag.format(8, 4);
    (0..8).for_each(|at| assert!(tag.write(at, &[at as u8 * fill; 4])));
    (Technology::V, Box::new(oxiflipper_iso15693::Chip::new(leak(tag))))
}

fn felica(last: u8, fill: u8) -> Near {
    use oxiflipper_felica::{Chip, LiteBlock};

    let mut lines = vec![
        "Filetype: Flipper NFC device\nVersion: 4\nDevice type: FeliCa".to_owned(),
        format!("UID: 01 02 03 04 05 06 07 {last:02X}\nData format version: 2"),
        format!("Manufacture id: 01 02 03 04 05 06 07 {last:02X}\nManufacture parameter: 00 F1 00 00 00 01 43 00"),
        "Blocks total: 28\nBlocks read: 28".to_owned(),
    ];
    for (at, block) in LiteBlock::all().enumerate() {
        let mut bytes = [0; 16];
        match block {
            LiteBlock::Pad(_) => bytes.fill(fill),
            // Everything may be written.
            LiteBlock::Mc => bytes[..3].fill(0xFF),
            _ => {}
        }
        let bytes: Vec<_> = bytes.iter().map(|byte| format!("{byte:02X}")).collect();
        lines.push(format!("Block {at}: 00 00 {}", bytes.join(" ")));
    }
    let mut cards = Cards::new();
    assert_eq!(cards.load(&mut slot(&[("f.nfc", &(lines.join("\n") + "\n"))]), "f.nfc"), Ok(()));
    let Dump::Felica(card) = leak(cards.dump) else { panic!("another card") };
    (Technology::F, Box::new(Chip::new(card, 1)))
}

fn st25tb(last: u8, fill: u8) -> Near {
    use oxiflipper_st25tb::{Chip, Identity, Memory, Model, Place};

    let identity = Identity { uid: [0xD0, 0x02, 0x1C, 4, 5, 6, 7, last] };
    let mut memory = Memory::new(identity, Model::St25tb04k);
    (0..memory.model.blocks()).for_each(|at| memory.set(Place::Block(at), [at.wrapping_mul(fill); 4]));
    memory.set(Place::System, [0xFF; 4]);
    (Technology::B, Box::new(Chip::new(memory)))
}

fn type_4(last: u8, fill: u8) -> Near {
    let tag = leak(oxiflipper_type4::Tag::new(leak([0; 1000])));
    tag.renew([1, 2, 3, 4, 5, last]);
    tag.write_message(|message| {
        message[..300].fill(fill);
        300
    });
    let (identity, ats) = (tag.identity, tag.ats.clone());
    (Technology::A, Box::new(a::Chip::new(identity, Answering::new(ats, oxiflipper_type4::Emulated::new(tag)))))
}

fn others() -> [(Family, Near); 2] {
    let b = b::Identity { uid: [1, 2, 3, 4], application: [0; 4], protocol: [0, 0x70, 0x70] };
    let plain = a::Identity { sak: 0x10, ..BADGE };
    [
        (Family::TypeB, (Technology::B, Box::new(b::Chip::new(b, ())))),
        (Family::TypeA, (Technology::A, Box::new(a::Chip::new(plain, ())))),
    ]
}

type Make = fn(u8, u8) -> Near;

const MAKES: [(Family, Make); 5] = [
    (Family::Ultralight, ntag),
    (Family::Iso15693, vicinity),
    (Family::Felica, felica),
    (Family::St25tb, st25tb),
    (Family::Type4, type_4),
];

/// A card as it is read, and its text.
fn read(radio: &mut Radio) -> (Family, CardId, Cards, String) {
    let mut cards = Cards::new();
    let seen = cards.look(radio, &mut |_| {}).expect("the app may");
    let Some(Seen::Card { card, is_whole: true, trouble: None }) = seen else { panic!("{seen:?}") };
    let text = text(&mut cards);
    (card.family, card.id, cards, text)
}

fn slot(files: &[(&str, &str)]) -> Slot {
    let mut slot = Slot::default();
    files.iter().for_each(|(name, text)| slot.put(name, text.as_bytes()));
    slot
}

fn text(cards: &mut Cards) -> String {
    let mut slot = slot(&[]);
    cards.save(&mut slot, "a.nfc").expect("a card");
    slot.text("a.nfc").expect("a text").to_owned()
}

#[test]
fn each_family_is_found_read_and_kept() {
    let cards = MAKES.into_iter().map(|(family, make)| (family, make(6, 3))).chain(others());
    for (family, near) in cards {
        let mut radio = Radio::with(near);
        let mut percents = vec![];
        let mut cards = Cards::new();
        let seen = cards.look(&mut radio, &mut |percent| percents.push(percent));
        let Ok(Some(Seen::Card { card, is_whole: true, trouble: None })) = seen else { panic!("{family:?} {seen:?}") };
        assert_eq!(card.family, family);
        assert!(
            percents.is_sorted_by(|before, after| before < after) && percents.iter().all(|percent| *percent <= 100)
        );
        // The file says all that the memory has.
        let before = text(&mut cards);
        let mut slot = slot(&[("b.NFC", &before)]);
        let mut copy = Cards::new();
        assert_eq!(copy.load(&mut slot, "b.NFC"), Ok(()), "{family:?}");
        assert_eq!(text(&mut copy), before);

        // It is told once, and that it left is told once too.
        assert_eq!(cards.look(&mut radio, &mut |_| {}), Ok(None));
        radio.near.clear();
        let told: Vec<_> = (0..5).filter_map(|_| cards.look(&mut radio, &mut |_| {}).expect("the app may")).collect();
        assert_eq!(told, [Seen::Gone]);
    }
}

#[test]
fn an_app_only_gets_the_cards_that_it_names() {
    const TYPE_A: u16 = families(&[Family::TypeA]);
    const TYPE_4: u16 = families(&[Family::Type4]);

    let mut all = Radio::with(ntag(6, 3));
    all.near.extend([vicinity(6, 3), felica(6, 3)]);
    let seen = oxiflipper_kit_nfc::Cards::<TYPE_A>::new().look(&mut all, &mut |_| {});
    // Of any card of type A there is at least its number.
    assert!(
        matches!(seen, Ok(Some(Seen::Card { card, is_whole: true, .. })) if card.family == Family::TypeA),
        "{seen:?}"
    );
    assert_eq!(oxiflipper_kit_nfc::Cards::<TYPE_4>::new().look(&mut all, &mut |_| {}), Ok(None));
    let (.., file) = read(&mut all);
    let mut other = oxiflipper_kit_nfc::Cards::<TYPE_4>::new();
    assert_eq!(other.load(&mut slot(&[("a.nfc", &file)]), "a.nfc"), Err(Refusal::NotPossible));
}

/// It leaves after so many frames, until there are more.
struct Short(Box<dyn Card>, Rc<Cell<usize>>);

impl Card for Short {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        let Some(left) = self.1.get().checked_sub(1) else { return Reply::Silence };
        self.1.set(left);
        self.0.heard(frame)
    }

    fn field_lost(&mut self) {
        self.0.field_lost();
    }
}

fn short((technology, card): Near, frames: usize) -> (Near, Rc<Cell<usize>>) {
    let left = Rc::new(Cell::new(frames));
    ((technology, Box::new(Short(card, left.clone()))), left)
}

#[test]
fn a_card_that_leaves_too_early_is_read_in_part() {
    let (near, _) = short(ntag(6, 3), 14);
    let mut cards = Cards::new();
    let seen = cards.look(&mut Radio::with(near), &mut |_| {});
    let Ok(Some(Seen::Card { card, is_whole: false, trouble: Some(Trouble::Gone) })) = seen else { panic!("{seen:?}") };
    assert_eq!(card.family, Family::Ultralight);
    // What there is of it is worth keeping.
    assert!(text(&mut cards).contains("Page 4:"));
}

#[test]
fn what_was_changed_of_a_card_is_beside_its_file() {
    let (.., before) = read(&mut Radio::with(ntag(6, 3)));
    let (_, _, mut cards, after) = read(&mut Radio::with(ntag(6, 5)));
    let mut slot = slot(&[("a.nfc", &before), ("a.shd", &after)]);
    let mut loaded = Cards::new();
    assert_eq!(loaded.load(&mut slot, "a.nfc"), Ok(()));
    assert_eq!(text(&mut loaded), after);
    // One that says nothing is not in the way of the card as it was read.
    slot.put("a.shd", b"nothing");
    assert_eq!(loaded.load(&mut slot, "a.nfc"), Ok(()));
    assert_eq!(text(&mut loaded), before);
    assert_eq!(cards.save(&mut slot, "a.nfc"), Ok(()));
    assert_eq!((slot.text("a.nfc"), slot.text("a.shd")), (Some(after.as_str()), None));
    slot.put("a.nfc", b"nothing");
    assert_eq!(loaded.load(&mut slot, "a.nfc"), Err(Refusal::Missing(oxiflipper_kit::Missing::File)));
    assert!(matches!(loaded.dump, Dump::Nothing));
}

#[test]
fn a_reader_finds_in_the_app_the_card_of_the_file() {
    let largest: Make = |last, fill| tag(Model::Ntag216, 226, last, fill);
    for (family, make) in MAKES.into_iter().chain([(Family::Ultralight, largest)]) {
        let (.., id, mut cards, before) = read(&mut Radio::with(make(6, 3)));
        let mut radio = Radio::new();
        assert_eq!(can_be(&cards.dump), family != Family::St25tb);
        if !can_be(&cards.dump) {
            assert_eq!(cards.act(&mut radio).err(), Some(Refusal::NotPossible));
            continue;
        }
        cards.act(&mut radio).unwrap_or_else(|refusal| panic!("{family:?}: {refusal:?}"));
        let front = radio.card.as_ref().expect("a card").front();
        let tell = move |news: &News<'_>, radio: &mut Radio| {
            cards.news(news, radio).expect("it goes on");
        };
        let technology = match front {
            Front::A(_) => Technology::A,
            Front::F { .. } => Technology::F,
            Front::V => Technology::V,
        };
        let mut shown = Radio::with((technology, Box::new(Shown { radio, tell, answer: Frame::new() })));
        let (now, same, _, after) = read(&mut shown);
        assert_eq!((now, same), (family, id));
        assert_eq!(after, before);
    }
}

#[test]
fn what_a_reader_writes_others_read() {
    let writes: [(Make, Checksum, &[u8], &[u8]); 2] = [
        (ntag, Checksum::A, &[0xA2, 5, 9, 8, 7, 6], &[0x30, 5]),
        (vicinity, Checksum::B, &[0x02, 0x21, 5, 9, 8, 7, 6], &[0x02, 0x20, 5]),
    ];
    for (make, checksum, write, read_again) in writes {
        let (.., mut cards, _) = read(&mut Radio::with(make(6, 3)));
        let mut radio = Radio::new();
        cards.act(&mut radio).expect("a card");
        radio.card.as_mut().expect("a card").chosen();
        let mut ask = |bytes: &[u8]| {
            let mut frame = Frame::new();
            frame.extend(bytes);
            frame.push_checksum(checksum);
            let card = radio.card.as_mut().expect("a card");
            let answer = match card.heard(&frame) {
                Reply::Send { frame, .. } => Some(frame.clone()),
                Reply::Silence | Reply::Sleep => None,
            };
            if !card.was_for_memory() {
                cards.news(&News::Frame(&frame), &mut radio).expect("it goes on");
            }
            answer
        };
        // The app is too late for the first time, and the reader asks again.
        let answers = [ask(write), ask(write)];
        assert_ne!(answers[0], answers[1]);
        let now = ask(read_again).expect("an answer");
        assert!(now.bytes().windows(4).any(|bytes| bytes == [9, 8, 7, 6]), "{now:?}");
    }
}

/// Says these to a card one after the other, and keeps what it answers.
#[derive(Default)]
struct Asks(Vec<Vec<u8>>, Vec<Result<Vec<u8>, Trouble>>);

impl Talk for Asks {
    fn chosen(&mut self, _: Introduced<'_>) {}

    fn ask(&mut self, command: &mut Message) -> Next {
        let Some(next) = self.0.get(self.1.len()) else { return Next::Over };
        command.extend(next);
        Next::Send
    }

    fn told(&mut self, answer: Result<&[u8], Trouble>) {
        self.1.push(answer.map(<[u8]>::to_vec));
    }
}

#[test]
fn an_app_is_the_program_of_a_card() {
    let mut radio = Radio::new();
    let ats = introduction(b"Oxi").expect("it is short");
    let mut program = Program::new(BADGE, ats);
    program.begin(&mut radio).expect("a card");
    let asked = Rc::new(RefCell::new(vec![]));
    let heard = asked.clone();
    let tell = move |news: &News<'_>, radio: &mut Radio| {
        let mut answer = |command: &[u8], into: &mut Message| {
            heard.borrow_mut().push(command.to_vec());
            into.extend(command);
            into.extend(&[0x90, 0x00]);
        };
        program.news(news, radio, &mut answer).expect("it goes on");
    };
    let mut shown = Shown { radio, tell, answer: Frame::new() };
    // One that goes over in several frames, in both directions, is among them.
    let commands = vec![b"\x00\xA4\x04\x00".to_vec(), (0..=255).collect(), vec![7]];
    for _ in 0..2 {
        let mut reader = a::Reader::new(Asking::new(Asks(commands.clone(), vec![])));
        assert!(meet(&mut reader, &mut [(Technology::A, &mut shown)], |_| Harm::None, 1_000));
        assert_eq!(reader.result(), Some(Ok(())));
        assert_eq!(reader.dialog().ats().historical(), b"Oxi");
        let answers = commands.iter().map(|command| Ok([command, &[0x90, 0x00][..]].concat()));
        assert!(reader.dialog().talk().1.iter().cloned().eq(answers));
        // Each of them came once.
        assert_eq!(*asked.borrow(), commands);
        asked.borrow_mut().clear();
        shown.field_lost();
    }
}

/// The lines that a card takes from somebody else, so not its number.
fn lines(text: &str, family: Family) -> Vec<&str> {
    let own: &[&str] = match family {
        Family::Ultralight => &["UID", "Page 0:", "Page 1:", "Page 2:", "Signature"],
        Family::Felica => &["UID", "Manufacture id", "Block 1", "Block 2"],
        // These only go down.
        Family::St25tb => &["UID", "Block 0:", "Block 1:", "Block 2:", "Block 3:", "Block 4:", "Block 5:", "Block 6:"],
        _ => &["UID"],
    };
    text.lines().filter(|line| !own.iter().any(|own| line.starts_with(own))).collect()
}

#[test]
fn what_is_in_a_file_gets_on_the_card_that_comes() {
    for (family, make) in MAKES {
        let (.., mut cards, wanted) = read(&mut Radio::with(make(6, 3)));
        assert!(can_write(&cards.dump));
        let mut radio = Radio::new();
        radio.be_reader().expect("it may");
        assert_eq!(cards.write(&mut radio, &mut |_| {}), Ok(Written::Waits), "{family:?}");
        // One that leaves in the middle can come back.
        let (near, left) = short(make(9, 1), 12);
        radio.near = vec![near];
        let broke = cards.write(&mut radio, &mut |_| {});
        assert!(matches!(broke, Ok(Written::Broke(_))), "{family:?} {broke:?}");
        left.set(usize::MAX);
        assert_eq!(cards.write(&mut radio, &mut |_| {}), Ok(Written::Whole), "{family:?}");
        let (.., now) = read(&mut radio);
        assert_eq!(lines(&now, family), lines(&wanted, family));
    }
}
