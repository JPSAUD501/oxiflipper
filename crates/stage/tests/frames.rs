// SPDX-License-Identifier: GPL-3.0-only

//! Apps that are a reader or a card down to the single frame, and what an app says of a card without being open.

use crate::common;
use crate::plain;

use oxiflipper_design::{Fact, Key};
use oxiflipper_kit::{
    App, Ban, Change, Family, Language, News, Part, Refusal, Right, Rights, Scene, With,
    cards::{felica, iso15693, slix, st25tb},
    nfc::{self, Frame, Front, Technology, Trouble, a},
};
use oxiflipper_stage::{Slot, Stage, explain};
use plain::{Does, stage};

/// As the person typed them.
const KEY: [u8; 16] = *b"the key of a tag";
const PASSWORD: [u8; 4] = [1, 2, 3, 4];

#[derive(Default)]
struct Secrets {
    lite: Option<(Result<(), Trouble>, felica::Trust)>,
    slix: Option<Result<Option<[u8; 4]>, Trouble>>,
    refused: Vec<Refusal>,
}

impl Secrets {
    fn read_lite(&mut self, with: &mut With<'_>) -> Result<(), Refusal> {
        let mut card = felica::Card::<[u8; felica::ROOM_OF_LITE]>::new();
        let login = felica::Login { key: KEY, challenge: [7; 16] };
        let mut reader = felica::Reader::new(felica::Reading::with(&mut card, Some(login)));
        while !with.hardware.nfc().run(&mut reader)? {}
        self.lite = reader.result().map(|result| (result, reader.dialog().trust()));
        Ok(())
    }

    fn open_slix(&mut self, with: &mut With<'_>) -> Result<(), Refusal> {
        let (mut card, mut slix) = (iso15693::Card::<[u8; 480]>::new(), slix::Slix::new());
        let passwords = [PASSWORD];
        let opening = slix::Opening::with(&passwords);
        let mut reader = slix::Reader::looking_for(opening, slix::Reading::new(&mut card, &mut slix));
        while !with.hardware.nfc().run(&mut reader)? {}
        self.slix = reader.result().map(|result| result.map(|()| reader.identity().and_then(|tag| tag.password)));
        Ok(())
    }
}

/// OK begins, Up reads a FeliCa Lite with its key, and Down opens a SLIX with its password.
impl Does for Secrets {
    const RIGHTS: Rights = Rights::NONE.with(Right::Card);

    fn open(_with: &mut With<'_>) -> Self {
        Self::default()
    }

    fn key(&mut self, key: Key, with: &mut With<'_>) {
        let done = match key {
            Key::Ok => with.hardware.nfc().be_reader(),
            Key::Up => self.read_lite(with),
            _ => self.open_slix(with),
        };
        self.refused.extend(done.err());
    }
}

/// A Lite with this key in it.
fn lite() -> felica::Chip<'static> {
    let bytes = |of: &[u8]| of.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" ");
    let (id, kind) = ([1, 2, 3, 4, 5, 6, 7, 8], [0x00, 0xF1, 0x00, 0x00, 0x00, 0x01, 0x43, 0x00]);
    let mut file = format!(
        "Filetype: Flipper NFC device\nVersion: 4\nDevice type: FeliCa\nUID: {id}\nData format version: 2\n\
         Manufacture id: {id}\nManufacture parameter: {}\nBlocks total: 28\nBlocks read: 28\n",
        bytes(&kind),
        id = bytes(&id),
    );
    for (at, block) in felica::LiteBlock::all().enumerate() {
        let mut data = [0; 16];
        match block {
            felica::LiteBlock::Ck => data = KEY,
            felica::LiteBlock::Mc => data[..5].copy_from_slice(&[0xFF, 0xFF, 0xFF, 0x00, 0x07]),
            _ => {}
        }
        file += &format!("Block {at}: 00 00 {}\n", bytes(&data));
    }
    let card = Box::leak(Box::new(felica::Card::<[u8; felica::ROOM_OF_LITE]>::new()));
    let loading = &mut felica::Loading::new(card);
    nfc::file::load(file.as_bytes(), nfc::Protocol::Felica, loading).expect("it is a Lite");
    felica::Chip::new(card, 7)
}

/// One that hides from who does not know its password.
fn hidden_slix() -> slix::Chip<'static> {
    let card = Box::leak(Box::new(iso15693::Card::<[u8; 480]>::new()));
    card.uid = [0xE0, 0x04, 0x01, 0x08, 1, 2, 3, 4];
    (card.dsfid, card.afi, card.ic) = (Some(0), Some(0), Some(1));
    card.format(8, 4);
    let slix = Box::leak(Box::new(slix::Slix::new()));
    slix.is_private = true;
    slix.set_password(slix::Password::Privacy, PASSWORD);
    let model = slix::Model::of(card.uid).expect("it is a SLIX");
    slix::Chip::with(card, slix::Nxp::new(model, slix, 0x1234_5678))
}

#[test]
fn a_secret_of_the_person_reads_the_card_that_it_is_for() {
    let mut stage = stage::<Secrets>();
    stage.press(Key::Up);
    assert_eq!(stage.app().0.refused, [Refusal::NotAllowed(Ban::Key)], "no key began it");
    stage.press(Key::Ok);
    stage.change_bench(|bench| bench.near = vec![(Technology::F, Box::new(lite()))]);
    stage.press(Key::Up);
    assert_eq!(stage.app().0.lite, Some((Ok(()), felica::Trust::LoggedIn)));
    stage.change_bench(|bench| bench.near = vec![(Technology::V, Box::new(hidden_slix()))]);
    stage.press(Key::Down);
    assert_eq!(stage.app().0.slix, Some(Ok(Some(PASSWORD))));
}

/// Up only looks, and OK is a reader. Each of them then reads a tag, writes to it and locks it.
#[derive(Default)]
struct Locks {
    asked: Vec<Result<(), Refusal>>,
}

impl Does for Locks {
    const RIGHTS: Rights = Rights::NONE.with(Right::Card);

    fn open(_with: &mut With<'_>) -> Self {
        Self::default()
    }

    fn key(&mut self, key: Key, with: &mut With<'_>) {
        let nfc = with.hardware.nfc();
        let begun = match key {
            Key::Up => nfc.look(),
            Key::Ok => nfc.be_reader(),
            _ => Ok(()),
        };
        assert_eq!(begun, Ok(()));
        for page in [[0x30, 4, 0, 0, 0, 0, 0, 0], [0xA2, 9, 0, 0, 0, 0, 0, 0], [0xA2, 2, 0, 0, 0xFF, 0xFF, 0, 0]] {
            let length = if page[0] == 0x30 { 4 } else { 8 };
            let listen = nfc::Listen { within: nfc::Cycles(0), receive: nfc::Receive::Checked };
            let frame = &frame(&page[..length]);
            let send = nfc::Send { technology: Technology::A, frame, gap: nfc::Cycles(0), listen };
            self.asked.push(nfc.step(nfc::Step::Send(send), &mut Frame::new()).map(|_| ()));
        }
    }
}

#[test]
fn what_an_app_says_to_a_card_takes_what_it_does_to_it() {
    let no_key = Err(Refusal::NotAllowed(Ban::Key));
    let mut stage = stage::<Locks>();
    stage.press(Key::Up);
    assert_eq!(stage.app().0.asked, [Ok(()), no_key, no_key]);
    stage.press(Key::Ok);
    assert_eq!(stage.app().0.asked[3..], [Ok(()), Ok(()), no_key]);
}

/// OK reads an ST25TB, some frames each time that it is woken.
#[derive(Default)]
struct Slow {
    /// It is over by the next time that anybody asks, so the app is woken at once.
    begun: u32,
    reader: Option<st25tb::Reader<st25tb::Reading>>,
    result: Option<Result<(), Trouble>>,
    refused: Option<Refusal>,
}

impl Does for Slow {
    const RIGHTS: Rights = Rights::NONE.with(Right::Card);

    fn open(_with: &mut With<'_>) -> Self {
        Self::default()
    }

    fn key(&mut self, _key: Key, with: &mut With<'_>) {
        assert_eq!(with.hardware.nfc().be_reader(), Ok(()));
        self.begun = with.now;
        self.reader = Some(st25tb::Reader::new(st25tb::Reading::default()));
    }

    fn wakes(&self) -> Option<u32> {
        (self.reader.is_some() && self.result.is_none() && self.refused.is_none()).then_some(self.begun)
    }

    fn wake(&mut self, with: &mut With<'_>) {
        let Some(reader) = &mut self.reader else { return };
        match with.hardware.nfc().run(reader) {
            Ok(false) => {}
            Ok(true) => self.result = reader.result(),
            Err(refusal) => self.refused = Some(refusal),
        }
    }
}

fn ticket() -> st25tb::Memory {
    let identity = st25tb::Identity { uid: [0xD0, 0x02, 0x1C, 0x44, 0x55, 0x66, 0x77, 1] };
    let model = st25tb::Model::St25tb04k;
    let mut memory = st25tb::Memory::new(identity, model);
    for block in 0..model.blocks() {
        memory.set(st25tb::Place::Block(block), [block, 1, 2, 3]);
    }
    memory.set(st25tb::Place::System, [0xFF; 4]);
    memory
}

fn with_ticket() -> Stage<plain::Plain<Slow>> {
    let mut stage = stage::<Slow>();
    stage.change_bench(|bench| bench.near = vec![(Technology::B, Box::new(st25tb::Chip::new(ticket())))]);
    stage
}

#[test]
fn a_reader_goes_on_between_the_keys_until_it_is_over_or_back_ends_it() {
    let mut stage = with_ticket();
    stage.press(Key::Ok);
    stage.wait(1_000);
    let slow = &stage.app().0;
    assert_eq!(slow.result, Some(Ok(())));
    assert_eq!(slow.reader.as_ref().and_then(|reader| reader.dialog().memory()), Some(&ticket()));

    let mut stage = with_ticket();
    stage.down(Key::Ok);
    stage.wait(20);
    stage.up(Key::Ok);
    stage.press(Key::Back);
    let slow = &stage.app().0;
    assert_eq!((slow.result, slow.refused), (None, Some(Refusal::NotAllowed(Ban::Key))));
}

/// OK is a card that knows one question, and gets the answer to another one ready when it is asked.
#[derive(Default)]
struct Badge {
    is_chosen: bool,
    asked: Vec<Vec<u8>>,
}

const BADGE: a::Identity = a::Identity { uid: a::Uid::Four([1, 2, 3, 4]), atqa: [0x00, 0x04], sak: 0x08 };

fn frame(bytes: &[u8]) -> Frame {
    let mut frame = Frame::new();
    frame.extend(bytes);
    frame
}

impl Does for Badge {
    const RIGHTS: Rights = Rights::NONE.with(Right::Card);

    fn open(_with: &mut With<'_>) -> Self {
        Self::default()
    }

    fn key(&mut self, _key: Key, with: &mut With<'_>) {
        let nfc = with.hardware.nfc();
        assert_eq!(nfc.prepare(&[0x30], None), Err(Refusal::NotAllowed(Ban::Key)));
        assert_eq!(nfc.be(Front::A(BADGE)), Ok(()));
        assert_eq!(nfc.prepare(&[0x30], Some(&frame(&[0xAA]))), Ok(()));
    }

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) {
        match news {
            News::Chosen => self.is_chosen = true,
            News::Field(Part::Nfc, None) => self.is_chosen = false,
            News::Frame(asked) => {
                self.asked.push(asked.bytes().to_vec());
                let answer = frame(&[!asked.bytes()[0]]);
                assert_eq!(with.hardware.nfc().prepare(asked.bytes(), Some(&answer)), Ok(()));
            }
            _ => {}
        }
    }
}

#[test]
fn a_card_has_its_answers_ready_and_learns_what_it_is_asked() {
    let mut stage = stage::<Badge>();
    assert_eq!(stage.reader_says(&Frame::short(0x26, 7)), None, "it is no card yet");
    stage.press(Key::Ok);
    assert_eq!(stage.reader_chooses(), Some(BADGE));
    assert!(stage.app().0.is_chosen && stage.app().0.asked.is_empty(), "who chooses it is nothing for the app");
    let [known, other] = [frame(&[0x30, 4]), frame(&[0x60, 1])];
    assert_eq!(stage.reader_says(&known).as_ref().map(Frame::bytes), Some(&[0xAA][..]));
    assert_eq!(stage.reader_says(&other), None, "it was not ready for this");
    assert_eq!(stage.reader_says(&other).as_ref().map(Frame::bytes), Some(&[0x9F][..]));
    assert_eq!(stage.app().0.asked, [vec![0x30, 4], vec![0x60, 1], vec![0x60, 1]]);

    assert!(stage.news(News::Field(Part::Nfc, None)));
    assert_eq!((stage.app().0.is_chosen, stage.reader_says(&known)), (false, None));
    assert_eq!(stage.reader_chooses(), Some(BADGE));
    stage.press(Key::Back);
    assert_eq!(stage.reader_says(&known), None);
}

/// An app that knows the tickets of a city.
struct Tickets;

impl App for Tickets {
    const ABOUT: oxiflipper_kit::About = common::ABOUT;
    const SCENES: &'static [Scene] = &[];
    const EXPLAINS: &'static [Family] = &[Family::St25tb];

    fn open(_file: Option<&str>, _with: &mut With<'_>) -> Self {
        Self
    }

    fn show(&self, _language: Language, show: &mut dyn FnMut(&oxiflipper_design::View<'_>)) {
        show(&common::screen(""));
    }

    fn touch(&mut self, _: oxiflipper_design::Touch, _: bool, _: &mut With<'_>) -> Change {
        Change::Stay
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }

    fn explain(file: &str, with: &mut With<'_>, tell: &mut dyn FnMut(Fact<'_>)) {
        assert_eq!(with.hardware.nfc().look(), Err(Refusal::NotAllowed(Ban::Right(Right::Card))));
        let mut start = [0; 7];
        if with.files.read(file, 0, &mut start) == Ok(7) && start == *b"ticket " {
            let name = match with.language {
                Language::English => "Trips left",
                Language::Portuguese => "Viagens",
            };
            tell(Fact::new(name, "3"));
        }
    }
}

#[test]
fn an_app_that_is_not_open_says_what_is_on_a_card() {
    let mut slot = Slot::new(oxiflipper_kit::Card::In(&[]));
    slot.choose("/ext/nfc/Bus.nfc", b"ticket of a bus");
    slot.choose("/ext/nfc/Door.nfc", b"something else");
    let of = |file| explain::<Tickets>(slot.clone(), file, Language::Portuguese);
    assert_eq!(of("/ext/nfc/Bus.nfc"), [("Viagens".to_owned(), "3".to_owned())]);
    assert!(of("/ext/nfc/Door.nfc").is_empty());
}
