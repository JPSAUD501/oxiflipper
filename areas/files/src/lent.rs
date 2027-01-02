// SPDX-License-Identifier: GPL-3.0-only

//! A disk image that the computer at the cable has as a disk of its own. It goes on beside whatever the person does, until
//! they end it here or eject it there. One that a program asked for goes on only while its screen is there.
//!
//! The person's is lent whole, with no question before it, as in Momentum: the key says where it goes. A file that says that
//! it is only for reading is lent like that.

use oxiflipper_design::{Action, Content, Icon, Line, Message, Name, Picture, Signal, View};
use oxiflipper_ports::disk::{End, Passed, State, User};
use oxiflipper_protocol::oxi::{DiskLendResult, DiskLendResultState, ProblemCode};
use oxiflipper_trash::split;
use oxiflipper_ui::{
    Arrival, Both, Ending, Guest, Language, Lasting, NoOptions, Posed, Rank, Says, Shown, Stays, Told,
    options::{self, Described, Numbers, Table},
    words::{card, common},
};

use crate::{
    job,
    work::{Found, Work},
};

/// A computer writes in pieces. When the last one came less than this long before the end, more may have been on its way.
/// In milliseconds. Assumed: a computer writes what it holds back within a few seconds.
const STILL_WRITES: u32 = 3_000;

oxiflipper_ui::words! {
    enum Said {
        PLUG_IN = Both("Plug in the cable", "Ligue o cabo"),
        WAITS = Both("Waiting for the computer", "Esperando o PC"),
        NO_ROOM = Both("Waiting for memory", "Esperando memória"),
        OUT = Both("On the computer", "No PC"),
        EJECT = Both("Eject it there first", "Ejete lá antes de parar"),
        ENDING = Both("Ending", "Encerrando"),
        LEAVE_ON = Both("Leave it on", "Manter"),
        MISSING = Both("The last changes may be missing", "As últimas mudanças podem faltar"),
        NOTHING = Both("", ""),
        EJECTED = Both("Ejected", "Ejetado"),
        ALL_IS_SAVED = Both("All is saved", "Tudo foi salvo"),
        STOPPED = Both("Stopped", "Parado"),
        STILL_WRITING = Both("The computer was still writing", "O PC ainda gravava"),
        UNPLUGGED = Both("The cable came out", "O cabo saiu"),
        TAKEN = Both("Something else uses the cable", "Outra coisa usa o cabo"),
        NOT_A_DISK = Both("This file is not a disk", "Este arquivo não é um disco"),
        IN_USE = Both("This file is in use", "Este arquivo está em uso"),
        CARD_GONE = card::GONE,
        GONE = job::GONE,
        CARD_NOT_READ = card::NOT_READ,
        TRY_AGAIN = common::TRY_AGAIN,
        OPENING = common::OPENING,
        STOP = common::STOP,
        CLOSE = common::CLOSE,
    }
}

/// This area has no settings. This is what goes on while none of its screens is open.
#[derive(Default, Stays)]
pub struct Options {
    pub(crate) lent: Option<Lent>,
}

impl oxiflipper_ui::Options for Options {
    fn numbers(&self, _: &mut Numbers) {}

    fn take(&mut self, _: &Numbers) {}
}

impl Described for Options {
    const TABLE: &'static Table = NoOptions::TABLE;
    const WORDS: &'static [options::Words] = &[];
    const NEW: &'static NoOptions = &NoOptions;
    type New = NoOptions;
}

#[derive(Clone, Stays)]
pub struct Lent {
    pub path: Line,
    pub is_read_only: bool,
    stage: Stage,
    passed: Passed,
    /// When it was heard last that the computer wrote something.
    written_at: Option<u32>,
    /// How it ended, before the file is everybody's again.
    end: Option<End>,
    /// Who has the cable, by the name that the person knows.
    user: User,
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Stage {
    Begins,
    Goes(State),
    Over(Over),
}

/// How it ended, as the person has to know it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Over {
    Ejected,
    Stopped,
    StillWriting,
    Unplugged,
    UnpluggedWritten,
    Taken,
    NotADisk,
    InUse,
    NoCard,
    NotFound,
    NotRead,
}

impl Over {
    const ALL: [Self; 11] = [
        Self::Ejected,
        Self::Stopped,
        Self::StillWriting,
        Self::Unplugged,
        Self::UnpluggedWritten,
        Self::Taken,
        Self::NotADisk,
        Self::InUse,
        Self::NoCard,
        Self::NotFound,
        Self::NotRead,
    ];

    const fn of(code: ProblemCode) -> Self {
        match code {
            ProblemCode::Busy => Self::Taken,
            ProblemCode::Invalid => Self::NotADisk,
            ProblemCode::FileInUse => Self::InUse,
            ProblemCode::NoCard => Self::NoCard,
            ProblemCode::NotFound => Self::NotFound,
            _ => Self::NotRead,
        }
    }

    const fn words(self) -> (Said, Said) {
        match self {
            Self::Ejected => (EJECTED, ALL_IS_SAVED),
            Self::Stopped => (STOPPED, NOTHING),
            Self::StillWriting => (STILL_WRITING, MISSING),
            Self::Unplugged => (UNPLUGGED, NOTHING),
            Self::UnpluggedWritten => (UNPLUGGED, MISSING),
            Self::Taken => (TAKEN, NOTHING),
            Self::NotADisk => (NOT_A_DISK, NOTHING),
            Self::InUse => (IN_USE, NOTHING),
            Self::NoCard => (CARD_GONE, NOTHING),
            Self::NotFound => (GONE, NOTHING),
            Self::NotRead => (CARD_NOT_READ, NOTHING),
        }
    }

    const fn icon(self) -> Icon {
        match self {
            Self::Ejected => Icon::Check,
            Self::Stopped => Icon::Stop,
            Self::Unplugged | Self::UnpluggedWritten | Self::Taken => Icon::Usb,
            Self::StillWriting => Icon::Computer,
            Self::NotADisk | Self::InUse | Self::NotFound => Icon::Warning,
            Self::NoCard | Self::NotRead => Icon::SdCard,
        }
    }

    /// The person did it, and it went well.
    const fn is_meant(self) -> bool {
        matches!(self, Self::Ejected | Self::Stopped)
    }

    /// Whether another try can end in another way.
    pub const fn can_go_again(self) -> bool {
        !matches!(self, Self::Ejected | Self::Stopped | Self::StillWriting | Self::NotADisk | Self::NotFound)
    }
}

/// What a screen says of it besides how it is.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub enum How {
    /// The person can leave it on.
    Beside,
    /// Only the screen of a program has it.
    Here,
    /// Somebody stopped it, and the file is not everybody's yet.
    Ending,
}

impl Lent {
    pub fn new(path: Line, is_read_only: bool) -> Self {
        let (passed, user) = (Passed::default(), User::default());
        Self { path, is_read_only, stage: Stage::Begins, passed, written_at: None, end: None, user }
    }

    fn at(self, state: State) -> Self {
        Self { stage: Stage::Goes(state), ..self }
    }

    fn ended(self, over: Over) -> Self {
        Self { stage: Stage::Over(over), ..self }
    }

    pub fn work(&self) -> Work {
        Work::Lend { path: self.path.clone(), is_read_only: self.is_read_only }
    }

    pub fn lasting(&self) -> Lasting {
        Lasting::Disk { path: self.path.clone(), is_read_only: self.is_read_only }
    }

    pub const fn over(&self) -> Option<Over> {
        if let Stage::Over(over) = self.stage { Some(over) } else { None }
    }

    pub fn begin(&mut self) {
        *self = Self::new(self.path.clone(), self.is_read_only);
    }

    pub fn hear(&mut self, told: Told<&Found>, now: u32) {
        match told {
            Told::Found(Found::Lent(State::Over(end))) => self.end = Some(*end),
            Told::Found(Found::Lent(state)) => {
                if self.over().is_some() {
                    self.begin();
                }
                if let State::Out(passed) = state {
                    if passed.written > self.passed.written {
                        self.written_at = Some(now);
                    }
                    self.passed = *passed;
                }
                self.stage = Stage::Goes(*state);
            }
            Told::Found(Found::Cable(user)) => self.user = user.clone(),
            Told::Over(ending) => self.stop(ending, now),
            Told::Found(_) | Told::Progress { .. } => {}
        }
    }

    pub fn stop(&mut self, ending: Ending, now: u32) {
        let over = match (self.end, ending) {
            (Some(End::Ejected), _) => Over::Ejected,
            (Some(End::Unplugged), _) if self.passed.written > 0 => Over::UnpluggedWritten,
            (Some(End::Unplugged), _) => Over::Unplugged,
            (_, Ending::Failed(code)) => Over::of(code),
            _ if self.written_at.is_some_and(|at| now.wrapping_sub(at) < STILL_WRITES) => Over::StillWriting,
            _ => Over::Stopped,
        };
        self.stage = Stage::Over(over);
    }

    /// What the person has to know of its end where no screen says it.
    pub fn news(&self) -> Option<Arrival> {
        let over = self.over().filter(|over| !over.is_meant())?;
        let mut arrival = Arrival::new(&NOTICE).with(over as u32);
        arrival.thing = oxiflipper_design::Text::of(split(self.path.as_str()).1);
        Some(arrival)
    }

    pub fn says(&self, how: How) -> Says {
        match self.stage {
            Stage::Over(Over::Ejected) => Says::Signal(Signal::Done),
            Stage::Over(Over::Stopped) => Says::Nothing,
            Stage::Over(_) => Says::Signal(Signal::Failed),
            // It goes on whatever is on the screen, so nothing ends with that.
            Stage::Begins | Stage::Goes(_) if how != How::Here => Says::Nothing,
            Stage::Goes(State::Out(_)) => Says::Signal(Signal::Working),
            Stage::Begins | Stage::Goes(_) => Says::Signal(Signal::Waiting),
        }
    }

    pub fn show(&self, how: How, to: &mut Shown<'_>, language: Language) {
        let say = |words: Said| words.of(language);
        let title = Name(split(self.path.as_str()).1);
        let message = |picture, (heading, body): (Said, Said)| {
            Content::Message(Message { picture, heading: say(heading), body: say(body), progress: None })
        };
        let content = match self.stage {
            Stage::Over(over) => {
                let (heading, body) = over.words();
                let body = if over == Over::Taken { self.user.as_str() } else { say(body) };
                let picture = Picture::Icon(over.icon());
                let content = Content::Message(Message { picture, heading: say(heading), body, progress: None });
                let again = Action::press(say(TRY_AGAIN)).commits();
                let action = (over.can_go_again() && how != How::Here).then_some(again);
                return to.view("lent", &View { action, ..View::new(title, content) });
            }
            _ if how == How::Ending => {
                return to.view("lent", &View::new(title, Content::Loading(say(ENDING))));
            }
            Stage::Begins | Stage::Goes(State::Over(_)) => Content::Loading(say(OPENING)),
            Stage::Goes(State::NoCable) => message(Picture::Icon(Icon::Usb), (PLUG_IN, NOTHING)),
            Stage::Goes(State::Waits) => message(Picture::Receiving(Icon::Computer), (WAITS, NOTHING)),
            Stage::Goes(State::NoRoom) => message(Picture::Receiving(Icon::Computer), (NO_ROOM, NOTHING)),
            Stage::Goes(State::Out(_)) => {
                let body = if self.is_read_only { NOTHING } else { EJECT };
                message(Picture::Icon(Icon::Computer), (OUT, body))
            }
        };
        let action = (how == How::Beside).then(|| Action::press(say(LEAVE_ON)));
        to.view("lent", &View { action, back: Some(say(STOP)), ..View::new(title, content) });
    }

    /// For the program that asked for it.
    pub fn result(&self) -> DiskLendResult<'_> {
        let kilobytes = |bytes: u64| u32::try_from(bytes.div_ceil(1024)).unwrap_or(u32::MAX);
        let state = match self.stage {
            Stage::Goes(State::NoCable) => DiskLendResultState::NoCable,
            Stage::Goes(State::Out(_)) => DiskLendResultState::Lent,
            Stage::Begins | Stage::Goes(_) => DiskLendResultState::Waits,
            Stage::Over(Over::Ejected) => DiskLendResultState::Ejected,
            Stage::Over(Over::Unplugged | Over::UnpluggedWritten) => DiskLendResultState::Unplugged,
            Stage::Over(Over::Taken) => DiskLendResultState::Taken,
            Stage::Over(Over::NotADisk) => DiskLendResultState::Empty,
            Stage::Over(_) => DiskLendResultState::Stopped,
        };
        DiskLendResult {
            state,
            read_kilobytes: kilobytes(self.passed.read),
            written_kilobytes: kilobytes(self.passed.written),
            user: self.user.as_str(),
        }
    }
}

/// It ended by itself while the person did something else.
pub struct Notice;

pub static NOTICE: Notice = Notice;

impl Guest for Notice {
    fn area(&self) -> &'static str {
        "files"
    }

    fn rank(&self) -> Rank {
        Rank::Notice
    }

    fn show(&self, arrival: &Arrival, _: usize, to: &mut Shown<'_>, language: Language) {
        let over = Over::ALL.get(arrival.number as usize).copied().unwrap_or(Over::Unplugged);
        let (heading, body) = over.words();
        let (heading, body) = (heading.of(language), body.of(language));
        let content = Content::Message(Message { picture: Picture::Icon(over.icon()), heading, body, progress: None });
        let action = Some(Action::press(CLOSE.of(language)));
        to.view("lent-over", &View { action, ..View::new(Name(arrival.thing.as_str()), content) });
    }
}

impl Posed for Notice {
    fn scene(&'static self) -> Arrival {
        let mut arrival = Arrival::new(self).with(Over::UnpluggedWritten as u32);
        arrival.thing = oxiflipper_design::Text::of("Pendrive.img");
        arrival
    }
}

/// Each of them, for the pictures.
pub fn scenes(path: &str, give: &mut dyn FnMut(&'static str, Lent, How)) {
    let lent = || Lent::new(Line::of(path), false);
    give("", lent().at(State::Out(Passed::default())), How::Beside);
    give("cable", lent().at(State::NoCable), How::Beside);
    give("waits", lent().at(State::Waits), How::Beside);
    give("no-room", lent().at(State::NoRoom), How::Beside);
    for (words, over) in [
        ("ejected", Over::Ejected),
        ("still-writing", Over::StillWriting),
        ("unplugged", Over::Unplugged),
        ("missing", Over::UnpluggedWritten),
        ("taken", Over::Taken),
        ("not-a-disk", Over::NotADisk),
        ("in-use", Over::InUse),
        ("no-card", Over::NoCard),
        ("gone", Over::NotFound),
        ("not-read", Over::NotRead),
    ] {
        give(words, lent().ended(over), How::Beside);
    }
}
