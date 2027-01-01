// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_app::{Needs, Tell};
use oxiflipper_area_nfc::{
    self as area, As, Chip, Found as Its, Held, How, Method, Paged, Ports, Risk, Room, Secret, Source, Unlocked, Wants,
    Where, Work, Written,
    line::{self, Choose, Question},
};
use oxiflipper_console::Effect;
use oxiflipper_design::{Line, Text};
use oxiflipper_device::{
    Moment,
    nfc::{
        self as commands, Answer, CardKey, CardTrouble, Chosen, Counter, Counters, Exchange, Has, Kind, Nfc as Antenna,
        NfcCommands, NotLoaded, Place, Protocol as Payloads, Run, Technology, Ultralight, Work as Asked,
    },
};
use oxiflipper_nfc::{Protocol, Scan, Trouble, blocks::Message};
use oxiflipper_ports::{Card, Clock, Files, Near, Random, Stop, Ticks};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_tags::Hearing;
use oxiflipper_ui::{Ending, Language, Permit, Work as _};
use oxiflipper_ultralight::Outcome;

use crate::{
    Calls, Takes, keep,
    station::{self, Came, Does, Fact},
};

type Station<'s> = station::Station<'s, Nfc, Heard>;

/// How long a card can say nothing new before a command that waits for none gives up, in milliseconds.
const PATIENCE: u64 = 2_000;
/// The most kinds that a card is at once.
const MOST_KINDS: usize = 8;

/// What is done for a command with a card.
#[allow(clippy::large_enum_variant, reason = "there is only one, and no heap for it")]
enum Nfc {
    Job(Work),
    /// The questions of the command, for as long as it wants the field.
    Talk,
}

impl Does for Nfc {
    fn effect(&self) -> Effect {
        match self {
            Self::Job(work) => work.effect(),
            // Nobody knows what the bytes do to the card.
            Self::Talk => Effect::WritesTag,
        }
    }
}

/// What a command takes of what a job finds.
#[derive(Clone)]
#[allow(clippy::large_enum_variant, reason = "it is looked at at once, and there is no heap for it")]
enum Heard {
    Card(area::Kind),
    Speaks(Scan),
    Paged(Paged),
    /// The card has to be told this.
    Prepared(Secret, Risk),
    Unlocked(Unlocked),
    Chip(Chip),
    Room(Room),
    Maker(Option<Text<48>>),
    Saved,
    Sees(Sees),
    /// Nothing that a command says.
    Other,
}

/// What is on the back while a card is waited for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sees {
    Nobody,
    /// One that cannot be understood, or not as what was asked for.
    Another,
    /// It is being read.
    It,
}

impl From<Its> for Heard {
    fn from(found: Its) -> Self {
        match found {
            Its::Card(card) => Self::Card(card.kind),
            Its::Speaks(_, _, scan) => Self::Speaks(scan),
            Its::Paged(_, paged) => Self::Paged(paged),
            Its::Prepared { secret, risk } => Self::Prepared(secret, risk),
            Its::Unlocked(unlocked) => Self::Unlocked(unlocked),
            Its::Chip(chip) => Self::Chip(chip),
            Its::Room(room) => Self::Room(room),
            Its::Maker(name) => Self::Maker(name),
            Its::Saved { .. } => Self::Saved,
            Its::Hearing(Hearing::Something) | Its::Place(Where::Unclear | Where::Another) => Self::Sees(Sees::Another),
            Its::Hearing(Hearing::Nothing) | Its::Place(Where::Away) => Self::Sees(Sees::Nobody),
            Its::Hearing(Hearing::Begins) | Its::Place(Where::Here) => Self::Sees(Sees::It),
            _ => Self::Other,
        }
    }
}

impl From<Its> for Fact<Heard> {
    fn from(found: Its) -> Self {
        Self::Found(found.into())
    }
}

/// What a job of these commands gets from the device.
pub struct NfcDrivers<'d, N: Near> {
    pub card: &'d dyn Card,
    pub near: &'d mut N,
    pub random: &'d dyn Random,
    pub clock: &'d dyn Clock,
    pub ticks: &'d dyn Ticks,
}

/// The most that a command was let do, as its job hears it.
type Permits<'p> = Option<&'p Permit>;

/// The line of another part of these commands never comes.
const NOT_HERE: Ending = Ending::Failed(ProblemCode::Unsupported);

/// The commands that say to a card what the person types, and the one with only the field, for as long as this is there.
/// Without drivers they only read a line.
pub async fn serve_nfc<N: Near>(calls: &Calls, drivers: Option<NfcDrivers<'_, N>>) -> ! {
    let line = line::Line::new();
    let works =
        async |work: &Nfc, permit: Permits<'_>, ports: Ports<'_, &mut N>, stop: &Stop, tell: &Tell<'_, Its>| match work
        {
            Nfc::Talk => area::converse(&line, permit, ports, stop, tell).await,
            Nfc::Job(Work::Field) => area::typed_field(ports, stop, tell).await,
            Nfc::Job(_) => NOT_HERE,
        };
    serve::<N, commands::Talks>(calls, drivers, &line, works).await
}

/// The same for the one that asks any card for all that it is.
pub async fn serve_nfc_scan<N: Near>(calls: &Calls, drivers: Option<NfcDrivers<'_, N>>) -> ! {
    let works = async |work: &Nfc, _: Permits<'_>, ports: Ports<'_, &mut N>, stop: &Stop, tell: &Tell<'_, Its>| {
        let Nfc::Job(Work::Scan { seconds }) = work else { return NOT_HERE };
        area::typed_scan(*seconds, ports, stop, tell).await
    };
    serve::<N, commands::Scans>(calls, drivers, &line::Line::new(), works).await
}

/// The same for `mfu`, which knows the pages of a card. The card that it reads is here and not where the screens have theirs,
/// which stays as it is.
pub async fn serve_nfc_pages<N: Near>(calls: &Calls, drivers: Option<NfcDrivers<'_, N>>) -> ! {
    let mut held = Held::default();
    let works = async |work: &Nfc, permit: Permits<'_>, ports: Ports<'_, &mut N>, stop: &Stop, tell: &Tell<'_, Its>| {
        let Nfc::Job(work) = work else { return NOT_HERE };
        area::typed_pages(work, permit, ports, &mut held, stop, tell).await
    };
    serve::<N, commands::Pages>(calls, drivers, &line::Line::new(), works).await
}

async fn serve<N: Near, H: Has>(
    calls: &Calls,
    mut drivers: Option<NfcDrivers<'_, N>>,
    line: &line::Line,
    mut works: impl AsyncFnMut(&Nfc, Permits<'_>, Ports<'_, &mut N>, &Stop, &Tell<'_, Its>) -> Ending,
) -> ! {
    let station = Station::new(&calls.turns);
    let clock = drivers.as_ref().map(|drivers| drivers.clock);
    let does = async |doing: &station::Doing<'_, Nfc, Heard>| {
        let Some(NfcDrivers { card, near, random, clock, ticks }) = &mut drivers else { return };
        let (files, clock) = (Files::new(*card), *clock);
        let ports = Ports { files, near: &mut **near, clock, ticks: *ticks, random: *random };
        let (permit, stop, tell) = (doing.permit(), doing.stop(), &doing.tell());
        doing.go(clock, || works(&doing.work, permit, ports, stop, tell)).await;
    };
    station.serve(calls, NfcCommands::<_, H>::new(NfcDoor::new(&station, line, clock)), does).await
}

/// One work with the card in hand, for a command that goes on with that card in the next one.
pub struct CardWork<'w> {
    pub work: &'w Work,
    pub permit: Option<&'w Permit>,
    pub held: &'w mut Held,
    pub stop: &'w Stop,
    pub tell: &'w Tell<'w, Its>,
}

/// Does what is asked with a card and its file: see [`typed`](area::parts::typed). The code of that is in more than one
/// file, and there is room for one of them beside the command.
pub trait CardWorks {
    fn perform(&mut self, one: CardWork<'_>) -> impl Future<Output = Ending>;
}

/// What the commands with a card and its file get from the device.
pub struct NfcFileDrivers<'d, W> {
    pub card: &'d dyn Card,
    pub clock: &'d dyn Clock,
    pub works: W,
}

/// The same for those that put a card in a file, and act as the one in a file.
pub async fn serve_nfc_files<W: CardWorks>(calls: &Calls, mut drivers: Option<NfcFileDrivers<'_, W>>) -> ! {
    let station = Station::new(&calls.turns);
    let line = line::Line::new();
    let clock = drivers.as_ref().map(|drivers| drivers.clock);
    let mut held = Held::default();
    let does = async |doing: &station::Doing<'_, Nfc, Heard>| {
        let Some(NfcFileDrivers { card, clock, works }) = &mut drivers else { return };
        let Nfc::Job(work) = &doing.work else { return };
        let (permit, stop, tell) = (doing.permit(), doing.stop(), &doing.tell());
        let held = &mut held;
        if let Work::Room { path } = work {
            return doing.go(*clock, || area::typed_room(path.as_str(), Files::new(*card), tell)).await;
        }
        doing.go(*clock, || works.perform(CardWork { work, permit, held, stop, tell })).await;
    };
    station.serve(calls, NfcCommands::<_, commands::WithFiles>::new(NfcDoor::new(&station, &line, clock)), does).await
}

/// What goes on for the command.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Nothing that comes to an end by itself.
    Free,
    Scans,
    /// One question after the other. The field stays on between them.
    Talks,
    Page {
        writes: bool,
    },
    /// All of an Ultralight, and then what is on its chip.
    Chip,
    Reads(Option<Secret>),
    /// Whether a password is needed at all.
    Prepares,
    Opens,
}

/// The antenna for cards of 13.56 MHz, as the commands ask for it.
struct NfcDoor<'s> {
    station: &'s Station<'s>,
    line: &'s line::Line,
    /// None where a line is only read.
    clock: Option<&'s dyn Clock>,
    stage: Stage,
    kinds: [Option<Kind>; MOST_KINDS],
    answer: Option<line::Answer>,
    /// The checksum of the answer is not for whoever asked.
    hides_check: bool,
    page: [u8; 4],
    chip: Option<Chip>,
    /// What the card is told when it is known that it wants that.
    ready: Option<(Secret, Risk)>,
    /// What [`Asked::Emulate`] is.
    path: Option<Line>,
    sees: Sees,
    /// When a card was looked for, or said something new.
    since: u64,
}

impl<'s> NfcDoor<'s> {
    const fn new(station: &'s Station<'s>, line: &'s line::Line, clock: Option<&'s dyn Clock>) -> Self {
        Self {
            station,
            line,
            clock,
            stage: Stage::Free,
            kinds: [None; MOST_KINDS],
            answer: None,
            hides_check: false,
            page: [0; 4],
            chip: None,
            ready: None,
            path: None,
            sees: Sees::Nobody,
            since: 0,
        }
    }

    fn now(&self) -> u64 {
        self.clock.map_or(0, Clock::now)
    }

    /// The job before is over.
    fn go_on(&mut self, stage: Stage, work: Work) {
        self.stage = stage;
        self.station.start(Nfc::Job(work));
    }

    fn read(&mut self, stage: Stage, ways: As) {
        (self.sees, self.since) = (Sees::Nobody, self.now());
        self.go_on(stage, Work::read(ways));
    }

    /// Asks the card, and goes on with the job that has it when there is one.
    async fn say(&mut self, question: Question) {
        if self.stage != Stage::Talks || !self.station.goes_on() {
            self.station.finish().await;
            self.stage = Stage::Talks;
            self.station.start(Nfc::Talk);
        }
        self.answer = None;
        self.line.ask(question);
    }

    /// Does what needs no card, and says the last thing that it found.
    async fn ask(&mut self, work: Work) -> Result<Heard, Ending> {
        self.station.finish().await;
        self.go_on(Stage::Free, work);
        let mut last = Heard::Other;
        loop {
            match self.station.news().await {
                Came::Fact(heard) if !matches!(heard, Heard::Other) => last = heard,
                Came::Fact(_) | Came::Progress(_) => {}
                Came::Over(Ending::Done) => return Ok(last),
                Came::Over(ending) => return Err(ending),
            }
        }
    }

    fn hear(&mut self, heard: Heard) -> Option<Result<(), CardTrouble>> {
        Some(match heard {
            Heard::Speaks(scan) => {
                self.kinds = [None; MOST_KINDS];
                for kind in scan.found().map(kind_of) {
                    if !self.kinds.contains(&Some(kind))
                        && let Some(place) = self.kinds.iter_mut().find(|place| place.is_none())
                    {
                        *place = Some(kind);
                    }
                }
                Ok(())
            }
            Heard::Paged(paged) => self.turn_page(paged),
            Heard::Chip(chip) => {
                self.chip = Some(chip);
                Ok(())
            }
            Heard::Unlocked(unlocked) => match unlocked {
                Unlocked::All { .. } | Unlocked::Some { .. } | Unlocked::Shown(_) | Unlocked::Already => Ok(()),
                // Nothing of such a card is behind a password, so all of it was read.
                Unlocked::NoPassword if self.stage == Stage::Prepares => Ok(()),
                Unlocked::Wrong | Unlocked::NoPassword => Err(CardTrouble::Refused),
                Unlocked::Nobody => Err(CardTrouble::NotPresent),
                Unlocked::Another | Unlocked::Risky => Err(CardTrouble::Protocol),
            },
            Heard::Prepared(secret, risk) => {
                self.ready = Some((secret, risk));
                return None;
            }
            Heard::Sees(sees) => {
                self.sees = sees;
                return None;
            }
            Heard::Card(_) | Heard::Room(_) | Heard::Maker(_) | Heard::Saved | Heard::Other => return None,
        })
    }

    fn turn_page(&mut self, paged: Paged) -> Result<(), CardTrouble> {
        let writes = self.stage == (Stage::Page { writes: true });
        match paged {
            Paged::Over(Outcome::Read(page)) => {
                self.page = page;
                Ok(())
            }
            Paged::Over(Outcome::Same | Outcome::Written(_)) if writes => Ok(()),
            // Nobody but the card knows what is on a page that it never shows.
            Paged::Over(Outcome::Password | Outcome::Hidden) => Err(CardTrouble::Refused),
            Paged::Nobody => Err(CardTrouble::NotPresent),
            Paged::Over(_) | Paged::Another | Paged::OtherKind | Paged::Unclear => Err(CardTrouble::Protocol),
        }
    }

    /// The job did all that it was there for. Says how the work ended when there is nothing more to do.
    fn is_over(&mut self) -> Option<Result<(), CardTrouble>> {
        match self.stage {
            Stage::Chip => {
                self.station.start(Nfc::Job(Work::Chip));
                None
            }
            Stage::Reads(None) => Some(Ok(())),
            Stage::Reads(Some(secret)) => {
                self.ready = None;
                self.go_on(Stage::Prepares, Work::Prepare { method: Method::Typed(secret), of: Wants::Hand });
                None
            }
            Stage::Prepares => {
                let (secret, risk) = self.ready.take()?;
                self.go_on(Stage::Opens, Work::Unlock { secret, risk, of: Wants::Hand, path: None });
                None
            }
            Stage::Free | Stage::Scans | Stage::Talks | Stage::Page { .. } | Stage::Opens => None,
        }
    }
}

/// What a card is for a command. Those that this firmware does not read are what they stand on.
const fn kind_of(protocol: Protocol) -> Kind {
    match protocol {
        Protocol::Iso14443_3a | Protocol::Classic => Kind::Iso14443_3a,
        Protocol::Iso14443_3b => Kind::Iso14443_3b,
        Protocol::Iso14443_4a | Protocol::Plus => Kind::Iso14443_4a,
        Protocol::Iso14443_4b => Kind::Iso14443_4b,
        Protocol::Iso15693_3 => Kind::Iso15693_3,
        Protocol::Felica => Kind::Felica,
        Protocol::Ultralight => Kind::Ultralight,
        Protocol::Desfire => Kind::Desfire,
        Protocol::Slix => Kind::Slix,
        Protocol::St25tb => Kind::St25tb,
        Protocol::Ntag4xx => Kind::Ntag4xx,
        Protocol::Type4 => Kind::Type4,
        Protocol::Emv => Kind::Emv,
    }
}

/// The same for a card of a file. None is for one that the device cannot be.
const fn kind_in_file(kind: area::Kind) -> Option<Kind> {
    Some(match kind {
        area::Kind::Classic(_) => return None,
        area::Kind::Plus(_) | area::Kind::A { has_blocks: true } => Kind::Iso14443_4a,
        area::Kind::A { has_blocks: false } => Kind::Iso14443_3a,
        area::Kind::B { has_blocks: true } => Kind::Iso14443_4b,
        area::Kind::B { has_blocks: false } => Kind::Iso14443_3b,
        area::Kind::V => Kind::Iso15693_3,
        area::Kind::Ultralight { .. } => Kind::Ultralight,
        area::Kind::Ntag4xx(_) => Kind::Ntag4xx,
        area::Kind::Desfire { .. } => Kind::Desfire,
        area::Kind::Slix(_) => Kind::Slix,
        area::Kind::Felica(_) => Kind::Felica,
        area::Kind::St25tb(_) => Kind::St25tb,
        area::Kind::Type4 => Kind::Type4,
        area::Kind::Bank => Kind::Emv,
    })
}

const fn ways_of(kind: Kind) -> As {
    match kind {
        Kind::Iso14443_3a => As::A,
        Kind::Iso14443_3b => As::B,
        Kind::Iso14443_4a => As::BlocksA,
        Kind::Iso14443_4b => As::BlocksB,
        Kind::Iso15693_3 => As::V,
        Kind::Felica => As::Felica,
        Kind::Ultralight => As::Ultralight,
        Kind::Desfire => As::Desfire,
        Kind::Slix => As::Slix,
        Kind::St25tb => As::St25tb,
        Kind::Ntag4xx => As::Ntag4xx,
        Kind::Type4 => As::Type4,
        Kind::Emv => As::Bank,
    }
}

const fn how_of(protocol: Payloads) -> How {
    match protocol {
        Payloads::Iso14443_4a => How::BlocksA,
        Payloads::Iso14443_4b => How::BlocksB,
        Payloads::Iso15693_3 => How::FramesV,
    }
}

fn message(bytes: &[u8]) -> Message {
    let mut message = Message::new();
    message.extend(bytes);
    message
}

/// Why there is no good answer. Most answers of type A have no checksum, so theirs is never missed.
fn trouble_of(question: How, answer: &line::Answer) -> Result<(), CardTrouble> {
    let has_blocks = matches!(question, How::BlocksA | How::BlocksB);
    match answer.result {
        Ok(()) if !answer.is_checked && question != How::FramesA => Err(CardTrouble::WrongCheck),
        Ok(()) => Ok(()),
        Err(Trouble::Silent) => Err(CardTrouble::Timeout),
        Err(Trouble::Gone | Trouble::OtherCard) => Err(CardTrouble::NotPresent),
        Err(Trouble::Damaged) if has_blocks => Err(CardTrouble::WrongCheck),
        Err(Trouble::Damaged | Trouble::Unexpected | Trouble::TooLong | Trouble::OtherKind) => {
            Err(CardTrouble::Protocol)
        }
    }
}

fn chosen(card: line::Chosen) -> Chosen {
    match card {
        line::Chosen::A(card) => {
            let bytes = card.uid.bytes();
            let mut uid = [0; 10];
            uid.iter_mut().zip(bytes).for_each(|(place, byte)| *place = *byte);
            let [high, low] = card.atqa;
            Chosen::A { uid, uid_size: bytes.len(), atqa: [low, high], sak: card.sak }
        }
        line::Chosen::B(card) => {
            let [bit_rate, frame, wait] = card.protocol;
            Chosen::B {
                uid: card.uid,
                bit_rate,
                protocol: frame & 15,
                max_frame: frame >> 4,
                options: wait & 3,
                application: wait >> 2 & 3,
                wait: wait >> 4,
            }
        }
        line::Chosen::V(uid) => Chosen::V { uid },
        line::Chosen::F(card) => Chosen::F { idm: card.idm, pmm: card.pmm },
    }
}

impl Antenna for NfcDoor<'_> {
    /// Who has it says so when the command asks for it.
    fn is_busy(&self) -> bool {
        false
    }

    async fn start(&mut self, work: Asked<'_>) {
        self.hides_check = false;
        match work {
            Asked::Exchange(Exchange { technology, selects, adds_check, waits, bytes }) => {
                let how = match technology {
                    Technology::A => How::FramesA,
                    Technology::B => How::FramesB,
                    Technology::V => How::FramesV,
                    Technology::F => How::FramesF,
                };
                let choose = if selects { Choose::Again } else { Choose::Never };
                return self
                    .say(Question { how, choose, adds_check, within: waits, bytes: Some(message(bytes)) })
                    .await;
            }
            Asked::Detect(protocol) => {
                let how = how_of(protocol);
                let question = Question { how, choose: Choose::Once, adds_check: false, within: None, bytes: None };
                return self.say(question).await;
            }
            Asked::Send(protocol, bytes) => {
                let how = how_of(protocol);
                self.hides_check = how == How::FramesV;
                let bytes = Some(message(bytes));
                let adds_check = self.hides_check;
                return self.say(Question { how, choose: Choose::Once, adds_check, within: None, bytes }).await;
            }
            _ => {}
        }
        self.station.finish().await;
        match work {
            Asked::Field => self.go_on(Stage::Free, Work::Field),
            Asked::Scan => {
                (self.kinds, self.sees) = ([None; MOST_KINDS], Sees::Nobody);
                self.go_on(Stage::Scans, Work::Scan { seconds: 0 });
            }
            Asked::ReadPage(page) => {
                self.go_on(Stage::Page { writes: false }, Work::Page { page, write: None, seconds: 1 });
            }
            Asked::WritePage(page, bytes) => {
                // Whoever types a number of a page and what goes there wants just that.
                let write = Some(Written { bytes, password: None, for_good: true, over: None });
                self.go_on(Stage::Page { writes: true }, Work::Page { page, write, seconds: 1 });
            }
            Asked::ReadUltralight => {
                self.chip = None;
                self.read(Stage::Chip, As::Ultralight);
            }
            Asked::Dump(kind, key) => {
                // All of another card is read without one.
                let key = key.filter(|_| matches!(kind, Kind::Ultralight | Kind::Slix | Kind::Felica));
                let secret = key.map(|key| match key {
                    CardKey::Password(password) => Secret::Password(password),
                    CardKey::Des(key) => Secret::Key(key),
                });
                self.read(Stage::Reads(secret), ways_of(kind));
            }
            Asked::Emulate => {
                if let Some(path) = self.path.clone() {
                    let work = Work::Use { of: Source::File(path), language: Language::English, seconds: 0 };
                    self.go_on(Stage::Free, work);
                }
            }
            Asked::Exchange(_) | Asked::Detect(_) | Asked::Send(..) => {}
        }
    }

    fn ended(&mut self) -> Option<Result<(), CardTrouble>> {
        if self.stage == Stage::Talks
            && let Some((how, answer)) = self.line.take_answer()
        {
            let ended = trouble_of(how, &answer);
            self.answer = Some(answer);
            return Some(ended);
        }
        while let Some(came) = self.station.look() {
            match came {
                Came::Fact(heard) => {
                    self.since = self.now();
                    if let Some(ended) = self.hear(heard) {
                        return Some(ended);
                    }
                }
                Came::Progress(_) => (self.sees, self.since) = (Sees::It, self.now()),
                Came::Over(Ending::Done) => {
                    if let Some(ended) = self.is_over() {
                        return Some(ended);
                    }
                }
                Came::Over(ending) => self.station.failed(ending),
            }
        }
        // The job waits for a card as long as it takes, and this command does not.
        let is_late = self.stage == Stage::Chip && self.now().saturating_sub(self.since) >= PATIENCE;
        is_late.then(|| Err(self.why_late()))
    }

    fn why_late(&self) -> CardTrouble {
        match (self.stage, self.sees) {
            (Stage::Scans, _) | (_, Sees::It) => CardTrouble::Timeout,
            (_, Sees::Nobody) => CardTrouble::NotPresent,
            (_, Sees::Another) => CardTrouble::Protocol,
        }
    }

    async fn stop(&mut self) {
        self.stage = Stage::Free;
        self.station.finish().await;
    }

    fn found(&self, number: usize) -> Option<Kind> {
        *self.kinds.get(number)?
    }

    fn answer(&self) -> Answer<'_> {
        let Some(answer) = &self.answer else { return Answer { card: None, check: None, bytes: &[] } };
        let bytes: &[u8] = &answer.bytes;
        let hidden = if self.hides_check && answer.is_checked { 2 } else { 0 };
        let bytes = bytes.get(..bytes.len().saturating_sub(hidden)).unwrap_or_default();
        Answer { card: answer.card.map(chosen), check: answer.check, bytes }
    }

    fn page(&self) -> [u8; 4] {
        self.page
    }

    fn ultralight(&self) -> Option<Ultralight<'_>> {
        let chip = self.chip.as_ref()?;
        let [high, low] = chip.atqa;
        Some(Ultralight {
            name: chip.model.name(),
            uid: chip.uid.bytes(),
            atqa: [low, high],
            sak: chip.sak,
            pages: chip.pages,
            read: chip.read,
            page_count: chip.total,
            counters: core::array::from_fn(|at| Counter {
                count: chip.counters[at].unwrap_or(0),
                tearing: chip.tearing[at],
            }),
            has_counters: match chip.model.counters() {
                _ if chip.counters == [None; 3] => Counters::None,
                oxiflipper_ultralight::Counters::None => Counters::None,
                oxiflipper_ultralight::Counters::Readings => Counters::One,
                oxiflipper_ultralight::Counters::Three => Counters::All,
            },
            signature: chip.signature.as_ref(),
            version: chip.version,
        })
    }

    async fn maker(&mut self, number: u8, into: &mut [u8]) -> Option<usize> {
        match self.ask(Work::Maker { code: number }).await {
            Ok(Heard::Maker(name)) => name.map(|name| keep(name.as_str(), into)),
            _ => None,
        }
    }

    fn time(&self) -> Moment {
        let Some(now) = self.clock.map(Clock::date) else { return Moment::default() };
        Moment {
            year: now.year,
            month: now.month,
            day: now.day,
            // No name of a file has it.
            weekday: 1,
            hour: now.hour,
            minute: now.minute,
            second: now.second,
        }
    }

    async fn place(&mut self, path: &str) -> Place {
        let Some(path) = Line::whole(path) else { return Place::NoFolder };
        match self.ask(Work::Room { path }).await {
            Ok(Heard::Room(Room::Free)) => Place::Free,
            Ok(Heard::Room(Room::Taken)) => Place::Taken,
            Ok(_) => Place::NoFolder,
            Err(ending) => {
                self.station.failed(ending);
                Place::NoFolder
            }
        }
    }

    async fn save(&mut self, path: &str) -> bool {
        let Some(path) = Line::whole(path) else { return false };
        match self.ask(Work::Store { path, new: None, is_numbered: false }).await {
            Ok(heard) => matches!(heard, Heard::Saved),
            Err(ending) => {
                self.station.failed(ending);
                false
            }
        }
    }

    async fn load(&mut self, path: &str) -> Result<Kind, NotLoaded> {
        self.path = Some(Line::whole(path).ok_or(NotLoaded::NoFile)?);
        let Some(path) = self.path.clone() else { return Err(NotLoaded::NoFile) };
        match self.ask(Work::Open { path }).await {
            Ok(Heard::Card(kind)) => kind_in_file(kind).ok_or(NotLoaded::BadFile),
            Err(Ending::Failed(ProblemCode::NotFound | ProblemCode::NoCard)) => Err(NotLoaded::NoFile),
            _ => Err(NotLoaded::BadFile),
        }
    }
}

impl<N: Antenna, H: Has> Takes for NfcCommands<N, H> {
    fn needs(run: &Run) -> Option<Needs> {
        match run {
            Run::Fails { .. } => None,
            _ => Some(Needs::NFC),
        }
    }

    fn goes_on(run: &Run) -> bool {
        matches!(run, Run::Raw { .. })
    }
}
