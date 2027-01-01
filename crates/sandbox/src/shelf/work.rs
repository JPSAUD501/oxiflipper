// SPDX-License-Identifier: GPL-3.0-only

use embassy_futures::select::{Either, select};
use oxiflipper_calls::LONGEST_CARD;
use oxiflipper_design::{Line, Text};
use oxiflipper_kit::{Group, Right as KitRight, Rights as KitRights};
use oxiflipper_ports::{
    Files, Slot,
    mods::{About, Answer, Delete, Installed, Key, Kin, Listed, Refusal, Right, Rights, Trouble, Trust, Wiring},
};
use oxiflipper_storage::Error;
use oxiflipper_trash::{Put, Who, clear, find_free, is_same, make_way, measure, put, room, split};

use super::{
    APPS, DATA, Keeper, Machine, OWN,
    counter::{Counter, Item, Question, Reply, Target},
    file::{self, Reader, both, is_listed, kit_right, license, trouble},
    grants::{Grant, HomeName, Known},
    path,
    record::Record,
};
use crate::{
    apart::apart,
    package::{Checked, Package},
};

/// Where a mod is until all of it is checked.
const NEW: &str = "/ext/.mods/new.oxi";

/// Between two steps of the bar, in bytes.
const PIECE: u32 = 16 * 1024;

/// What the person says of a mod.
enum Said {
    /// It may open.
    Yes(Kin),
    Allowed(Right, bool),
}

impl<M: Machine> Keeper<'_, M> {
    /// All that only reads, or that is one change.
    pub(super) async fn answer(&mut self, counter: &Counter, question: Question) -> Result<Answer, Trouble> {
        match question {
            Question::Folders => {
                self.index.look_again();
                self.each(async |_, record| {
                    if let Some(group) = Text::whole(record.group()).filter(|_| record.is_first)
                        && !record.group().is_empty()
                    {
                        counter.offer(Item::Folder(group)).await;
                    }
                })
                .await
            }
            Question::List { is_first } => {
                if is_first {
                    self.index.look_again();
                }
                self.each(async |files, record| {
                    // Only of those that are shown somebody looks how large their files are.
                    if counter.offer(Item::Row(record.clone())).await == Reply::Wants
                        && let Some(key) = record.key()
                    {
                        let Record { name, icon, bytes, refused, folder, .. } = record;
                        let its = file_bytes(files, folder.as_str()).await.unwrap_or_default();
                        let listed = Listed { key, name, icon, bytes: bytes.saturating_add(its), refused };
                        counter.offer(Item::Listed(listed)).await;
                    }
                })
                .await
            }
            Question::About(target) => {
                let path = match &target {
                    Target::Key(key) => self.path_of(key).await?,
                    Target::Path(path) => path.clone(),
                };
                let about = self.about(path.as_str()).await?;
                counter.offer(Item::About(about)).await;
                Ok(Answer::Done)
            }
            Question::Trust { key, kin } => self.hear(&key, Said::Yes(kin)).await,
            Question::Allow { key, right, is_allowed } => self.hear(&key, Said::Allowed(right, is_allowed)).await,
            // No script waits here. Whoever runs them has their end.
            Question::Explain { protocol, file } => self.explain(counter, protocol, &file).await.map(|()| Answer::Done),
            Question::Open(_) | Question::Install { .. } | Question::Delete { .. } => Err(Trouble::Failed),
        }
    }

    /// Goes through the list, and gives how many there are.
    async fn each(&mut self, mut each: impl AsyncFnMut(&mut Files<'_>, Record)) -> Result<Answer, Trouble> {
        let count = self.count().await?;
        let mut files = Files::new(self.card);
        let mut list = self.index.open(&mut files).await?;
        for at in 0..count {
            let record = self.index.read(&mut files, &mut list, at).await?;
            each(&mut files, record).await;
        }
        Ok(Answer::Count(count))
    }

    async fn about(&mut self, whole: &str) -> Result<About, Trouble> {
        let language = self.machine.language();
        let place = path(whole).map_err(trouble)?;
        let mut file = Reader::open(self.card, place).await.map_err(trouble)?;
        let mut room = [0; LONGEST_CARD];
        let bytes = file.size();
        let package = match Package::look(&mut file, &mut room).await.map_err(file::refused) {
            Ok(package) => package,
            Err(Trouble::Refused(refusal)) => return Ok(unknown(whole, bytes, refusal)),
            Err(trouble) => return Err(trouble),
        };
        let mut files = Files::new(self.card);
        let card = &package.card;
        let known = self.grants.find(&mut files, &package).await.map_err(trouble)?;
        let allowed = known.allowed();
        let mut rights = Rights::default();
        for right in Right::ALL {
            if card.rights.has(kit_right(right)) {
                rights.set(right, allowed.is_some_and(|allowed| allowed.rights().has(kit_right(right))));
            }
        }
        let file_bytes = match &known.folder {
            Some(folder) => file_bytes(&mut files, folder.as_str()).await,
            None => None,
        };
        let id = Text::whole(card.id).filter(|_| !card.id.is_empty());
        let refused = (id.is_none() || known.folder.is_none()).then_some(Refusal::Damaged);
        Ok(About {
            key: Key::Mod(id.unwrap_or_default()),
            name: Text::of(both(card.name, language)),
            purpose: Text::of(both(card.purpose, language)),
            version: Text::of(card.version),
            maker: Text::of(card.maker),
            trust: if allowed.is_some() { Trust::Accepted } else { Trust::Unknown },
            bytes,
            file_bytes,
            folder: known.folder.unwrap_or_default(),
            before: known.before.map(|before| before.name),
            rights,
            wiring: Wiring::default(),
            // Its file has no word of its own for that yet. What sends also hears, but for an infrared remote.
            transmits: [KitRight::Radio, KitRight::Card].into_iter().any(|right| card.rights.has(right)),
            is_for_fun: matches!(card.group, Group::Games | Group::Media),
            made_for: Text::of(card.made_for),
            here: Text::of(env!("CARGO_PKG_VERSION")),
            license: Text::of(license(card.license)),
            path: Text::of(whole),
            refused,
        })
    }

    async fn hear(&mut self, key: &Key, said: Said) -> Result<Answer, Trouble> {
        let whole = self.path_of(key).await?;
        self.keep(whole.as_str(), said).await.map(|()| Answer::Done)
    }

    /// Reads all of a package, and keeps what the person said about this very file.
    async fn keep(&self, whole: &str, said: Said) -> Result<(), Trouble> {
        let mut file = Reader::open(self.card, path(whole).map_err(trouble)?).await.map_err(trouble)?;
        let mut room = [0; LONGEST_CARD];
        let checked = Checked::new(&mut file, &mut room).await.map_err(file::refused)?;
        let card = &checked.package().card;
        let mut files = Files::new(self.card);
        let known = self.grants.find(&mut files, checked.package()).await.map_err(trouble)?;
        let grant = match said {
            // What they allowed it before stays.
            Said::Yes(_) if known.allowed().is_some() => return Ok(()),
            Said::Yes(kin) => {
                let folder = known.folder.clone().ok_or(Trouble::Refused(Refusal::Damaged))?;
                let (folder, before) = match (known.own(), kin) {
                    // It comes back after somebody deleted it.
                    (Some(own), _) => (folder, Some(own.allowed)),
                    (None, Kin::Another) => (folder, None),
                    (None, Kin::Newer) => {
                        let before = known.before.as_ref().ok_or(Trouble::Unsigned)?;
                        (before.folder.clone(), Some(before.allowed))
                    }
                };
                // It may open. What it may do besides that is asked for each right.
                let allowed = checked.allow(KitRights::NONE, before.as_ref());
                Grant::new(card.id, folder, Text::of(both(card.name, self.machine.language())), allowed)
            }
            Said::Allowed(right, is_allowed) => {
                let own = known.own().filter(|own| !own.is_deleted).ok_or(Trouble::Unsigned)?;
                let rights = file::with(own.allowed.rights(), kit_right(right), is_allowed);
                Grant { allowed: checked.allow(rights, Some(&own.allowed)), ..own.clone() }
            }
        };
        self.grants.keep(&mut files, &grant).await.map_err(trouble)
    }

    pub(super) async fn install(
        &mut self,
        counter: &Counter,
        from: &str,
        group: &str,
        is_unsigned: bool,
    ) -> Result<Installed, Trouble> {
        let name = split(from).1;
        if !is_listed(name) || group.contains(['/', '\\']) || group.starts_with('.') {
            return Err(Trouble::Failed);
        }
        // Until it is checked nothing of the card changes, so there it can stop.
        let copied = select(apart(|| self.bring(counter, from, is_unsigned)), counter.given_up()).await;
        let installed = match copied {
            Either::First(Ok(new)) => apart(|| self.put_in(counter, new, group, name)).await,
            Either::First(Err(trouble)) => Err(trouble),
            Either::Second(()) => Err(Trouble::Failed),
        };
        if installed.is_err() {
            let _ = self.throw_away().await;
        }
        self.index.look_again();
        installed
    }

    async fn throw_away(&self) -> Result<(), Error> {
        match Files::new(self.card).delete(path(NEW)?).await {
            Err(Error::NotFound) => Ok(()),
            end => end,
        }
    }

    /// Copies it to where nobody looks, and checks the copy.
    async fn bring(&mut self, counter: &Counter, from: &str, is_unsigned: bool) -> Result<Installed, Trouble> {
        let mut file = Reader::open(self.card, path(from).map_err(trouble)?).await.map_err(trouble)?;
        let total = file.size();
        let mut room = [0; LONGEST_CARD];
        let checked = Checked::new(&mut file, &mut room).await.map_err(file::refused)?;
        let card = &checked.package().card;
        let mut files = Files::new(self.card);
        let known = self.grants.find(&mut files, checked.package()).await.map_err(trouble)?;
        if !is_unsigned && known.allowed().is_none() {
            return Err(Trouble::Unsigned);
        }
        let id = Text::whole(card.id).filter(|_| !card.id.is_empty() && known.folder.is_some());
        let id = id.ok_or(Trouble::Refused(Refusal::Damaged))?;
        let version = Text::of(card.version);
        let wanted = checked.allow(KitRights::NONE, None);

        self.throw_away().await.map_err(trouble)?;
        make_way(&mut files, OWN).await.map_err(trouble)?;
        let mut old = files.open(path(from).map_err(trouble)?).await.map_err(trouble)?;
        let mut saving = files.save(path(NEW).map_err(trouble)?).await.map_err(trouble)?;
        let mut done = 0;
        while done < total {
            let next = total.min(done + PIECE);
            saving.copy(&mut old, done.into()..next.into()).await.map_err(trouble)?;
            done = next;
            counter.show(Item::Progress(done, total));
        }
        saving.finish().await.map_err(trouble)?;
        let mut file = Reader::open(self.card, path(NEW).map_err(trouble)?).await.map_err(trouble)?;
        let copied = Checked::new(&mut file, &mut room).await.map_err(file::refused)?;
        if !copied.package().is(&wanted) {
            return Err(Trouble::Failed);
        }
        Ok(Installed { id, version, replaced: None })
    }

    /// This one gets its place, and then the one from before goes to the trash. So whatever goes wrong, there is one.
    async fn put_in(
        &mut self,
        counter: &Counter,
        new: Installed,
        group: &str,
        name: &str,
    ) -> Result<Installed, Trouble> {
        let key = Key::Mod(new.id.clone());
        let old = match self.path_of(&key).await {
            Ok(path) => Some(path),
            Err(Trouble::NotFound) => None,
            Err(trouble) => return Err(trouble),
        };
        let mut files = Files::new(self.card);
        let mut whole = move_in(&mut files, group, name).await.map_err(trouble)?;
        let mut replaced = None;
        if let Some(old) = &old {
            replaced = Some(self.version_of(old.as_str()).await);
            if let Err(error) = self.throw(counter, old.as_str(), None).await {
                let _ = files.delete(path(whole.as_str()).map_err(trouble)?).await;
                return Err(trouble(error));
            }
            // Until now that one had the name.
            let wanted = place_of(group, name);
            if is_same(old.as_str(), wanted.as_str())
                && files
                    .rename(path(whole.as_str()).map_err(trouble)?, path(old.as_str()).map_err(trouble)?)
                    .await
                    .is_ok()
            {
                whole = old.clone();
            }
        }
        // Whoever installs it said that it may open. Only the person says that it is a newer version of what they have, so
        // that is asked when it opens, as is one for which this could not be written.
        if self.known_of(whole.as_str()).await.is_ok_and(|known| known.before.is_none()) {
            let _ = self.keep(whole.as_str(), Said::Yes(Kin::Another)).await;
        }
        Ok(Installed { replaced, ..new })
    }

    async fn version_of(&self, whole: &str) -> Text<16> {
        let Ok(path) = path(whole) else { return Text::default() };
        let Ok(mut file) = Reader::open(self.card, path).await else { return Text::default() };
        let mut room = [0; LONGEST_CARD];
        match Package::look(&mut file, &mut room).await {
            Ok(package) => Text::of(package.card.version),
            Err(_) => Text::default(),
        }
    }

    /// What is known of the package in this file. Of one that cannot be read nothing is.
    async fn known_of(&self, whole: &str) -> Result<Known, Trouble> {
        let mut file = match Reader::open(self.card, path(whole).map_err(trouble)?).await.map_err(trouble) {
            Ok(file) => file,
            Err(Trouble::Failed) => return Ok(Known::default()),
            Err(trouble) => return Err(trouble),
        };
        let mut room = [0; LONGEST_CARD];
        match Package::look(&mut file, &mut room).await.map_err(file::refused) {
            Ok(package) => self.grants.find(&mut Files::new(self.card), &package).await.map_err(trouble),
            Err(Trouble::Refused(_) | Trouble::Failed) => Ok(Known::default()),
            Err(trouble) => Err(trouble),
        }
    }

    /// Puts the file of a mod in the trash, with its own files when they go too, and gives its number there. A file of which
    /// the card does not know where it is has nothing in it that could come back, and is only deleted. Nobody can read there
    /// which files are its own.
    async fn throw(&self, counter: &Counter, whole: &str, with: Option<&str>) -> Result<Option<u32>, Error> {
        let mut files = Files::new(self.card);
        let mut bytes = measure(&mut files, whole, &mut |_| {}).await?.bytes;
        if let Some(with) = with {
            bytes = bytes.saturating_add(measure(&mut files, with, &mut |_| {}).await?.bytes);
        }
        let space = Slot::new(self.card).space().await?;
        let who = if self.counters.is_front(counter) { Who::Person } else { Who::Program(Text::default()) };
        let thing = Put { path: whole, parts: &[], with, who: &who, when: self.clock.date(), bytes, favorite: None };
        match put(&mut files, thing, room(space.total)).await {
            Err(Error::Corrupt) if with.is_none() => files.delete(path(whole)?).await.map(|()| None),
            thrown => thrown.map(Some),
        }
    }

    pub(super) async fn delete(&mut self, counter: &Counter, key: &Key, how: Delete) -> Result<Option<u32>, Trouble> {
        let count = self.count().await?;
        let mut files = Files::new(self.card);
        let record = self.index.find(&mut files, count, key).await?;
        let whole = Line::from_format(format_args!("{APPS}/{}", record.path.as_str()));
        let known = self.known_of(whole.as_str()).await?;
        let home = match &known.folder {
            Some(folder) if !how.keeps_files => home_of(&mut files, folder).await.map_err(trouble)?,
            _ => None,
        };
        self.index.look_again();

        let number = if how.is_for_good {
            if let Some(home) = &home {
                clear(&mut files, home.as_str(), &mut |_| {}).await.map_err(trouble)?;
            }
            counter.show(Item::Progress(1, 2));
            files.delete(path(whole.as_str()).map_err(trouble)?).await.map_err(trouble)?;
            None
        } else {
            let with = home.as_ref().map(Line::as_str);
            self.throw(counter, whole.as_str(), with).await.map_err(trouble)?
        };
        counter.show(Item::Progress(2, 2));
        if let Some(own) = known.own() {
            // Its folder and its key are its own for as long as it can come back, or its files are there.
            let _ = if how.is_for_good && home_of(&mut files, &own.folder).await == Ok(None) {
                self.grants.forget(&mut files, &own.folder).await
            } else {
                self.grants.keep(&mut files, &Grant { is_deleted: true, ..own.clone() }).await
            };
        }
        Ok(number)
    }
}

/// Where a file of this name is in this group of `apps`.
fn place_of(group: &str, name: &str) -> Line {
    let between = if group.is_empty() { "" } else { "/" };
    Line::from_format(format_args!("{APPS}{between}{group}/{name}"))
}

async fn move_in(files: &mut Files<'_>, group: &str, name: &str) -> Result<Line, Error> {
    let wanted = place_of(group, name);
    let folder = split(wanted.as_str()).0;
    make_way(files, folder).await?;
    let to = find_free(files, folder, name, &[]).await?;
    files.rename(path(NEW)?, path(to.as_str())?).await?;
    Ok(to)
}

/// The folder of a mod, when it is there.
async fn home_of(files: &mut Files<'_>, folder: &HomeName) -> Result<Option<Line>, Error> {
    let home = Line::from_format(format_args!("{DATA}/{}", folder.as_str()));
    match files.stat(path(home.as_str())?).await {
        Ok(_) => Ok(Some(home)),
        Err(Error::NotFound) => Ok(None),
        Err(error) => Err(error),
    }
}

/// How much is in the folder of a mod. None when there is nothing.
async fn file_bytes(files: &mut Files<'_>, folder: &str) -> Option<u32> {
    if folder.is_empty() {
        return None;
    }
    let home = Line::from_format(format_args!("{DATA}/{folder}"));
    let all = measure(files, home.as_str(), &mut |_| {}).await.ok()?;
    (all.files > 0).then(|| u32::try_from(all.bytes).unwrap_or(u32::MAX))
}

/// A file that says nothing about itself has only its name.
fn unknown(whole: &str, bytes: u32, refusal: Refusal) -> About {
    let name = split(whole).1;
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    About {
        key: Key::Mod(Text::of(stem)),
        name: Text::of(stem),
        purpose: Text::default(),
        version: Text::default(),
        maker: Text::default(),
        trust: Trust::Unknown,
        bytes,
        file_bytes: None,
        folder: Text::default(),
        before: None,
        rights: Rights::default(),
        wiring: Wiring::default(),
        transmits: false,
        is_for_fun: false,
        made_for: Text::default(),
        here: Text::of(env!("CARGO_PKG_VERSION")),
        license: Text::default(),
        path: Text::of(whole),
        refused: Some(refusal),
    }
}
