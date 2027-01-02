// SPDX-License-Identifier: GPL-3.0-only

//! What each screen needs, and the way back from it.

use oxiflipper_design::{Keyboard, Line, Scroll, Text};
use oxiflipper_ports::NearFault;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_tags::{Broken, Hearing, Naming, Reader};
use oxiflipper_ui::Stays;

use crate::{
    Home,
    card::{InHand, New, Number, Uid, stem},
    facts::Style,
    is_draft,
    work::{
        Answers, Copied, Data, Edit, Entry, Exchange, Level, Lines, LogWindow, Opening, Opens, Paged, Part,
        Place as Where, Risk, Secret, Speaks, Talked, There, Unlocked, Wants, Window, Written,
    },
};

/// What the screens are about.
#[derive(Clone, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the path in")]
pub(crate) enum Hand {
    Nothing,
    /// A file that nobody read yet.
    File(Line),
    Card(InHand),
}

impl Hand {
    pub fn card(&self) -> Option<&InHand> {
        if let Self::Card(card) = self { Some(card) } else { None }
    }

    pub fn card_mut(&mut self) -> Option<&mut InHand> {
        if let Self::Card(card) = self { Some(card) } else { None }
    }

    pub fn path(&self) -> Option<&Line> {
        match self {
            Self::Nothing => None,
            Self::File(path) => Some(path),
            Self::Card(card) => card.path.as_ref(),
        }
    }

    pub fn name(&self, style: Style) -> Line {
        match self {
            Self::Nothing => Line::default(),
            // Nobody knows yet what is in it.
            Self::File(path) if is_draft(path) => Line::default(),
            Self::File(path) => Line::of(stem(path.as_str())),
            Self::Card(card) => card.name(style),
        }
    }
}

/// What the person was about to do with a card in hand that is nowhere else.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub(crate) enum Then {
    /// This row of the first screen.
    Home(Home),
    ReadAgain,
    /// The same card as another kind, by its row.
    OtherKind(usize),
    /// Another tag, opened in the same way.
    Another(Wants),
}

/// A screen that Back can lead to again. What is on it is made anew, but for the row.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub(crate) enum Place {
    Home(Home),
    Read,
    /// How to read: any card, or the one in hand once more.
    Kinds {
        of_card: bool,
        row: usize,
    },
    Found(usize),
    /// The menu of what was read.
    More(usize),
    Naming,
    Ready,
    Details,
    /// The menu of a file.
    Edit(usize),
    Inside(usize),
    Part(Part),
    Contents(Level, usize),
    Data(Data),
    Log,
    Undo(usize),
    /// Whether to save the card before this, which would be the end of it.
    Losing(Then, usize),
    Numbers(usize),
    Add(usize),
    CopyReady,
    /// Whether this tag gets a place for a message, which cannot be taken away here.
    Prepare(Uid, usize),
    /// The tags that can be unlocked, which other areas have too.
    Unlocks(usize),
    Open(usize),
    OpenReady,
}

impl Place {
    /// Whether it is about one card, which may be gone.
    pub const fn is_of_thing(self) -> bool {
        !matches!(
            self,
            Self::Home(_) | Self::Read | Self::Kinds { of_card: false, .. } | Self::Add(_) | Self::Unlocks(_)
        )
    }
}

impl Opens {
    pub(crate) const fn place(self) -> Place {
        match self {
            Self::Part(part) => Place::Part(part),
            Self::Level(level) => Place::Contents(level, 0),
            Self::Data(data) => Place::Data(data),
        }
    }
}

/// The screens under the one that is on, the last one first to come back. When there are more, the way gets shorter
/// from its start.
#[derive(Clone, Copy, Stays)]
pub(crate) struct Way {
    places: [Place; Self::MOST],
    count: usize,
}

impl Way {
    /// From a card down to a file in one of its applications there are eight.
    const MOST: usize = 9;

    pub const START: Self = Self { places: [Place::Home(Home::Read); Self::MOST], count: 0 };

    pub fn push(&mut self, place: Place) {
        if self.count == Self::MOST {
            self.places.rotate_left(1);
            self.count -= 1;
        }
        self.places[self.count] = place;
        self.count += 1;
    }

    pub fn pop(&mut self) -> Option<Place> {
        self.count = self.count.checked_sub(1)?;
        Some(self.places[self.count])
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Takes away the last ones for as long as they are like this.
    pub fn cut(&mut self, is_over: impl Fn(Place) -> bool) {
        while self.count > 0 && is_over(self.places[self.count - 1]) {
            self.count -= 1;
        }
    }
}

/// The rows around the selected one. The rest is in the memory of the card.
#[derive(Clone, Stays)]
pub(crate) struct Rows {
    pub level: Level,
    pub selected: usize,
    /// Nobody knows before the card was looked at.
    pub count: Option<usize>,
    pub is_asking: bool,
    rows: [Option<(usize, Entry)>; Self::ROWS],
}

impl Rows {
    /// More than any way to hold the device shows at once.
    pub const ROWS: usize = 9;

    pub fn on_row(level: Level, selected: usize) -> Self {
        Self { level, selected, count: None, is_asking: true, rows: [const { None }; Self::ROWS] }
    }

    /// The first one that is needed now.
    pub fn first(&self) -> usize {
        let last = self.count.unwrap_or(usize::MAX).saturating_sub(Self::ROWS);
        self.selected.saturating_sub(Self::ROWS / 2).min(last)
    }

    pub fn put(&mut self, at: usize, entry: Entry) {
        self.rows[at % Self::ROWS] = Some((at, entry));
    }

    pub fn get(&self, at: usize) -> Option<&Entry> {
        self.rows[at % Self::ROWS].as_ref().filter(|(other, _)| *other == at).map(|(_, entry)| entry)
    }

    pub fn select(&mut self, selected: usize) {
        self.selected = selected;
        let end = (self.first() + Self::ROWS).min(self.count.unwrap_or(0));
        self.is_asking |= (self.first()..end).any(|at| self.get(at).is_none());
    }
}

/// What a password that is typed is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub(crate) enum Purpose {
    Open,
    /// The other tag has it already.
    Copy,
}

/// How far the saving of the log is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub(crate) enum SaveLog {
    Asked,
    Going,
    Done,
    Failed(ProblemCode),
}

/// How far the undoing is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub(crate) enum Undoing {
    /// With the number of the card that it is about, or 0 for any.
    Going(u32),
    /// The card is read once more, as it was before.
    Opening,
    Done,
    Failed(ProblemCode),
}

#[derive(Clone, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the lines in")]
pub(crate) enum Screen {
    /// All of it is in the place.
    At(Place),
    Read {
        hearing: Hearing,
        /// How far a scan is that a program wants.
        scanned: Option<Speaks>,
    },
    Reading {
        /// It goes on with the card in hand.
        goes_on: bool,
        place: Where,
        done: u32,
        total: u32,
        /// Back was pressed, and what there is becomes the result.
        is_over: bool,
    },
    Naming {
        naming: Naming,
        /// Whether the names were looked for.
        is_known: bool,
        saving: Option<Line>,
    },
    Saved {
        name: Line,
        problem: Option<ProblemCode>,
    },
    Opening,
    /// The file gets what it did not get before.
    Keeping,
    Making(New),
    /// A program makes a file.
    Storing {
        path: Line,
        /// None is the card in hand.
        new: Option<(New, Uid)>,
        is_numbered: bool,
    },
    /// It looks for a place in a card.
    Finding {
        part: Text<16>,
        from: u32,
    },
    /// A program changes one.
    Editing {
        edit: Edit,
        revision: u32,
    },
    /// This version cannot read such a card yet.
    NotYet,
    Use {
        reader: Reader,
        wrote: bool,
        log: LogWindow,
        /// What was said is on the display, and the card stays on.
        shown: Option<Scroll>,
        /// After so many milliseconds it ends by itself. 0 is for never.
        ends_after: u32,
        /// The same, and the card stays on the display. A program says it.
        seconds: u32,
    },
    Details {
        scroll: Scroll,
    },
    Inside {
        selected: usize,
        /// Whether the file is still to learn that it takes any password.
        is_saving: bool,
    },
    Part {
        part: Part,
        /// They come some at a time.
        lines: Lines,
        is_asking: bool,
        scroll: Scroll,
    },
    Contents(Rows),
    Data {
        data: Data,
        window: Option<Window>,
        scroll: Scroll,
        is_text: bool,
    },
    Log {
        window: Option<LogWindow>,
        scroll: Scroll,
    },
    /// A page that scrolls is no place for a yes, so it is asked here.
    SaveLog(SaveLog),
    Undoing(Undoing),
    Numbers {
        selected: usize,
        is_saving: bool,
    },
    Bytes {
        keyboard: Keyboard,
        number: Number,
    },
    CopyReady {
        there: Option<There>,
        is_looking: bool,
    },
    Copying {
        to: There,
        place: Where,
        done: u32,
        total: u32,
        over: Option<Copied>,
        /// The person said yes to make a place on the tag.
        prepares: bool,
        /// A program wants it, and nobody saw which tag is there.
        is_asked: bool,
    },
    Password {
        keyboard: Keyboard,
        purpose: Purpose,
    },
    Listening {
        says_nothing: bool,
        /// After so many it ends by itself. 0 is for never. A program says it.
        seconds: u32,
    },
    OpenReady {
        prepared: Option<(Secret, Risk)>,
        is_asking: bool,
    },
    Unlocking {
        with: Opening,
        /// Whether the tag is there.
        is_here: bool,
    },
    Unlocked(Unlocked),
    /// Every way in which a card answers.
    Speaks {
        lines: Lines,
        scroll: Scroll,
    },
    /// None came for as long as a program waited.
    NoTag,
    /// A program talks to a card.
    Talking {
        exchange: Exchange,
        over: Option<(Uid, Answers, Talked)>,
    },
    /// It wants one page of a tag.
    Page {
        page: u16,
        write: Option<Written>,
        over: Option<(Uid, Paged)>,
    },
    Failed {
        fault: Option<NearFault>,
        details: Option<Scroll>,
    },
    Broken {
        broken: Broken,
        details: Option<Scroll>,
    },
}

impl Screen {
    /// Where Back leads to when something comes over this. None for what only goes on once.
    pub fn place(&self) -> Option<Place> {
        Some(match self {
            Self::At(place) => *place,
            Self::Read { .. } => Place::Read,
            Self::Naming { .. } => Place::Naming,
            Self::Details { .. } => Place::Details,
            Self::Inside { selected, .. } => Place::Inside(*selected),
            Self::Part { part, .. } => Place::Part(*part),
            Self::Contents(rows) => Place::Contents(rows.level, rows.selected),
            Self::Data { data, .. } => Place::Data(*data),
            Self::Log { .. } => Place::Log,
            Self::Numbers { selected, .. } => Place::Numbers(*selected),
            Self::CopyReady { .. } => Place::CopyReady,
            Self::OpenReady { .. } => Place::OpenReady,
            Self::Reading { .. }
            | Self::Saved { .. }
            | Self::Opening
            | Self::Keeping
            | Self::Making(_)
            | Self::Storing { .. }
            | Self::Finding { .. }
            | Self::NoTag
            | Self::Editing { .. }
            | Self::NotYet
            | Self::Use { .. }
            | Self::SaveLog(_)
            | Self::Undoing(_)
            | Self::Bytes { .. }
            | Self::Copying { .. }
            | Self::Password { .. }
            | Self::Listening { .. }
            | Self::Unlocking { .. }
            | Self::Unlocked(_)
            | Self::Speaks { .. }
            | Self::Talking { .. }
            | Self::Page { .. }
            | Self::Failed { .. }
            | Self::Broken { .. } => return None,
        })
    }
}
