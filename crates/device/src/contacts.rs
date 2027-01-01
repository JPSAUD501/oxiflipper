// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_console::{Arguments, Around, Command, Commands, Effect, Hears, List, Next, Page, Wrong, Row, commands};

/// How often it looks for news that nobody can wake it for.
const LOOK_EVERY: u64 = 100;

/// The iButton contacts, which are a 1-Wire bus too.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Contacts {
    /// Gives power to the bus and starts to look for all that is on it, or ends that.
    async fn search(&mut self, is_on: bool);
    /// The next one that is there, or none at the end.
    async fn found(&mut self) -> Option<[u8; 8]>;

    /// From here on [`Contacts::read`] has the key that touches it.
    fn start_reading(&mut self);
    fn read(&mut self) -> Option<Key>;
    /// Writes to each blank that touches it.
    fn start_writing(&mut self, key: Key);
    /// None while there is no blank.
    fn written(&mut self) -> Option<Result<(), NotWritten>>;
    fn emulate(&mut self, key: Key);
    /// Ends any of the three.
    fn stop(&mut self);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub kind: KeyKind,
    /// The rest is zeros, when there are less.
    pub bytes: [u8; 8],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyKind {
    Ds1990,
    Ds1992,
    Ds1996,
    Ds1971,
    Ds1420,
    /// Another one of the same maker.
    Dallas,
    Cyfral,
    Metakom,
}

/// The blank is there, and cannot take the key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotWritten;

impl KeyKind {
    const ALL: [(&str, Self); 9] = [
        ("Dallas", Self::Ds1990),
        ("DS1990", Self::Ds1990),
        ("DS1992", Self::Ds1992),
        ("DS1996", Self::Ds1996),
        ("DS1971", Self::Ds1971),
        ("DS1420", Self::Ds1420),
        ("DSGeneric", Self::Dallas),
        ("Cyfral", Self::Cyfral),
        ("Metakom", Self::Metakom),
    ];

    /// Its first letter can be a small one.
    fn of(name: &str) -> Option<Self> {
        let is_it = |kind: &str| {
            kind.is_char_boundary(1)
                && name.is_char_boundary(1)
                && kind[..1].eq_ignore_ascii_case(&name[..1])
                && kind[1..] == name[1..]
        };
        Self::ALL.iter().find(|(kind, _)| is_it(kind)).map(|(_, kind)| *kind)
    }

    fn name(self) -> &'static str {
        match self {
            Self::Cyfral => "Cyfral",
            Self::Metakom => "Metakom",
            Self::Dallas => "(non-specific)",
            _ => "Dallas",
        }
    }

    fn size(self) -> usize {
        match self {
            Self::Cyfral => 2,
            Self::Metakom => 4,
            _ => 8,
        }
    }

    /// Whether there are blanks for it.
    fn is_writable(self) -> bool {
        matches!(self, Self::Ds1990 | Self::Ds1992 | Self::Ds1996 | Self::Ds1971 | Self::Ds1420)
    }
}

pub const LIST: List = commands![
    Row::new("ikey", "<read|write|emulate> <key_type> <key_data>", "Reads an iButton key, writes it or acts as it")
        .words(&["emulate", "read", "write"])
        .alone(),
    Row::new("onewire", "search", "Looks for what is on the 1-Wire bus").words(&["search"]).alone(),
];

const USAGE: Wrong = Wrong::Say(
    "Usage:\r\n\
    ikey read\r\n\
    ikey emulate <key_type> <key_data>\r\n\
    ikey write Dallas <key_data>\r\n\
    \t<key_type> choose from:\r\n\
    \tDallas (8 bytes key_data)\r\n\
    \tCyfral (2 bytes key_data)\r\n\
    \tMetakom (4 bytes key_data), must contain correct parity\r\n\
    \t<key_data> are hex-formatted\r\n",
);

/// `ikey` and `onewire`.
pub struct ContactCommands<C> {
    contacts: C,
}

pub enum Run {
    Search { is_on: bool },
    Key { work: Work, is_on: bool },
}

#[derive(Clone, Copy)]
pub enum Work {
    Read,
    Write(Key),
    Emulate(Key),
}

impl<C: Contacts> ContactCommands<C> {
    pub const fn new(contacts: C) -> Self {
        Self { contacts }
    }

    async fn search(&mut self, is_on: &mut bool, now: u64, page: &mut Page<'_>) -> Next {
        if !*is_on {
            page.text("Search started\r\n");
            *is_on = true;
            self.contacts.search(true).await;
        }
        if let Some(address) = self.contacts.found().await {
            page.text("Found: ").hex(&address).text("\r\n");
            return Next::At(now + LOOK_EVERY);
        }
        page.text("Search finished\r\n");
        self.contacts.search(false).await;
        Next::Done
    }

    fn work(&mut self, work: Work, is_on: &mut bool, now: u64, page: &mut Page<'_>) -> Next {
        if !*is_on {
            *is_on = true;
            match work {
                Work::Read => {
                    page.text("Reading iButton...\r\n");
                    self.contacts.start_reading();
                }
                Work::Write(key) => {
                    page.text("Writing key ");
                    say_key(key, page);
                    self.contacts.start_writing(key);
                }
                Work::Emulate(key) => {
                    page.text("Emulating key ");
                    say_key(key, page);
                    self.contacts.emulate(key);
                }
            }
            page.text("Press Ctrl+C to abort\r\n");
        }
        let is_done = match work {
            Work::Read => self.contacts.read().map(|key| say_key(key, page)),
            Work::Write(_) => self.contacts.written().map(|result| {
                page.text(if result.is_ok() { "Write success\r\n" } else { "Write fail\r\n" });
            }),
            Work::Emulate(_) => return Next::Listen,
        };
        if is_done.is_none() {
            return Next::At(now + LOOK_EVERY);
        }
        self.contacts.stop();
        Next::Done
    }
}

fn say_key(key: Key, page: &mut Page<'_>) {
    page.text(key.kind.name()).text(" ").hex(&key.bytes[..key.kind.size()]).text("\r\n");
}

fn read_key(arguments: &mut Arguments<'_>) -> Result<Key, Wrong> {
    let kind = arguments.word().and_then(KeyKind::of).ok_or(USAGE)?;
    let mut bytes = [0; 8];
    arguments.bytes(&mut bytes[..kind.size()]).ok_or(USAGE)?;
    Ok(Key { kind, bytes })
}

impl<C: Contacts> Commands for ContactCommands<C> {
    type Run = Run;

    const LIST: &'static List = &LIST;

    async fn start(&mut self, command: Command, arguments: &mut Arguments<'_>) -> Result<Run, Wrong> {
        let word = arguments.word();
        if command.name() == "onewire" {
            return match word {
                Some("search") => Ok(Run::Search { is_on: false }),
                _ => Err(Wrong::Say("Usage:\r\nonewire search\r\n")),
            };
        }
        let work = match word {
            Some("read") => Work::Read,
            Some("write") => Work::Write(read_key(arguments)?),
            Some("emulate") => Work::Emulate(read_key(arguments)?),
            _ => return Err(USAGE),
        };
        match work {
            Work::Write(key) if !key.kind.is_writable() => Err(USAGE),
            work => Ok(Run::Key { work, is_on: false }),
        }
    }

    fn effect(run: &Run) -> Effect {
        match run {
            // It gives power to whatever is on the bus.
            Run::Search { .. } => Effect::Changes,
            Run::Key { work: Work::Read, .. } => Effect::Listens,
            Run::Key { work: Work::Write(_), .. } => Effect::WritesTag,
            Run::Key { work: Work::Emulate(_), .. } => Effect::Sends,
        }
    }

    fn hears(_: &Run) -> Hears {
        Hears::OnlyStop
    }

    async fn next(&mut self, run: &mut Run, around: Around<'_, '_>) -> Next {
        match run {
            Run::Search { is_on } => self.search(is_on, around.now, around.page).await,
            Run::Key { work, is_on } => self.work(*work, is_on, around.now, around.page),
        }
    }

    async fn stop(&mut self, run: &mut Run) {
        match run {
            Run::Search { is_on: true } => self.contacts.search(false).await,
            Run::Key { is_on: true, .. } => self.contacts.stop(),
            _ => {}
        }
    }
}
