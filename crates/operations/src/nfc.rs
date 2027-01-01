// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_app::{Needs, Tell};
use oxiflipper_area_nfc::{
    self as area, As, Chip, Found as Its, Held, How, Paged, Ports, Where, Work, Written,
    line::{self, Choose, Question},
};
use oxiflipper_console::Effect;
use oxiflipper_design::Text;
use oxiflipper_device::{
    Moment,
    nfc::{
        self as commands, Answer, CardTrouble, Chosen, Counter, Counters, Exchange, Has, Kind, Nfc as Antenna,
        NfcCommands, Protocol as Payloads, Run, Technology, Ultralight, Work as Asked,
    },
};
use oxiflipper_nfc::{Protocol, Scan, Trouble, blocks::Message};
use oxiflipper_ports::{Card, Clock, Files, Near, Random, Stop, Ticks};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_tags::Hearing;
use oxiflipper_ui::{Ending, Permit, Work as _};
use oxiflipper_ultralight::Outcome;

mod files;

pub use files::{CardDesk, CardWork, NfcFileDrivers, serve_nfc_files};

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
    Speaks(Scan),
    Paged(Paged),
    Chip(Chip),
    Maker(Option<Text<48>>),
    Sees(Sees),
    /// Nothing that a command says.
    Other,
}

/// What is on the back while a card is waited for.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Sees {
    #[default]
    Nobody,
    /// One that cannot be understood, or not as what was asked for.
    Another,
    /// It is being read.
    It,
}

impl Sees {
    fn of(found: &Its) -> Option<Self> {
        Some(match found {
            Its::Hearing(Hearing::Something) | Its::Place(Where::Unclear | Where::Another) => Self::Another,
            Its::Hearing(Hearing::Nothing) | Its::Place(Where::Away) => Self::Nobody,
            Its::Hearing(Hearing::Begins) | Its::Place(Where::Here) => Self::It,
            _ => return None,
        })
    }

    const fn trouble(self) -> CardTrouble {
        match self {
            Self::It => CardTrouble::Timeout,
            Self::Nobody => CardTrouble::NotPresent,
            Self::Another => CardTrouble::Protocol,
        }
    }
}

impl From<Its> for Heard {
    fn from(found: Its) -> Self {
        match found {
            Its::Speaks(_, _, scan) => Self::Speaks(scan),
            Its::Paged(_, paged) => Self::Paged(paged),
            Its::Chip(chip) => Self::Chip(chip),
            Its::Maker(name) => Self::Maker(name),
            found => Sees::of(&found).map_or(Self::Other, Self::Sees),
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
    pub near: N,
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
        let ports = Ports { files, near: &mut *near, clock, ticks: *ticks, random: *random };
        let (permit, stop, tell) = (doing.permit(), doing.stop(), &doing.tell());
        doing.go(clock, || works(&doing.work, permit, ports, stop, tell)).await;
    };
    station.serve(calls, NfcCommands::<_, H>::new(NfcDoor::new(&station, line, clock)), does).await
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
                self.kinds = kinds_of(&scan);
                Ok(())
            }
            Heard::Paged(paged) => self.turn_page(paged),
            Heard::Chip(chip) => {
                self.chip = Some(chip);
                Ok(())
            }
            Heard::Sees(sees) => {
                self.sees = sees;
                return None;
            }
            Heard::Maker(_) | Heard::Other => return None,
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
}

/// What can read a card, the one that says the most first.
fn kinds_of(scan: &Scan) -> [Option<Kind>; MOST_KINDS] {
    let mut kinds = [None; MOST_KINDS];
    for kind in scan.found().map(kind_of) {
        if !kinds.contains(&Some(kind))
            && let Some(place) = kinds.iter_mut().find(|place| place.is_none())
        {
            *place = Some(kind);
        }
    }
    kinds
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
                (self.chip, self.sees, self.since) = (None, Sees::Nobody, self.now());
                self.go_on(Stage::Chip, Work::read(As::Ultralight));
            }
            Asked::Dump(..) | Asked::Save(_) | Asked::Open(_) | Asked::Emulate(_) => {
                self.station.failed(NOT_HERE);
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
                // What is on the chip is read, and now comes what that says.
                Came::Over(Ending::Done) if self.stage == Stage::Chip => self.station.start(Nfc::Job(Work::Chip)),
                Came::Over(ending) => self.station.failed(ending),
            }
        }
        // The job waits for a card as long as it takes, and this command does not.
        let is_late = self.stage == Stage::Chip && self.now().saturating_sub(self.since) >= PATIENCE;
        is_late.then(|| Err(self.why_late()))
    }

    fn why_late(&self) -> CardTrouble {
        if self.stage == Stage::Scans { CardTrouble::Timeout } else { self.sees.trouble() }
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
        self.clock.map_or_else(Moment::default, moment)
    }
}

/// For the name of a file, which does not say the day of the week.
fn moment(clock: &dyn Clock) -> Moment {
    let now = clock.date();
    Moment {
        year: now.year,
        month: now.month,
        day: now.day,
        weekday: 1,
        hour: now.hour,
        minute: now.minute,
        second: now.second,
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
