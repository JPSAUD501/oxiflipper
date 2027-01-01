// SPDX-License-Identifier: GPL-3.0-only

//! What a person meets when the card is not there, is not read, is full or refuses to be written. Every area says it with
//! these screens and these words, and has none of its own.

use oxiflipper_design::{
    Act, Action, Content, Details, Fact, Icon, Key, Line, Message, Picture, Scroll, Signal, Touch, View,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_stays::Stays;
use oxiflipper_storage::Error;

use crate::{
    app::{Change, Nature, Says},
    area::{Card, Errand, Kinds, Route, Spot, Thing, Title},
    shown::Shown,
    words::{Both, Language, Words, card, common},
};

/// How the card is, as whoever has it says with [`Shell::sd_card`](crate::Shell::sd_card).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SdCard {
    Missing,
    /// It went in, or the device started, and nobody knows it yet.
    Reading,
    Ready {
        /// What tells it from another one.
        serial: u32,
        has_trash: bool,
    },
    Bad(BadCard),
}

/// The step at which a card could not be read.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum BadCard {
    Start,
    Read,
    FileSystem,
}

/// Why an area cannot go on with the card.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum CardProblem {
    /// It is not there, or it is not read. Which one is for the card to say, and it goes on by itself once it is.
    Unusable,
    /// How many bytes more it takes, when somebody knows.
    Full(Option<u64>),
    FolderFull,
    /// It lets itself be read and not be written.
    Locked,
    /// A file of somebody else has the name of the one that keeps what is saved safe.
    Blocked,
    /// Something else has the file, such as a computer that it is lent to as a disk.
    InUse,
}

/// What a work fails with when the card gave this. An area that knows more of it, such as what a name that is taken means
/// there, says that itself.
pub const fn card_code(error: Error) -> ProblemCode {
    match error {
        Error::Gone => ProblemCode::NoCard,
        Error::Unknown | Error::Corrupt | Error::Damaged => ProblemCode::CardUnreadable,
        Error::Full => ProblemCode::Full,
        Error::FolderFull => ProblemCode::FolderFull,
        Error::NoLog => ProblemCode::InTheWay,
        Error::NotFound | Error::NotAFolder | Error::IsAFolder | Error::BadName => ProblemCode::NotFound,
        Error::Exists => ProblemCode::Exists,
        Error::Changed => ProblemCode::Changed,
        Error::Protected => ProblemCode::Protected,
        Error::Locked => ProblemCode::CardLocked,
        Error::InUse => ProblemCode::FileInUse,
        Error::Unfinished => ProblemCode::Busy,
        Error::NotEmpty | Error::Inside | Error::TooLarge => ProblemCode::Failed,
    }
}

/// What an area gives as [`Step::Card`](crate::Step::Card). Its screen comes over that of the area, which is as it was
/// when it goes: a work that reads begins again, and one that writes waits for a key.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct CardTrouble {
    pub(crate) problem: CardProblem,
    title: Option<Title>,
    put_one_in: Option<Words>,
    folder: Line,
}

impl From<CardProblem> for CardTrouble {
    fn from(problem: CardProblem) -> Self {
        Self { problem, title: None, put_one_in: None, folder: Line::default() }
    }
}

impl CardTrouble {
    /// There is none when the problem is about something else than the card.
    pub fn of(code: ProblemCode) -> Option<Self> {
        let problem = match code {
            ProblemCode::NoCard | ProblemCode::CardUnreadable => CardProblem::Unusable,
            ProblemCode::Full => CardProblem::Full(None),
            ProblemCode::FolderFull => CardProblem::FolderFull,
            ProblemCode::CardLocked => CardProblem::Locked,
            ProblemCode::InTheWay => CardProblem::Blocked,
            ProblemCode::FileInUse => CardProblem::InUse,
            _ => return None,
        };
        Some(problem.into())
    }

    /// How many bytes more it takes, which a card that is full says.
    pub fn lacking(self, bytes: u64) -> Self {
        Self { problem: CardProblem::Full(Some(bytes)), ..self }
    }

    /// What the screen is about, when that is not the area itself.
    pub fn titled(self, title: Title) -> Self {
        Self { title: Some(title), ..self }
    }

    /// Why to put a card in, when the area knows better than "to save things".
    pub fn saying(self, put_one_in: Both) -> Self {
        Self { put_one_in: Some(put_one_in.into()), ..self }
    }

    /// The folder that is full, or where to make room.
    pub fn at(self, folder: Line) -> Self {
        Self { folder, ..self }
    }
}

pub(crate) const READING: Both = Both("Reading the SD card", "Lendo o cartão SD");
const STEP: Both = Both("What failed", "O que falhou");
const START: Both = Both("Start", "Início");
const READ: Both = Both("Read", "Leitura");
const FILE_SYSTEM: Both = Both("File system", "Formato");
const FORMAT: Both = Both("Format", "Formatar");
const TRASH: Both = Both("Open trash", "Abrir lixeira");
const EMPTY_IT: Both = Both("Empty the trash", "Esvazie a lixeira");
const FILES: Both = Both("Files", "Arquivos");
const FOLDER_FULL: Both = Both("The folder is full", "A pasta está cheia");
const DELETE_IN_IT: Both = Both("Delete something in it first", "Apague algo dela antes");
const BLOCKED: Both = Both("A file is in the way", "Um arquivo atrapalha");
const DELETE_IT: Both = Both("Delete OXIFLIP.LOG to save again", "Apague OXIFLIP.LOG para salvar");
const IN_USE: Both = Both("This file is in use", "Este arquivo está em uso");
const COMPUTER_MAY: Both = Both("A computer may have it", "Pode estar no PC");
const DELETE: Both = Both("Delete", "Apagar");

const IN_THE_WAY: &str = "OXIFLIP.LOG";
const FORMAT_PAGE: &str = "settings.card.format";
const TRASH_PAGE: &str = "files.trash";
const FILES_PAGE: &str = "files.list";

/// What is on the display in the place of the area.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Looks {
    Missing,
    Gone,
    Reading,
    Bad(Option<BadCard>),
    Full(Option<u64>),
    FolderFull,
    Locked,
    Blocked,
    InUse,
}

/// What a key leads to.
#[derive(Clone, Copy)]
enum Lead {
    Page(Both, &'static str),
    Again,
    Delete,
    Details(BadCard),
}

/// What came of a key.
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the path in")]
pub(crate) enum Next {
    Here(Change),
    /// The person does without the card.
    Leaves,
    Goes(Route),
    /// The area does again what did not work.
    Again,
}

/// The screen over that of an area.
#[derive(Stays)]
pub struct Stand {
    pub trouble: CardTrouble,
    /// There was a card when the work began.
    pub was_there: bool,
    /// What failed is open, for the person who wants to know.
    details: Option<BadCard>,
    /// Where the last key was to lead did not open.
    refused: Option<ProblemCode>,
}

impl Stand {
    pub fn new(trouble: CardTrouble, was_there: bool) -> Self {
        Self { trouble, was_there, details: None, refused: None }
    }

    /// The card is another now. It says whether that is another picture.
    pub fn hear(&mut self, before: Option<SdCard>, now: SdCard) -> bool {
        let looked = self.looks(before);
        if now == SdCard::Missing {
            // Whatever was wrong with the card went with it.
            (self.trouble.problem, self.was_there) = (CardProblem::Unusable, self.was_there || before != Some(now));
        }
        let is_other = self.looks(Some(now)) != looked;
        if is_other {
            (self.details, self.refused) = (None, None);
        }
        is_other
    }

    pub fn refuse(&mut self, code: ProblemCode) {
        self.refused = Some(code);
    }

    fn looks(&self, card: Option<SdCard>) -> Looks {
        match self.trouble.problem {
            CardProblem::Unusable => match card {
                None | Some(SdCard::Missing) if self.was_there => Looks::Gone,
                None | Some(SdCard::Missing) => Looks::Missing,
                Some(SdCard::Reading) => Looks::Reading,
                Some(SdCard::Bad(step)) => Looks::Bad(Some(step)),
                Some(SdCard::Ready { .. }) => Looks::Bad(None),
            },
            CardProblem::Full(bytes) => Looks::Full(bytes),
            CardProblem::FolderFull => Looks::FolderFull,
            CardProblem::Locked => Looks::Locked,
            CardProblem::Blocked => Looks::Blocked,
            CardProblem::InUse => Looks::InUse,
        }
    }

    /// What OK and Down do. A page that this device does not have yet has no key.
    fn leads(&self, card: Option<SdCard>, cards: &[&Card]) -> [Option<Lead>; 2] {
        let page = |words, screen: &'static str| {
            let (area, name) = screen.split_once('.')?;
            let has = |card: &&Card| card.name == area && card.entries.iter().any(|entry| entry.name == name);
            cards.iter().any(has).then_some(Lead::Page(words, screen))
        };
        let files = page(FILES, FILES_PAGE);
        let has_trash = matches!(card, Some(SdCard::Ready { has_trash: true, .. }));
        match self.looks(card) {
            Looks::Missing | Looks::Gone | Looks::Reading => [None, None],
            Looks::Bad(step) => [page(FORMAT, FORMAT_PAGE), step.map(Lead::Details)],
            Looks::Full(_) => [page(TRASH, TRASH_PAGE).filter(|_| has_trash).or(files), None],
            Looks::FolderFull => [files, None],
            Looks::Locked | Looks::InUse => [Some(Lead::Again), None],
            Looks::Blocked => [Some(Lead::Delete), files],
        }
    }

    pub fn nature(&self, card: Option<SdCard>) -> Nature {
        let says = match self.looks(card) {
            _ if self.details.is_some() => Says::Nothing,
            Looks::Missing | Looks::Reading => Says::Nothing,
            Looks::Gone => Says::Signal(Signal::Attention),
            Looks::Bad(_) | Looks::Full(_) | Looks::FolderFull | Looks::Locked | Looks::Blocked | Looks::InUse => {
                Says::Signal(Signal::Failed)
            }
        };
        Nature { says, ..Nature::STILL }
    }

    #[inline(never)]
    pub fn show(&self, to: &mut Shown<'_>, area: &Card, card: Option<SdCard>, cards: &[&Card], language: Language) {
        let say = |words: Both| words.of(language);
        let to = &mut to.of("sdcard");
        if let Some(step) = self.details {
            let step = match step {
                BadCard::Start => START,
                BadCard::Read => READ,
                BadCard::FileSystem => FILE_SYSTEM,
            };
            let facts = &[Fact::new(say(STEP), say(step))];
            let details = Details { facts, scroll: &Scroll::default() };
            return to.view("details", &View::new(say(card::TITLE), Content::Details(details)));
        }
        let title = self.trouble.title.as_ref().map_or(say(area.title).into(), |title| title.label(language));
        let [ok, down] = self.leads(card, cards);
        let needed;
        let put_one_in = self.trouble.put_one_in.as_ref();
        let put_one_in = put_one_in.map_or(say(card::PUT_ONE_IN), |words| words.of(language));
        let (name, heading, body) = match self.looks(card) {
            Looks::Reading => return to.view("reading", &View::new(title, Content::Loading(say(READING)))),
            Looks::Missing => ("missing", card::MISSING, put_one_in),
            Looks::Gone => ("gone", card::GONE, say(card::PUT_BACK)),
            Looks::Bad(_) => ("bad", card::NOT_READ, say(card::TRY_ANOTHER)),
            Looks::Full(None) => {
                let has_trash = matches!(ok, Some(Lead::Page(_, TRASH_PAGE)));
                ("full", card::FULL, say(if has_trash { EMPTY_IT } else { card::DELETE_FIRST }))
            }
            Looks::Full(Some(bytes)) => {
                needed = more_room(bytes, language);
                ("full", card::FULL, needed.as_str())
            }
            Looks::FolderFull => ("folder-full", FOLDER_FULL, say(DELETE_IN_IT)),
            Looks::Locked => ("locked", card::LOCKED, say(card::ONLY_OPENS)),
            Looks::Blocked => ("blocked", BLOCKED, say(DELETE_IT)),
            Looks::InUse => ("in-use", IN_USE, say(COMPUTER_MAY)),
        };
        let body = match self.refused {
            Some(ProblemCode::TooManyOpen) => say(common::GO_BACK_FIRST),
            Some(_) => say(common::FAILED),
            None => body,
        };
        let is_out = matches!(self.looks(card), Looks::Missing | Looks::Gone);
        let picture = if is_out { Picture::Act(Act::Misses) } else { Picture::Icon(Icon::SdCard) };
        let message = Message { picture, heading: say(heading), body, progress: None };
        let words = |lead: Lead| match lead {
            Lead::Page(words, _) => words,
            Lead::Again => common::TRY_AGAIN,
            Lead::Delete => DELETE,
            Lead::Details(_) => common::DETAILS,
        };
        let action = ok.map(|lead| {
            let action = Action::press(say(words(lead)));
            // To try again is to begin the work that writes.
            if matches!(lead, Lead::Again) { action.commits() } else { action }
        });
        let back = (name == "gone").then_some(say(card::LEAVE));
        let more = down.map(|lead| say(words(lead)));
        to.view(name, &View { action, more, back, ..View::new(title, Content::Message(message)) });
    }

    /// Apart, because where it leads is made in here, and the way from there is a deep one.
    #[inline(never)]
    pub(crate) fn touch(&mut self, touch: Touch, is_ok: bool, card: Option<SdCard>, cards: &[&Card]) -> Next {
        let is_back = touch == Touch::Press(Key::Back);
        if self.details.is_some() {
            return Next::Here(if is_back {
                self.details = None;
                Change::Returned
            } else {
                Change::Stay
            });
        }
        let [ok, down] = self.leads(card, cards);
        let lead = match touch {
            _ if is_back => return Next::Leaves,
            _ if is_ok => ok,
            Touch::Press(Key::Down) => down,
            _ => None,
        };
        let Some(lead) = lead else { return Next::Here(Change::Stay) };
        self.refused = None;
        match lead {
            Lead::Page(_, screen) => {
                // Only the files are about a folder.
                let about = if screen == FILES_PAGE { self.trouble.folder.clone() } else { Line::default() };
                Next::Goes(Route::Spot(Spot::new(screen).about(about)))
            }
            Lead::Again => Next::Again,
            Lead::Delete => {
                let path = Line::from_format(format_args!("/ext/{IN_THE_WAY}"));
                let thing = Thing { path, name: Line::of(IN_THE_WAY), parts: Kinds::none() };
                Next::Goes(Route::Errand(Errand::Delete(thing)))
            }
            Lead::Details(step) => {
                self.details = Some(step);
                Next::Here(Change::Opened)
            }
        }
    }

    /// Each of these screens, with what is special about it.
    pub fn scenes(give: &mut dyn FnMut(&'static str, SdCard, Self)) {
        const READY: SdCard = SdCard::Ready { serial: 1, has_trash: true };
        let mut one = |words, card, problem: CardProblem| give(words, card, Self::new(problem.into(), false));
        one("", SdCard::Missing, CardProblem::Unusable);
        one("", SdCard::Reading, CardProblem::Unusable);
        one("", SdCard::Bad(BadCard::FileSystem), CardProblem::Unusable);
        one("", READY, CardProblem::Full(Some(12_000_000)));
        one("unknown", READY, CardProblem::Full(None));
        one("", READY, CardProblem::FolderFull);
        one("", READY, CardProblem::Locked);
        one("", READY, CardProblem::Blocked);
        one("", READY, CardProblem::InUse);
        give("", SdCard::Missing, Self::new(CardProblem::Unusable.into(), true));
        let details = Some(BadCard::FileSystem);
        let bad = SdCard::Bad(BadCard::FileSystem);
        give("", bad, Self { details, ..Self::new(CardProblem::Unusable.into(), false) });
    }
}

/// In the unit that the person knows from a computer, and never less than it takes.
fn more_room(bytes: u64, language: Language) -> Line {
    const MEGA: u64 = 1_000_000;
    let (count, unit) = if bytes < MEGA { (bytes.div_ceil(1000), "KB") } else { (bytes.div_ceil(MEGA), "MB") };
    match (language, count) {
        (Language::English, 1) => Line::from_format(format_args!("1 {unit} more is needed")),
        (Language::English, _) => Line::from_format(format_args!("{count} {unit} more are needed")),
        (Language::Portuguese, 1) => Line::from_format(format_args!("Falta 1 {unit}")),
        (Language::Portuguese, _) => Line::from_format(format_args!("Faltam {count} {unit}")),
    }
}
