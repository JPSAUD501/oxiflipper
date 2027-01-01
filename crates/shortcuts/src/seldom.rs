// SPDX-License-Identifier: GPL-3.0-only

//! What is done to the files now and then: when the person changes something, once in the life of a card, and after a crash.
//! Where the flash is small its code is somewhere else. So [`Table::keep`](crate::Table::keep) asks for it by [`Seldom`], and
//! nothing that is always there leads here.

use oxiflipper_design::Text;
use oxiflipper_files::{Data, Line, SAVED_HEADER, header};
use oxiflipper_ports::{Files, Saving};
use oxiflipper_services::{calendar::Stamp, record::Record};
use oxiflipper_storage::{Error, File};
use oxiflipper_ui::{Arrow, Arrows, Edit, Target};

use crate::{
    Table,
    crashes::keep_crash,
    keep::{
        ARROWS, INT, Lines, List, Loaded, MOVED, OLD_ARROWS, OURS, OWN_MENU, Reads, Section, arrow_of, is_there, open,
        path, section,
    },
    momentum::{self, OldArrows},
    rows::At,
};

/// What the menu was before it was reset, with each of its rows in our words.
pub const OLD_MENU: &str = "oxiflipper/menu.old.txt";

/// One of these errands.
#[derive(Clone, Copy)]
pub enum Seldom<'s> {
    /// What older versions of the other firmware had elsewhere goes to where it is looked for now.
    MovesOld,
    /// The change to this list that is on the table goes to the card.
    Edits(&'s Table, List),
    /// The arrows that are on the table do.
    Arrows(&'s Table),
    /// The report of a crash, under the date of the start that told it.
    Crash(&'s Record, Stamp),
}

impl Seldom<'_> {
    pub async fn run(self, files: &mut Files<'_>) -> Result<(), Error> {
        match self {
            Self::MovesOld => move_old(files).await,
            Self::Edits(table, list) => match table.edit() {
                Some(change) => edit(files, list, &change).await,
                None => Ok(()),
            },
            Self::Arrows(table) => keep_each_arrow(files, |arrow| table.arrow(arrow)).await,
            Self::Crash(record, when) => keep_crash(files, record, when).await,
        }
    }
}

impl Reads for Saving<'_> {
    async fn piece(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        self.read(file, at, into).await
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

impl Loaded {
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

pub(crate) async fn move_old(files: &mut Files<'_>) -> Result<(), Error> {
    for (from, to) in MOVED {
        take_over(files, from, to).await?;
    }
    turn_old_arrows(files).await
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

/// Writes the arrows. What the other firmware has no words for is in our file only, and it keeps what it had there.
pub async fn keep_arrows(files: &mut Files<'_>, arrows: &Arrows) -> Result<(), Error> {
    keep_each_arrow(files, |arrow| arrows.get(arrow).cloned()).await
}

/// The same for whoever has them somewhere else, one at a time.
async fn keep_each_arrow(files: &mut Files<'_>, get: impl Fn(Arrow) -> Option<Target>) -> Result<(), Error> {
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
