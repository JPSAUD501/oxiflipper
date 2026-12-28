// SPDX-License-Identifier: GPL-3.0-only

//! The files. Nothing here holds a list in memory while the card works, only where each of its rows is written.

use core::ops::ControlFlow;

use oxiflipper_design::Text;
use oxiflipper_files::{Data, Line, SAVED_HEADER, Saved, header, saved_header};
use oxiflipper_ports::{Files, Folder, Path, Saving};
use oxiflipper_stays::Stays;
use oxiflipper_storage::{Error, File};
use oxiflipper_ui::{Arrow, Arrows, Dolphin, Edit, Target};

use crate::{
    MENU,
    momentum::{self, OldArrows},
    rows::{At, Row, Rows},
};

const OURS: &str = "oxiflipper/home.txt";
/// What the menu was before it was reset, with each of its rows in our words.
pub const OLD_MENU: &str = "oxiflipper/menu.old.txt";
const FAVORITES: &str = "favorites.txt";
const THEIR_MENU: &str = ".int/.mainmenu_apps.txt";
const ARROWS: &str = ".int/.desktop_keybinds.txt";
const OLD_ARROWS: &str = ".int/.desktop.keybinds";
const DOLPHIN: &str = ".int/.dolphin.state";
const INT: Folder = Folder::new(".int");
const OXIFLIPPER: Folder = Folder::new("oxiflipper");
/// Where they were before, and where they are looked for now.
const MOVED: [(&str, &str); 8] = [
    (".config/favorites.txt", FAVORITES),
    (".config/mainmenu_apps.txt", THEIR_MENU),
    (".config/xtreme_menu.txt", THEIR_MENU),
    (".config/.desktop.keybinds", OLD_ARROWS),
    (".config/desktop.keybinds", OLD_ARROWS),
    (".config/desktop.settings", ".int/.desktop.settings"),
    (".config/dolphin.state", DOLPHIN),
    (".config/.dolphin.state", DOLPHIN),
];

const DOLPHIN_KIND: u8 = 0xd0;
const DOLPHIN_VERSION: u8 = 1;

/// The menu is what the person made of it, even when it is empty.
const OWN_MENU: &str = "Menu changed: true";

/// Room for the longest path, with what goes before it in our file.
const LONGEST: usize = 288;

/// One of the two lists that are kept row by row.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum List {
    Favorites,
    Menu,
}

/// What of our file a line is of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Section {
    List(List),
    Arrows,
}

impl List {
    const fn theirs(self) -> &'static str {
        match self {
            Self::Favorites => FAVORITES,
            Self::Menu => THEIR_MENU,
        }
    }

    const fn key(self) -> &'static str {
        match self {
            Self::Favorites => "Favorite",
            Self::Menu => "Menu",
        }
    }

    fn read_ours(self, line: &str) -> Option<Target> {
        let (kind, to) = line.strip_prefix(self.key())?.strip_prefix(": ")?.split_once(' ')?;
        Target::read(kind, to)
    }

    fn read_theirs(self, line: &str) -> Option<Target> {
        match self {
            Self::Favorites => momentum::favorite(line),
            Self::Menu if line.starts_with(momentum::MENU_HEADER) => None,
            Self::Menu => momentum::row(line),
        }
    }

    fn as_theirs(self, target: &Target) -> Option<&str> {
        match self {
            Self::Favorites => momentum::as_favorite(target),
            Self::Menu => momentum::as_row(target),
        }
    }

    fn row(self, target: &Target, at: At) -> Row {
        Row::new(target.id(), at, self.as_theirs(target).is_some())
    }

    /// What it has before anybody touched it.
    fn first(self) -> Rows {
        let mut rows = Rows::default();
        if self == Self::Menu {
            (0..)
                .map_while(|at| Some((at, first(at)?)))
                .for_each(|(at, target)| rows.push(self.row(&target, At::First(at))));
        }
        rows
    }
}

fn first(at: u8) -> Option<Target> {
    MENU.get(usize::from(at)).map(|place| Target::Place(Text::of(place.name)))
}

fn section(line: &str) -> Option<Section> {
    let key = line.split_once(':')?.0;
    match key {
        "Favorite" => Some(Section::List(List::Favorites)),
        "Menu" | "Menu changed" => Some(Section::List(List::Menu)),
        key => Arrow::ALL.into_iter().any(|arrow| momentum::key(arrow) == key).then_some(Section::Arrows),
    }
}

/// Whoever can read a file that is open: also while another one is saved.
trait Reads {
    async fn piece(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error>;
}

impl Reads for Files<'_> {
    async fn piece(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        self.read(file, at, into).await
    }
}

impl Reads for Saving<'_> {
    async fn piece(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        self.read(file, at, into).await
    }
}

/// Goes through a file line by line. One that is too long to mean anything here is left out.
struct Lines {
    /// Where the line that was read starts.
    at: u32,
    next: u32,
    length: usize,
    bytes: [u8; LONGEST],
}

impl Lines {
    const fn from(next: u32) -> Self {
        Self { at: 0, next, length: 0, bytes: [0; LONGEST] }
    }

    async fn next(&mut self, card: &mut impl Reads, file: &mut File) -> Result<bool, Error> {
        let mut is_torn = false;
        loop {
            self.at = self.next;
            let count = card.piece(file, self.at.into(), &mut self.bytes).await?;
            if count == 0 {
                return Ok(false);
            }
            let end = self.bytes[..count].iter().position(|byte| *byte == b'\n');
            self.length = end.unwrap_or(count);
            self.next += end.map_or(count, |end| end + 1) as u32;
            let is_over = end.is_some() || count < LONGEST;
            if is_over && !is_torn {
                return Ok(true);
            }
            is_torn = !is_over;
        }
    }

    fn text(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.length]).unwrap_or_default().trim()
    }
}

/// By the folder that is ours to make when it is missing.
fn path(name: &str) -> Result<Path<'_>, Error> {
    let in_folder = |folder: Folder, start| name.strip_prefix(start).map(|rest| folder.path(rest));
    in_folder(OXIFLIPPER, "oxiflipper/").or_else(|| in_folder(INT, ".int/")).unwrap_or_else(|| Folder::CARD.path(name))
}

/// Nothing when it is not there, which is no fault.
async fn open(files: &mut Files<'_>, name: &str) -> Result<Option<File>, Error> {
    match files.open(path(name)?).await {
        Ok(file) => Ok(Some(file)),
        Err(Error::NotFound) => Ok(None),
        Err(error) => Err(error),
    }
}

async fn is_there(files: &mut Files<'_>, name: &str) -> Result<bool, Error> {
    match files.stat(path(name)?).await {
        Ok(_) => Ok(true),
        Err(Error::NotFound) => Ok(false),
        Err(error) => Err(error),
    }
}

async fn write_line(saving: &mut Saving<'_>, parts: &[&str]) -> Result<(), Error> {
    // The end of a line in a name would write a line of its own.
    if parts.iter().any(|part| part.contains(['\n', '\r'])) {
        return Err(Error::BadName);
    }
    for part in parts {
        saving.write(part.as_bytes()).await?;
    }
    saving.write(b"\n").await
}

/// A list as it is now: its rows, and the files where they are written.
struct Loaded {
    list: List,
    ours: Option<File>,
    theirs: Option<File>,
    rows: Rows,
}

impl Loaded {
    fn new(list: List) -> Self {
        Self { list, ours: None, theirs: None, rows: Rows::default() }
    }

    /// Into its own place, because whoever hands over a list has it twice.
    async fn read(&mut self, files: &mut Files<'_>) -> Result<(), Error> {
        let Self { list, ours, theirs, rows } = self;
        *ours = open(files, OURS).await?;
        *theirs = open(files, list.theirs()).await?;
        let mut is_own = *list == List::Favorites;
        if let Some(file) = ours {
            let mut lines = Lines::from(0);
            while lines.next(files, file).await? {
                is_own |= lines.text() == OWN_MENU;
                if let Some(target) = list.read_ours(lines.text()) {
                    rows.push(list.row(&target, At::Ours(lines.at)));
                }
            }
        }
        if !is_own {
            *rows = list.first();
        }
        if let Some(file) = theirs {
            let mut their_rows = Rows::default();
            let mut lines = Lines::from(0);
            while lines.next(files, file).await? {
                if let Some(target) = list.read_theirs(lines.text()) {
                    their_rows.push(list.row(&target, At::Theirs(lines.at)));
                }
            }
            *rows = rows.after(&their_rows);
        }
        Ok(())
    }

    async fn target(&mut self, card: &mut impl Reads, at: At) -> Result<Option<Target>, Error> {
        let (file, offset) = match at {
            At::Ours(offset) => (&mut self.ours, offset),
            At::Theirs(offset) => (&mut self.theirs, offset),
            At::First(at) => return Ok(first(at)),
            At::New => return Ok(None),
        };
        let mut line = Lines::from(offset);
        let Some(file) = file else { return Ok(None) };
        if !line.next(card, file).await? {
            return Ok(None);
        }
        Ok(match at {
            At::Ours(_) => self.list.read_ours(line.text()),
            _ => self.list.read_theirs(line.text()),
        })
    }

    /// The rows as they are after it. It says whether their file is to be written too.
    fn change(&mut self, edit: &Edit) -> bool {
        let added = match edit {
            Edit::Add { target, .. } => Some(self.list.row(target, At::New)),
            Edit::Remove { .. } | Edit::Shift { .. } | Edit::Moved { .. } | Edit::Reset => None,
        };
        let is_shared = self.theirs.is_none() || self.rows.edit_is_shared(edit, added);
        self.rows.edit(edit, added);
        is_shared
    }

    /// Writes our file with these rows in it, and then theirs, which then has the same order.
    async fn save(&mut self, files: &mut Files<'_>, edit: Option<&Edit>, is_shared: bool) -> Result<(), Error> {
        let section = Section::List(self.list);
        let mut saving = files.save(path(OURS)?).await?;
        write_others(&mut saving, self.ours.as_mut(), section).await?;
        self.write(&mut saving, edit).await?;
        saving.finish().await?;
        if is_shared { write_theirs(files, self.list).await } else { Ok(()) }
    }

    async fn write(&mut self, saving: &mut Saving<'_>, edit: Option<&Edit>) -> Result<(), Error> {
        if self.list == List::Menu {
            write_line(saving, &[OWN_MENU]).await?;
        }
        for at in 0..self.rows.all().len() {
            let target = match (self.rows.all()[at].at(), edit) {
                (At::New, Some(Edit::Add { target, .. })) => Some(target.clone()),
                (at, _) => self.target(saving, at).await?,
            };
            let Some(mut target) = target else { continue };
            if let Some(Edit::Moved { from, to }) = edit {
                target = target.moved(from.as_str(), to.as_str()).unwrap_or(target);
            }
            let (kind, to) = target.parts();
            write_line(saving, &[self.list.key(), ": ", kind, " ", to]).await?;
        }
        Ok(())
    }
}

/// The header, and what our file has of everything else.
async fn write_others(saving: &mut Saving<'_>, ours: Option<&mut File>, but: Section) -> Result<(), Error> {
    saving.write_text(header("Oxiflipper Home", 1)).await?;
    let Some(ours) = ours else { return Ok(()) };
    let mut lines = Lines::from(0);
    while lines.next(saving, ours).await? {
        if section(lines.text()).is_some_and(|section| section != but) {
            write_line(saving, &[lines.text()]).await?;
        }
    }
    Ok(())
}

async fn write_theirs(files: &mut Files<'_>, list: List) -> Result<(), Error> {
    let Some(mut ours) = open(files, OURS).await? else { return Ok(()) };
    let mut saving = files.save(path(list.theirs())?).await?;
    if list == List::Menu {
        write_line(&mut saving, &[momentum::MENU_HEADER, "1"]).await?;
    }
    let mut lines = Lines::from(0);
    while lines.next(&mut saving, &mut ours).await? {
        let target = list.read_ours(lines.text());
        if let Some(line) = target.as_ref().and_then(|target| list.as_theirs(target)) {
            write_line(&mut saving, &[line]).await?;
        }
    }
    saving.finish().await
}

/// Goes through a list, for whoever has something else to ask of the card between two rows.
pub struct Reading {
    loaded: Loaded,
    next: usize,
}

impl Reading {
    /// The menu without a file, or without a card, is as it comes.
    pub async fn new(files: &mut Files<'_>, list: List) -> Result<Self, Error> {
        let mut reading = Self::of(list);
        reading.read(files).await?;
        Ok(reading)
    }

    fn of(list: List) -> Self {
        Self { loaded: Loaded::new(list), next: 0 }
    }

    async fn read(&mut self, files: &mut Files<'_>) -> Result<(), Error> {
        let Loaded { list, .. } = self.loaded;
        match self.loaded.read(files).await {
            Err(Error::Gone) if list == List::Menu => {
                (self.loaded.ours, self.loaded.theirs) = (None, None);
                self.loaded.rows = list.first();
                Ok(())
            }
            read => read,
        }
    }

    /// Whether the files have more rows than the ones that come. There is room for the place of
    /// [`Favorites::MOST`](oxiflipper_ui::Favorites::MOST).
    pub const fn is_cut(&self) -> bool {
        self.loaded.rows.is_cut()
    }

    /// The next row, with its place in the list.
    pub async fn next(&mut self, files: &mut Files<'_>) -> Result<Option<(usize, Target)>, Error> {
        while let Some(row) = self.loaded.rows.all().get(self.next).copied() {
            let at = self.next;
            self.next += 1;
            if let Some(target) = self.loaded.target(files, row.at()).await? {
                return Ok(Some((at, target)));
            }
        }
        Ok(None)
    }
}

/// Gives each row of a list, in its order, and says whether there are more: see [`Reading::is_cut`].
pub async fn each(
    files: &mut Files<'_>,
    list: List,
    mut each: impl FnMut(usize, Target) -> ControlFlow<()>,
) -> Result<bool, Error> {
    // Read where it stays, because what goes from place to place is on the stack twice.
    let mut reading = Reading::of(list);
    reading.read(files).await?;
    while let Some((at, target)) = reading.next(files).await? {
        if each(at, target).is_break() {
            break;
        }
    }
    Ok(reading.is_cut())
}

/// Does to the files what was done on the device. After an [`Edit::Moved`] the list is to be read again.
pub async fn edit(files: &mut Files<'_>, list: List, edit: &Edit) -> Result<(), Error> {
    let mut loaded = Loaded::new(list);
    loaded.read(files).await?;
    // What is written has only the rows that were read, and the rest would be gone.
    if loaded.rows.is_cut() {
        return Err(Error::TooLarge);
    }
    if *edit == Edit::Reset {
        return reset(files, &mut loaded).await;
    }
    let is_shared = loaded.change(edit);
    loaded.save(files, Some(edit), is_shared).await
}

/// The list as it came, for both firmwares. What the person had made of the menu stays in [`OLD_MENU`], and one that is as
/// it came does not take its place.
async fn reset(files: &mut Files<'_>, loaded: &mut Loaded) -> Result<(), Error> {
    let list = loaded.list;
    if list == List::Menu && !loaded.rows.is_like(&list.first()) {
        let mut saving = files.save(path(OLD_MENU)?).await?;
        write_others(&mut saving, None, Section::List(list)).await?;
        loaded.write(&mut saving, None).await?;
        saving.finish().await?;
    }
    loaded.rows = list.first();
    loaded.save(files, None, true).await
}

/// What is read whole when a card is put in.
#[derive(Default)]
pub struct Brought {
    pub arrows: Arrows,
    /// Nothing when the card has none, and then that of the device goes on.
    pub dolphin: Option<Dolphin>,
}

/// Reads what the other firmware left, from wherever its versions kept it.
pub async fn bring(files: &mut Files<'_>) -> Result<Brought, Error> {
    let mut arrows = Arrows::default();
    let dolphin = bring_each(files, |arrow, target| arrows.bring(arrow, target)).await?;
    Ok(Brought { arrows, dolphin })
}

/// The same for whoever has a place for the arrows, which is as they come before this.
pub(crate) async fn bring_each(
    files: &mut Files<'_>,
    arrow: impl FnMut(Arrow, Option<Target>),
) -> Result<Option<Dolphin>, Error> {
    for (from, to) in MOVED {
        take_over(files, from, to).await?;
    }
    turn_old_arrows(files).await?;
    arrows(files, arrow).await?;
    dolphin(files).await
}

/// The one of today stays, and the older one is then only out of the way.
async fn take_over(files: &mut Files<'_>, from: &str, to: &str) -> Result<(), Error> {
    if !is_there(files, from).await? {
        return Ok(());
    }
    let from_path = path(from)?;
    if !is_there(files, to).await? {
        make_int(files).await?;
        return files.rename(from_path, path(to)?).await;
    }
    let old = Text::<64>::from_format(format_args!("{from}.old"));
    match files.rename(from_path, path(old.as_str())?).await {
        Err(Error::Exists) => Ok(()),
        done => done,
    }
}

async fn make_int(files: &mut Files<'_>) -> Result<(), Error> {
    match files.make_folder(INT.itself()).await {
        Err(Error::Exists) => Ok(()),
        done => done,
    }
}

async fn turn_old_arrows(files: &mut Files<'_>) -> Result<(), Error> {
    if is_there(files, ARROWS).await? {
        return Ok(());
    }
    let Some(mut file) = open(files, OLD_ARROWS).await? else { return Ok(()) };
    let mut bytes = [0; SAVED_HEADER + OldArrows::SIZE + 1];
    let count = files.read(&mut file, 0, &mut bytes).await?;
    let Some(old) = OldArrows::read(&bytes[..count]) else { return Ok(()) };
    let mut saving = files.save(path(ARROWS)?).await?;
    saving.write_text(old.all().map(|(arrow, words)| Line::Field(momentum::key(arrow), Data::Text(words)))).await?;
    saving.finish().await
}

fn arrow_of(line: &str) -> Option<(usize, &str)> {
    let (key, words) = line.split_once(':')?;
    let at = Arrow::ALL.into_iter().position(|arrow| momentum::key(arrow) == key)?;
    Some((at, words.trim()))
}

/// Theirs count, but for those where we have something that they have no words for.
async fn arrows(files: &mut Files<'_>, mut bring: impl FnMut(Arrow, Option<Target>)) -> Result<(), Error> {
    let mut is_ours = [false; Arrow::ALL.len()];
    if let Some(mut file) = open(files, OURS).await? {
        let mut lines = Lines::from(0);
        while lines.next(files, &mut file).await? {
            let Some((at, words)) = arrow_of(lines.text()) else { continue };
            let target = match words.split_once(' ') {
                None if words == "nothing" => None,
                Some((kind, to)) if let Some(target) = Target::read(kind, to) => Some(target),
                _ => continue,
            };
            is_ours[at] = momentum::as_arrow(target.as_ref()).is_none();
            bring(Arrow::ALL[at], target);
        }
    }
    if let Some(mut file) = open(files, ARROWS).await? {
        let mut lines = Lines::from(0);
        while lines.next(files, &mut file).await? {
            if let Some((at, words)) = arrow_of(lines.text())
                && !is_ours[at]
                && let Some(target) = momentum::arrow(words)
            {
                bring(Arrow::ALL[at], target);
            }
        }
    }
    Ok(())
}

/// Writes the arrows. What the other firmware has no words for is in our file only, and it keeps what it had there.
pub async fn keep_arrows(files: &mut Files<'_>, arrows: &Arrows) -> Result<(), Error> {
    keep_each_arrow(files, |arrow| arrows.get(arrow).cloned()).await
}

/// The same for whoever has them somewhere else, one at a time.
pub(crate) async fn keep_each_arrow(files: &mut Files<'_>, get: impl Fn(Arrow) -> Option<Target>) -> Result<(), Error> {
    let mut ours = open(files, OURS).await?;
    let mut saving = files.save(path(OURS)?).await?;
    write_others(&mut saving, ours.as_mut(), Section::Arrows).await?;
    for arrow in Arrow::ALL {
        let key = momentum::key(arrow);
        match get(arrow).as_ref().map(Target::parts) {
            Some((kind, to)) => write_line(&mut saving, &[key, ": ", kind, " ", to]).await?,
            None => write_line(&mut saving, &[key, ": nothing"]).await?,
        }
    }
    saving.finish().await?;

    let mut theirs = open(files, ARROWS).await?;
    let mut saving = files.save(path(ARROWS)?).await?;
    for (at, arrow) in Arrow::ALL.into_iter().enumerate() {
        let mut lines = Lines::from(0);
        let (target, first) = (get(arrow), Arrows::default().get(arrow).cloned());
        let words = match momentum::as_arrow(target.as_ref()) {
            Some(words) => words,
            None => match &mut theirs {
                Some(file) => loop {
                    if !lines.next(&mut saving, file).await? {
                        break None;
                    }
                    if arrow_of(lines.text()).is_some_and(|(row, _)| row == at) {
                        break arrow_of(lines.text()).map(|(_, words)| words);
                    }
                },
                None => None,
            }
            .or_else(|| momentum::as_arrow(first.as_ref()))
            .unwrap_or_default(),
        };
        write_line(&mut saving, &[momentum::key(arrow), ": ", words]).await?;
    }
    saving.finish().await
}

async fn dolphin(files: &mut Files<'_>) -> Result<Option<Dolphin>, Error> {
    let Some(mut file) = open(files, DOLPHIN).await? else { return Ok(None) };
    let mut bytes = [0; SAVED_HEADER + Dolphin::SIZE + 1];
    let count = files.read(&mut file, 0, &mut bytes).await?;
    let saved = Saved::read(DOLPHIN_KIND, &bytes[..count]).ok().filter(|saved| saved.version == DOLPHIN_VERSION);
    Ok(saved.and_then(|saved| saved.data.try_into().ok()).map(Dolphin::read))
}

/// What [`Dolphin::write`] gives, in the file of both.
pub async fn keep_dolphin(files: &mut Files<'_>, state: &[u8; Dolphin::SIZE]) -> Result<(), Error> {
    let mut saving = files.save(path(DOLPHIN)?).await?;
    saving.write(&saved_header(DOLPHIN_KIND, DOLPHIN_VERSION, &[state])).await?;
    saving.write(state).await?;
    saving.finish().await
}
