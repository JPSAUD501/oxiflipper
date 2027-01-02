// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, and what comes of it.

use core::{array, fmt, fmt::Write as _};

use oxiflipper_design::{Line, Text};
use oxiflipper_nfc::{Protocol, Scan};
use oxiflipper_ports::NearFault;
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_tags::{Free, Hearing, Wanted, Wrong};
use oxiflipper_ui::{Language, Needs, Shapes, Stays};
use oxiflipper_ultralight::{Model, Outcome};

use crate::{
    card::{Hex, New, Numbers, Uid, Unnamed},
    facts::Style,
    known::About,
    known::{Known, Missing},
    part::Family,
    terms::{Name, Term},
};

/// Which cards a reading looks for, and as what it takes them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub enum As {
    /// Whatever is there, as the kind that gives most.
    #[default]
    Best,
    Ultralight,
    Bank,
    Desfire,
    Plus,
    Felica,
    Ntag4xx,
    Type4,
    Slix,
    St25tb,
    V,
    A,
    BlocksA,
    B,
    BlocksB,
}

/// What a tag is opened with.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub enum Secret {
    Password([u8; 4]),
    Key([u8; 16]),
}

/// It never says more than that there is one.
impl fmt::Debug for Secret {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(if matches!(self, Self::Password(_)) { "Password" } else { "Key" })
    }
}

/// Where the password of a tag comes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Method {
    /// Both are made from the number of the tag.
    Amiibo,
    Xiaomi,
    Toniebox,
    /// Its own reader said it.
    Reader([u8; 4]),
    Typed(Secret),
}

impl Secret {
    pub(crate) fn bytes(&self) -> &[u8] {
        match self {
            Self::Password(bytes) => bytes,
            Self::Key(bytes) => bytes,
        }
    }
}

/// The card that a work is about. One that is in the memory already is not brought there again.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the path in")]
pub enum Source {
    Hand,
    File(Line),
    /// It is nowhere, and a program said what it is.
    New(New, Uid),
}

/// What a program changes in a card that is saved.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Edit {
    Number(Uid),
    Memory {
        from: u32,
        bytes: [u8; Self::MOST],
        count: u8,
    },
    /// What stays as it is, is None.
    Own {
        /// ATQA, as people write it, and SAK.
        answers: Option<([u8; 2], u8)>,
        takes_any: Option<bool>,
    },
}

impl Edit {
    const MOST: usize = 32;

    pub(crate) fn memory(from: u32, contents: &[u8]) -> Option<Self> {
        let mut bytes = [0; Self::MOST];
        bytes.get_mut(..contents.len())?.copy_from_slice(contents);
        Some(Self::Memory { from, bytes, count: contents.len() as u8 })
    }
}

/// One page that a program writes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Written {
    pub bytes: [u8; 4],
    pub password: Option<[u8; 4]>,
    /// Also where bits can stay for ever.
    pub for_good: bool,
    /// The only tag that it may be, when one is named.
    pub over: Option<Uid>,
}

/// How it went with a page.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Paged {
    Over(Outcome),
    Another,
    OtherKind,
    /// None came.
    Nobody,
    /// It is there, and nothing that it says can be understood.
    Unclear,
}

/// How a program talks to a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum How {
    /// Whole commands.
    BlocksA,
    BlocksB,
    FramesA,
    FramesB,
    FramesV,
    FramesF,
}

/// What a program says to a card, and how.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Exchange {
    /// None is whole commands, to a card of type A or B.
    pub how: Option<How>,
    pub commands: Commands,
    /// How long a frame waits for its answer, in milliseconds.
    pub within: u16,
    /// Whether the checksum goes after a frame.
    pub has_checksum: bool,
}

/// A few commands, one after the other.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Commands {
    bytes: [u8; Self::ROOM],
    ends: [u16; Self::MOST],
    pub count: u8,
}

impl Commands {
    /// The longest command of a card, with a little more.
    const ROOM: usize = 264;
    const MOST: usize = 8;

    /// From hexadecimal, with a space between one and the next.
    pub(crate) fn new(text: &str) -> Option<Self> {
        let mut commands = Self { bytes: [0; Self::ROOM], ends: [0; Self::MOST], count: 0 };
        let mut end = 0;
        for word in text.split_ascii_whitespace() {
            let (pairs, []) = word.as_bytes().as_chunks::<2>() else { return None };
            for [high, low] in pairs {
                let digit = |letter: u8| char::from(letter).to_digit(16);
                *commands.bytes.get_mut(end)? = (digit(*high)? << 4 | digit(*low)?) as u8;
                end += 1;
            }
            *commands.ends.get_mut(usize::from(commands.count))? = end as u16;
            commands.count += 1;
        }
        (commands.count > 0).then_some(commands)
    }

    pub(crate) fn get(&self, at: usize) -> Option<&[u8]> {
        let ends = &self.ends[..self.count.into()];
        let start = at.checked_sub(1).and_then(|before| ends.get(before)).copied().unwrap_or(0);
        self.bytes.get(start.into()..(*ends.get(at)?).into())
    }
}

/// What the card said, in hexadecimal and one answer to a line.
#[derive(Clone, PartialEq, Eq, Default, Debug, Stays)]
pub struct Answers {
    pub text: Text<640>,
    pub count: u8,
}

impl Answers {
    /// Takes one more, or says that it has no room for it.
    pub(crate) fn push(&mut self, bytes: &[u8]) -> bool {
        if self.text.as_str().len() + usize::from(self.count > 0) + 2 * bytes.len() > 640 {
            return false;
        }
        if self.count > 0 {
            self.text.push('\n');
        }
        for digit in bytes.iter().flat_map(|byte| [byte >> 4, byte & 0xF]) {
            self.text.push(char::from_digit(digit.into(), 16).unwrap_or('0').to_ascii_uppercase());
        }
        self.count += 1;
        true
    }
}

/// How the talk with a card ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Talked {
    /// Each command has its answer.
    All,
    Nobody,
    OtherKind,
    Silence,
    Damaged,
    /// The next answer had no room.
    TooLong,
}

/// What a tag is opened with, as far as it is known before.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Opening {
    /// The person saw this.
    Ready(Secret, Risk),
    /// A program wants it, and nobody looked at the tag yet.
    Asked {
        method: Method,
        /// Also when the tag could lock itself.
        may_lock: bool,
    },
}

/// Which tag is to be opened.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Wants {
    /// The card in hand.
    Hand,
    /// One that nobody read yet.
    Ntag,
    /// The same, and it cannot be read before it is open.
    SlixL,
}

/// What happens to a tag after some wrong passwords.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Risk {
    /// The page that says it is closed.
    Unknown,
    LocksAfter(u8),
    NoLimit,
}

/// A place in the memory of a card that has places in it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Level {
    /// Applications of a DESFire, systems of a FeliCa.
    Top,
    /// By its place in the list, and so are the others.
    Application(u8),
    System(u8),
    Area(u8, u8),
    /// The records of a file.
    Records(u8, u8),
    /// The tickets and passes on a card.
    Tickets,
    /// Its last trips, or the payments of a bank card.
    History,
}

/// Something with bytes in it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Data {
    Whole,
    File(u8, u8),
    /// One of the records of a file.
    Record(u8, u8, u16),
    Service(u8, u8),
}

/// Something that is told line by line.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Part {
    /// All that the card says of itself.
    Known,
    /// One of its tickets, and one of the times that it was used.
    Ticket(u8),
    Use(u8),
    Technical,
    Secrets,
    /// The rules of a DESFire, of one of its applications, or of one of the files.
    About,
    Application(u8),
    File(u8, u8),
    /// How much there is in a system of a FeliCa.
    System(u8),
    Service(u8, u8),
    /// A block of a FeliCa Lite.
    Block(u8),
    /// What the last copy left as it was.
    Stayed,
}

/// What a row of a level leads to.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Opens {
    Part(Part),
    Level(Level),
    Data(Data),
}

/// The end of a row.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub enum Note {
    None,
    /// It needs one.
    Key,
    Text(Text<24>),
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Entry {
    pub name: Text<32>,
    pub note: Note,
    pub opens: Opens,
}

/// The lines of a [`Part`], in the language that was asked for.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Lines {
    rows: [(Name, Text<56>); Self::MOST],
    count: usize,
    /// Where the bytes of the part are, when it has any.
    pub opens: Option<Opens>,
}

impl Default for Lines {
    fn default() -> Self {
        Self { rows: core::array::from_fn(|_| (Name::Term(Term::Type), Text::default())), count: 0, opens: None }
    }
}

impl Lines {
    pub const MOST: usize = 22;

    pub fn push(&mut self, name: impl Into<Name>, value: fmt::Arguments<'_>) {
        if let Some(place) = self.rows.get_mut(self.count) {
            *place = (name.into(), Text::from_format(value));
            self.count += 1;
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (Name, &str)> {
        self.rows[..self.count].iter().map(|(name, value)| (*name, value.as_str()))
    }

    /// At least one, also when there are no lines.
    pub(crate) fn in_handfuls(&self) -> impl Iterator<Item = Handful> {
        (0..self.count.max(1)).step_by(Handful::ROOM).map(|from| Handful {
            rows: array::from_fn(|at| self.rows[..self.count].get(from + at).cloned()),
            from,
            opens: self.opens,
            is_last: from + Handful::ROOM >= self.count,
        })
    }

    pub(crate) fn add(&mut self, some: Handful) {
        self.count = some.from;
        for (place, row) in self.rows[some.from..].iter_mut().zip(some.rows.into_iter().flatten()) {
            *place = row;
            self.count += 1;
        }
        self.opens = some.opens;
    }
}

/// Some of the [`Lines`] on their way to the screen. Each thing that a work finds takes as much room as the largest one, and
/// all of them in one would be that.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Handful {
    from: usize,
    rows: [Option<(Name, Text<56>)>; Self::ROOM],
    opens: Option<Opens>,
    pub(crate) is_last: bool,
}

impl Handful {
    /// So many that what waits for the screen has room for all lines at once.
    const ROOM: usize = Lines::MOST.div_ceil(Shapes::FACTS);
}

/// The five that stand on no other, with the number that the card has there.
pub(crate) type Roots = [Option<(Protocol, Uid)>; 5];

/// Every way in which a card answers.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Speaks {
    pub scan: Scan,
    pub(crate) roots: Roots,
}

impl Speaks {
    fn ways(&self) -> impl Iterator<Item = (Protocol, Uid)> {
        self.scan.found().filter_map(|protocol| Some((protocol, number(&self.roots, protocol)?)))
    }

    /// For a person.
    pub(crate) fn lines(&self) -> Lines {
        let mut lines = Lines::default();
        for (protocol, uid) in self.ways() {
            lines.push(label(protocol), format_args!("{}", Hex(uid.bytes())));
        }
        lines
    }

    /// For a program, one to a line. There is room for all of them.
    pub(crate) fn text(&self) -> Text<320> {
        let mut text = Text::default();
        for (at, (protocol, uid)) in self.ways().enumerate() {
            let _ = write!(text, "{}{} ", if at > 0 { "\n" } else { "" }, protocol.name());
            for byte in uid.bytes() {
                let _ = write!(text, "{byte:02X}");
            }
        }
        text
    }
}

/// The number that a card has in this protocol, which is that of the one at the bottom.
pub(crate) fn number(roots: &Roots, protocol: Protocol) -> Option<Uid> {
    roots.iter().flatten().find(|(root, _)| *root == protocol || protocol.is_above(*root)).map(|(_, uid)| *uid)
}

/// As the list of the kinds says it, which fits however the device is held.
const fn label(protocol: Protocol) -> Term {
    match protocol {
        Protocol::Iso14443_3a => Term::IsoA3,
        Protocol::Iso14443_3b => Term::IsoB3,
        Protocol::Iso14443_4a => Term::IsoA4,
        Protocol::Iso14443_4b => Term::IsoB4,
        Protocol::Iso15693_3 => Term::IsoV,
        Protocol::Felica => Term::Felica,
        Protocol::Ultralight => Term::Ntag,
        Protocol::Classic => Term::Classic,
        Protocol::Plus => Term::Plus,
        Protocol::Desfire => Term::Desfire,
        Protocol::Slix => Term::Slix,
        Protocol::St25tb => Term::St25tb,
        Protocol::Ntag4xx => Term::Ntag4xx,
        Protocol::Type4 => Term::Type4,
        Protocol::Emv => Term::Emv,
    }
}

/// What a program gets of the facts of a card.
#[derive(Clone, PartialEq, Eq, Default, Debug, Stays)]
pub struct Told {
    pub name: Text<48>,
    /// One to a line.
    pub facts: Text<320>,
    /// The first one that is not here, or 0 when none is left.
    pub next: u32,
    /// The lists that the SD card should have, one to a line.
    pub missing: Text<128>,
}

impl Told {
    /// Takes one more line, or says that it has no room for it.
    pub(crate) fn push(&mut self, line: &str) -> bool {
        add(&mut self.facts, line)
    }

    pub(crate) fn miss(&mut self, lists: &Missing) {
        for path in lists.paths() {
            add(&mut self.missing, path);
        }
    }
}

/// Another line, when all of it fits.
fn add<const BYTES: usize>(text: &mut Text<BYTES>, line: &str) -> bool {
    let is_first = text.as_str().is_empty();
    if text.as_str().len() + usize::from(!is_first) + line.len() > BYTES {
        return false;
    }
    if !is_first {
        text.push('\n');
    }
    line.chars().all(|letter| text.push(letter))
}

/// A part of the bytes of [`Data`], around what is on the display.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Window {
    pub from: u32,
    pub total: u32,
    pub bytes: [u8; Self::ROOM],
    /// A bit for each byte that was read.
    pub known: [u8; Self::ROOM / 8],
    /// How many bytes a page or a block has.
    pub unit: u8,
    /// A bit for each unit from `from` on that is locked.
    pub locked: u64,
}

impl Window {
    pub const ROOM: usize = 256;
    /// Where one can begin. It is a multiple of what any card calls a block.
    pub const STEP: u32 = 64;

    /// The one that has this byte and some before it.
    pub const fn start(byte: u32) -> u32 {
        (byte / Self::STEP).saturating_sub(1) * Self::STEP
    }

    pub fn get(&self, at: usize) -> Option<u8> {
        let at = at.checked_sub(self.from as usize)?;
        let is_known = self.known.get(at / 8)? >> (at % 8) & 1 != 0;
        self.bytes.get(at).copied().filter(|_| is_known)
    }
}

/// A part of the log, around what is on the display.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct LogWindow {
    /// How many frames there were.
    pub frames: u32,
    /// In bytes, as a [`Page`](oxiflipper_design::Page) counts them.
    pub before: u32,
    pub after: u32,
    pub text: Text<{ Self::ROOM }>,
}

impl LogWindow {
    pub const ROOM: usize = 640;
}

/// The other tag, before a copy.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct There {
    pub uid: Uid,
    /// Whether it takes the copy.
    pub fits: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the paths in")]
pub enum Work {
    /// A program asked for something that takes no file. Its answer is there already, or another work goes on with it.
    Begin,
    /// Reads a file, or the one with what a reader changed.
    Open {
        path: Line,
    },
    /// Finds out what the card in hand is to people, and what the lists on the SD card have of it.
    Know {
        style: Style,
    },
    /// Reads the card that is there, or goes on with the one in hand.
    Read {
        ways: As,
        goes_on: bool,
        /// Of which family the card is, when something of it was seen: each part of the area reads some of them.
        family: Family,
        /// As in [`Work::Listen`].
        seconds: u32,
    },
    /// Says what there is of a card whose reading was stopped.
    Sum,
    /// The device is this card.
    Use {
        of: Source,
        language: Language,
        /// For how long. 0 is until somebody stops it.
        seconds: u32,
    },
    Names {
        wanted: Wanted,
    },
    /// Makes a file, and never in the place of another one.
    Save {
        name: Line,
    },
    /// Writes what the file of the card in hand did not get.
    Keep {
        path: Line,
    },
    /// Writes the card in hand where it waits for a name. It only says whether it is there, and never fails.
    Draft,
    /// The same card is not wanted, and goes from there.
    Throw,
    Make {
        new: New,
    },
    /// Gives the card other numbers, also in its file. The old one stays for [`Work::Undo`].
    Change {
        numbers: Numbers,
        path: Option<Line>,
    },
    /// Whether the emulated tag takes any password.
    TakeAny {
        takes: bool,
        path: Option<Line>,
    },
    /// Makes the file of the card in hand for a program, or of one that it says.
    Store {
        path: Line,
        new: Option<(New, Uid)>,
        /// When the name is taken, the next one that is free takes its place.
        is_numbered: bool,
    },
    /// Changes a file without anybody who looks at it. The old one stays for [`Work::Undo`].
    Edit {
        path: Line,
        edit: Edit,
    },
    Undo {
        path: Line,
    },
    /// What people know of the card, or of one of its tickets or uses.
    Tell {
        about: About,
        style: Style,
    },
    /// The tickets on the card, or its uses, from this row on.
    Uses {
        level: Level,
        first: u16,
        style: Style,
    },
    /// What is in the memory of the card.
    Show {
        part: Part,
        style: Style,
    },
    List {
        level: Level,
        first: u16,
        style: Style,
    },
    Bytes {
        data: Data,
        from: u32,
    },
    /// The facts of the card in hand for a program, from this one on.
    Facts {
        from: u32,
    },
    /// What is at this place of the card, as a program says it: bytes, or more places.
    Contents {
        part: Text<16>,
        from: u32,
    },
    /// The log around this byte. One beyond its end is the end.
    Log {
        from: u32,
        language: Language,
    },
    SaveLog {
        name: Line,
    },
    /// Says which tag is on the back, again and again, and writes nothing.
    Look,
    Copy {
        to: Uid,
        password: Option<[u8; 4]>,
        /// Whether the person said yes to make a place for the message, which stays on the tag.
        prepares: bool,
    },
    /// The same with the first tag that comes, when it is this one or none is named.
    CopyTo {
        of: Source,
        over: Option<Uid>,
        password: Option<[u8; 4]>,
    },
    /// Finds out what a tag is opened with. It reads the tag first when it is not the one in hand.
    Prepare {
        method: Method,
        of: Wants,
    },
    Unlock {
        secret: Secret,
        risk: Risk,
        of: Wants,
        /// Of the card in hand, whose file gets what was closed.
        path: Option<Line>,
    },
    /// Both of these in one go, for a program. The tag is the one in hand, or the first SLIX-L that comes.
    OpenIt {
        of: Source,
        method: Method,
        may_lock: bool,
    },
    /// The device is the tag until its own reader says the password.
    Listen {
        of: Source,
        /// For how long. 0 is until somebody stops it.
        seconds: u32,
    },
    /// Finds every way in which the card answers.
    Scan {
        /// As in [`Work::Listen`].
        seconds: u32,
        /// What another part of the area found until now.
        scanned: Option<Speaks>,
    },
    Talk(Exchange),
    Page {
        page: u16,
        write: Option<Written>,
        /// As in [`Work::Listen`].
        seconds: u32,
    },
    /// Only the field, for whoever measures it.
    Field,
    /// Says what is on the chip of the Ultralight in hand.
    Chip,
    /// Says whether there is a place for a file.
    Room {
        path: Line,
    },
    /// Says who makes the chips with this number.
    Maker {
        code: u8,
    },
}

impl Part {
    /// What people know of it, when it is something of that.
    pub(crate) const fn about(self) -> Option<About> {
        match self {
            Self::Known => Some(About::Card),
            Self::Ticket(at) => Some(About::Ticket(at)),
            Self::Use(at) => Some(About::Use(at)),
            _ => None,
        }
    }
}

impl Level {
    /// Whether its rows are what people know of the card, and not what is in its memory.
    pub(crate) const fn is_known(self) -> bool {
        matches!(self, Self::Tickets | Self::History)
    }
}

impl Work {
    /// Reads a card from its beginning, for as long as it takes one to come.
    pub const fn read(ways: As) -> Self {
        Self::Read { ways, goes_on: false, family: ways.family(), seconds: 0 }
    }

    /// The card that it is about, when it says that.
    pub(crate) fn of(&self) -> Option<&Source> {
        match self {
            Self::Use { of, .. } | Self::CopyTo { of, .. } | Self::OpenIt { of, .. } | Self::Listen { of, .. } => {
                Some(of)
            }
            _ => None,
        }
    }
}

/// What the device is for whatever is on its back. Each takes a driver of its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Reader,
    Card,
}

impl Work {
    /// None while it only looks at a card in hand or in a file, as most do.
    pub const fn role(&self) -> Option<Role> {
        Some(match self {
            Self::Read { .. }
            | Self::Look
            | Self::Copy { .. }
            | Self::CopyTo { .. }
            | Self::Prepare { .. }
            | Self::Unlock { .. }
            | Self::OpenIt { .. }
            | Self::Scan { .. }
            | Self::Talk(_)
            | Self::Page { .. }
            | Self::Field => Role::Reader,
            Self::Use { .. } | Self::Listen { .. } => Role::Card,
            Self::Begin
            | Self::Open { .. }
            | Self::Know { .. }
            | Self::Sum
            | Self::Names { .. }
            | Self::Save { .. }
            | Self::Keep { .. }
            | Self::Draft
            | Self::Throw
            | Self::Make { .. }
            | Self::Change { .. }
            | Self::TakeAny { .. }
            | Self::Store { .. }
            | Self::Edit { .. }
            | Self::Undo { .. }
            | Self::Tell { .. }
            | Self::Uses { .. }
            | Self::Show { .. }
            | Self::List { .. }
            | Self::Bytes { .. }
            | Self::Facts { .. }
            | Self::Contents { .. }
            | Self::Chip
            | Self::Room { .. }
            | Self::Maker { .. }
            | Self::Log { .. }
            | Self::SaveLog { .. } => return None,
        })
    }
}

impl oxiflipper_ui::Work for Work {
    fn needs(&self) -> Needs {
        match self.role() {
            None => Needs::NOTHING,
            Some(Role::Reader) => Needs::NFC,
            Some(Role::Card) => Needs::NFC_CARD,
        }
    }

    fn effect(&self) -> Effect {
        match self {
            Self::Begin
            | Self::Open { .. }
            | Self::Know { .. }
            | Self::Sum
            | Self::Names { .. }
            | Self::Make { .. }
            | Self::Tell { .. }
            | Self::Uses { .. }
            | Self::Show { .. }
            | Self::List { .. }
            | Self::Bytes { .. }
            | Self::Facts { .. }
            | Self::Contents { .. }
            | Self::Log { .. }
            | Self::Chip
            | Self::Room { .. }
            | Self::Maker { .. }
            // It touches nothing that has a name.
            | Self::Draft
            | Self::Throw
            // It is in no file yet.
            | Self::Change { path: None, .. }
            | Self::TakeAny { path: None, .. } => Effect::Reads,
            Self::Read { .. }
            | Self::Look
            | Self::Prepare { .. }
            | Self::Scan { .. }
            | Self::Page { write: None, .. } => Effect::Listens,
            Self::Save { .. } | Self::Store { .. } | Self::SaveLog { .. } => Effect::Changes,
            Self::Change { .. }
            | Self::Edit { .. }
            | Self::TakeAny { .. }
            | Self::Undo { .. }
            | Self::Keep { .. } => Effect::Replaces,
            Self::Use { .. } | Self::Listen { .. } | Self::Field => Effect::Sends,
            // Some of the commands of a card write to it, and nobody here knows which.
            Self::Talk(_)
            | Self::Page { .. }
            | Self::Copy { .. }
            | Self::CopyTo { .. }
            | Self::Unlock { .. }
            | Self::OpenIt { .. } => Effect::WritesTag,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Begin => "nfc.begin",
            Self::Open { .. } => "nfc.open.file",
            Self::Know { .. } => "nfc.know",
            Self::Read { .. } => "nfc.read",
            Self::Sum => "nfc.sum",
            Self::Use { .. } => "nfc.use",
            Self::Names { .. } => "nfc.names",
            Self::Save { .. } | Self::Store { .. } => "nfc.save",
            Self::Keep { .. } => "nfc.keep",
            Self::Draft => "nfc.draft",
            Self::Throw => "nfc.throw",
            Self::Make { .. } => "nfc.make",
            Self::Change { .. } | Self::Edit { .. } | Self::TakeAny { .. } => "nfc.edit",
            Self::Undo { .. } => "nfc.undo",
            Self::Tell { .. } | Self::Uses { .. } => "nfc.tell",
            Self::Show { .. } => "nfc.show",
            Self::List { .. } | Self::Contents { .. } => "nfc.contents",
            Self::Facts { .. } => "nfc.facts",
            Self::Bytes { .. } => "nfc.data",
            Self::Log { .. } => "nfc.log",
            Self::SaveLog { .. } => "nfc.log.save",
            Self::Look => "nfc.look",
            Self::Copy { .. } | Self::CopyTo { .. } => "nfc.copy",
            Self::Prepare { .. } => "nfc.prepare",
            Self::Unlock { .. } | Self::OpenIt { .. } => "nfc.open",
            Self::Listen { .. } => "nfc.listen",
            Self::Scan { .. } => "nfc.scan",
            Self::Talk(_) => "nfc.send",
            Self::Page { write: None, .. } => "page.read",
            Self::Page { .. } => "page.write",
            Self::Field => "nfc.field",
            Self::Chip => "nfc.chip",
            Self::Room { .. } => "nfc.room",
            Self::Maker { .. } => "nfc.maker",
        }
    }
}

/// Where the card is while something needs it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub enum Place {
    #[default]
    Here,
    /// It left, and is waited for.
    Away,
    Another,
    /// It is there, and nothing that it says can be understood.
    Unclear,
}

/// How a copy ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Copied {
    /// Written and read back.
    Done,
    /// So many parts are as they were.
    Partly(u16),
    Same,
    Password,
    Locked,
    NotTaken,
    /// It has no place for a message, and one can be made. Nothing was written.
    NoPlace,
    /// It ended in the middle. This is the last page that is as in the card, and the ones after it may be as they were. One
    /// that holds a message has none then, and no page.
    Cut(Option<u16>),
    /// The person said yes to another one, or it is of another kind. Nothing was written.
    Another,
    /// None came.
    Nobody,
}

impl Copied {
    /// Before it are the number of the tag and its locks, which no copy changes.
    const FIRST_PAGE: u16 = 4;

    /// How many pages of a tag are as in the card when the writing is at this one.
    pub(crate) fn done(at: u16) -> u32 {
        at.saturating_sub(Self::FIRST_PAGE).into()
    }

    /// The last of so many.
    pub(crate) const fn last(done: u32) -> u16 {
        Self::FIRST_PAGE - 1 + done as u16
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Unlocked {
    All {
        read: u16,
        total: u16,
    },
    Some {
        read: u16,
        total: u16,
    },
    /// A SLIX-L, which says its number again.
    Shown(Uid),
    Already,
    Wrong,
    NoPassword,
    /// Not the tag in hand.
    Another,
    /// None came.
    Nobody,
    /// It could lock itself, and the program did not say that it may.
    Risky,
}

impl Unlocked {
    /// Whether the card in hand is open now, at least a part of it.
    pub(crate) const fn is_open(&self) -> bool {
        matches!(self, Self::All { .. } | Self::Some { .. } | Self::Shown(_) | Self::Already)
    }
}

/// Whether a file can get this name.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Room {
    Free,
    NoFolder,
    Taken,
}

/// What an Ultralight or an NTAG says of itself.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Chip {
    pub model: Model,
    pub uid: Uid,
    /// As people write it.
    pub atqa: [u8; 2],
    pub sak: u8,
    /// The first ones, of which one that was not read has zeros.
    pub pages: [[u8; 4]; 4],
    pub read: u16,
    pub total: u16,
    /// None is for one that it does not have, or does not say.
    pub counters: [Option<u32>; 3],
    pub tearing: [Option<u8>; 3],
    pub version: Option<[u8; 8]>,
    pub signature: Option<[u8; 32]>,
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the texts in")]
pub enum Found {
    /// What the memory says of it. The names come with [`Found::Known`].
    Card(Unnamed),
    /// A card is there that another part of the area reads.
    Near(Family),
    /// Somebody else had the memory, so the file of the card in hand has to be read again. Nothing was done.
    Gone,
    /// It is there before [`Found::Known`], because with it that would be much larger than all else.
    Title(Option<Line>),
    Known(Known),
    Facts(Told),
    /// Nothing is in hand, or nothing came.
    NoCard,
    /// Why the file does not open, before the work says that it failed.
    Broken(Wrong),
    Hearing(Hearing),
    Place(Place),
    /// Whether a reader said something, and how many frames there were.
    Spoke(u32),
    /// It wrote, and whether the file of the card has that too.
    Wrote {
        is_kept: bool,
    },
    Free(Free),
    /// Something has the name already, and this one is free. Nothing was saved.
    Taken(Line),
    /// Where the new file is.
    Saved {
        path: Line,
        revision: u32,
    },
    /// Whether the draft has the card in hand. Without an SD card it has not.
    Drafted(bool),
    Lines(Handful),
    Count(u16),
    Row {
        at: u16,
        entry: Entry,
    },
    Bytes(Window),
    /// The bytes of a place that a program named.
    Within(Data, Window),
    /// Or the places in it, from this row on, and how many there are.
    Parts {
        level: Level,
        lines: Text<320>,
        next: u32,
        total: u32,
    },
    Log(LogWindow),
    /// What is on the back, or nothing for a while.
    There(Option<There>),
    Copied(Copied),
    Prepared {
        secret: Secret,
        risk: Risk,
    },
    Unlocked(Unlocked),
    /// The password that the reader of the tag said.
    Said([u8; 4]),
    /// A reader is there and says no password.
    SaysNothing,
    /// Every way in which the card answers, for a person, for a program and for a command.
    Speaks(Speaks),
    /// The same until now, and another part goes on with it. None is when the card left meanwhile, so it begins again.
    Scanned(Option<Speaks>),
    Talked(Uid, Answers, Talked),
    Paged(Uid, Paged),
    Chip(Chip),
    Room(Room),
    Maker(Option<Text<48>>),
    /// The chip does not work.
    Fault(NearFault),
}
