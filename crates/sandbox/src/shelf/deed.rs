// SPDX-License-Identifier: GPL-3.0-only

//! What is looked up of one mod, and what changes one.

use oxiflipper_calls::LONGEST_CARD;
use oxiflipper_design::{Line, Text};
use oxiflipper_kit::{Group, License, Right as KitRight, Rights as KitRights};
use oxiflipper_ports::{
    Here, Missed, PlainFiles, Stand, Stop, but,
    mods::{About, Answer, Delete, Installed, Key, Kin, Refusal, Right, Rights, Trouble, Trust, Wiring},
};
use oxiflipper_storage::Error;
use oxiflipper_trash::{
    Who, is_same,
    plain::{Gone, clear, find_free, make_way, put, weigh},
    room, split,
};

use super::{
    APPS, Done, Errand, OWN,
    counter::{Item, Question, Wanted, What},
    errand::Desk,
    file::{Stored, both, file_bytes, home, is_listed},
    grants::{Grant, HomeName, Known},
    index::path_of,
    path,
};
use crate::package::{Checked, Package};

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

impl Errand<'_> {
    /// One that changes something for good ends by itself when nobody waits for it any more, as soon as it can.
    pub fn work(self, here: &dyn Here) -> Result<Done, Trouble> {
        let never = Stop::new();
        let files = PlainFiles::new(self.card, Stand::new(here, &never));
        let question = self.counter.question().ok_or(Trouble::Failed)?;
        let Question { what, wanted: Wanted { key, file } } = &*question;
        if matches!(what, What::About) && !file.as_str().is_empty() {
            return self.show(files, file.as_str());
        }
        let count = match self.index.count(files, self.language)? {
            Ok(count) => count,
            Err(digest) => return Ok(Done::Unlisted(digest)),
        };
        let find = || path_of(files, count, key);
        let answer = match what {
            What::About => return self.show(files, find()?.as_str()),
            What::Trust(kin) => self.keep(files, find()?.as_str(), Said::Yes(*kin)).map(|()| Answer::Done)?,
            What::Allow(right, is_allowed) => {
                self.keep(files, find()?.as_str(), Said::Allowed(*right, *is_allowed)).map(|()| Answer::Done)?
            }
            What::Install { folder, is_unsigned } => {
                self.index.look_again();
                let from = file.as_str();
                Answer::Installed(self.install(files, count, from, folder.as_str(), *is_unsigned)?)
            }
            What::Delete(how) => {
                self.index.look_again();
                Answer::Trashed(self.delete(files, find()?.as_str(), *how)?)
            }
            _ => return Err(Trouble::Failed),
        };
        self.counter.tell(answer);
        Ok(Done::Answered)
    }

    fn show(&self, files: PlainFiles<'_>, path: &str) -> Result<Done, Trouble> {
        let about = Item::About(self.about(files, path)?);
        Desk { files, counter: self.counter }.offer(about)?;
        Ok(Done::Answered)
    }

    fn about(&self, files: PlainFiles<'_>, whole: &str) -> Result<About, Trouble> {
        let language = self.language;
        let mut stored = Stored::open(files, path(whole)?)?;
        let (bytes, mut room) = (stored.size(), [0; LONGEST_CARD]);
        let package = match Package::look(&mut stored.on(files), &mut room).map_err(Trouble::from) {
            Ok(package) => package,
            Err(Trouble::Refused(refusal)) => return Ok(unknown(whole, bytes, refusal)),
            Err(trouble) => return Err(trouble),
        };
        let card = &package.card;
        let known = self.grants.find(files, &package)?;
        let allowed = known.allowed();
        let mut rights = Rights::default();
        for right in Right::ALL {
            if card.rights.has(kit_right(right)) {
                rights.set(right, allowed.is_some_and(|allowed| allowed.rights().has(kit_right(right))));
            }
        }
        let file_bytes = match &known.folder {
            Some(folder) => file_bytes(files, folder.as_str()),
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

    /// Reads all of a package, and keeps what the person said about this very file.
    fn keep(&self, files: PlainFiles<'_>, whole: &str, said: Said) -> Result<(), Trouble> {
        let mut stored = Stored::open(files, path(whole)?)?;
        let mut room = [0; LONGEST_CARD];
        let checked = Checked::new(&mut stored.on(files), &mut room)?;
        let card = &checked.package().card;
        let known = self.grants.find(files, checked.package())?;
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
                Grant::new(card.id, folder, Text::of(both(card.name, self.language)), allowed)
            }
            Said::Allowed(right, is_allowed) => {
                let own = known.own().filter(|own| !own.is_deleted).ok_or(Trouble::Unsigned)?;
                let rights = with(own.allowed.rights(), kit_right(right), is_allowed);
                Grant { allowed: checked.allow(rights, Some(&own.allowed)), ..own.clone() }
            }
        };
        Ok(self.grants.keep(files, &grant)?)
    }

    fn install(
        &self,
        files: PlainFiles<'_>,
        count: u16,
        from: &str,
        group: &str,
        is_unsigned: bool,
    ) -> Result<Installed, Trouble> {
        let name = split(from).1;
        if !is_listed(name) || group.contains(['/', '\\']) || group.starts_with('.') {
            return Err(Trouble::Failed);
        }
        // Until it is checked nothing of the card changes, so there it can stop.
        let copied = self.bring(files.with(self.counter.gone()), from, is_unsigned);
        let installed = copied.and_then(|new| self.put_in(files, count, new, group, name));
        if installed.is_err() {
            _ = throw_away(files);
        }
        installed
    }

    /// Copies it to where nobody looks, and checks the copy.
    fn bring(&self, files: PlainFiles<'_>, from: &str, is_unsigned: bool) -> Result<Installed, Trouble> {
        let mut stored = Stored::open(files, path(from)?)?;
        let total = stored.size();
        let mut room = [0; LONGEST_CARD];
        let checked = Checked::new(&mut stored.on(files), &mut room)?;
        let card = &checked.package().card;
        let known = self.grants.find(files, checked.package())?;
        if !is_unsigned && known.allowed().is_none() {
            return Err(Trouble::Unsigned);
        }
        let id = Text::whole(card.id).filter(|_| !card.id.is_empty() && known.folder.is_some());
        let id = id.ok_or(Trouble::Refused(Refusal::Damaged))?;
        let version = Text::of(card.version);
        let wanted = checked.allow(KitRights::NONE, None);

        throw_away(files)?;
        make_way(files, OWN)?;
        let mut old = files.open(path(from)?)?;
        files.save(path(NEW)?, &mut |saving| {
            let mut done = 0;
            while done < total {
                let next = total.min(done + PIECE);
                saving.copy(&mut old, done.into()..next.into())?;
                done = next;
                self.counter.show(Item::Progress(done, total));
            }
            Ok(())
        })?;
        let mut stored = Stored::open(files, path(NEW)?)?;
        let copied = Checked::new(&mut stored.on(files), &mut room)?;
        if !copied.package().is(&wanted) {
            return Err(Trouble::Failed);
        }
        Ok(Installed { id, version, replaced: None })
    }

    /// This one gets its place, and then the one from before goes to the trash. So whatever goes wrong, there is one.
    fn put_in(
        &self,
        files: PlainFiles<'_>,
        count: u16,
        new: Installed,
        group: &str,
        name: &str,
    ) -> Result<Installed, Trouble> {
        let old = match path_of(files, count, &Key::Mod(new.id.clone())) {
            Err(Trouble::NotFound) => None,
            old => Some(old?),
        };
        let mut whole = move_in(files, group, name)?;
        let mut replaced = None;
        if let Some(old) = &old {
            replaced = Some(version_of(files, old.as_str()).unwrap_or_default());
            if let Err(missed) = self.throw(files, old.as_str(), None) {
                _ = files.delete(path(whole.as_str())?);
                return Err(missed.into());
            }
            // Until now that one had the name.
            if is_same(old.as_str(), place_of(group, name).as_str())
                && files.rename(path(whole.as_str())?, path(old.as_str())?).is_ok()
            {
                whole = old.clone();
            }
        }
        // Whoever installs it said that it may open. Only the person says that it is a newer version of what they have, so
        // that is asked when it opens, as is one for which this could not be written.
        if self.known_of(files, whole.as_str()).is_ok_and(|known| known.before.is_none()) {
            _ = self.keep(files, whole.as_str(), Said::Yes(Kin::Another));
        }
        Ok(Installed { replaced, ..new })
    }

    /// What is known of the package in this file. Of one that cannot be read nothing is.
    fn known_of(&self, files: PlainFiles<'_>, whole: &str) -> Result<Known, Trouble> {
        let find = || {
            let mut stored = Stored::open(files, path(whole)?)?;
            let mut room = [0; LONGEST_CARD];
            let package = Package::look(&mut stored.on(files), &mut room)?;
            // What goes wrong with the other file is not for this one to hide.
            Ok(self.grants.find(files, &package))
        };
        match find() {
            Ok(known) => Ok(known?),
            Err(Trouble::Refused(_) | Trouble::Failed) => Ok(Known::default()),
            Err(trouble) => Err(trouble),
        }
    }

    /// Puts the file of a mod in the trash, with its own files when they go too, and gives its number there. A file of which
    /// the card does not know where it is has nothing in it that could come back, and is only deleted. Nobody can read there
    /// which files are its own.
    fn throw(&self, files: PlainFiles<'_>, whole: &str, with: Option<&str>) -> Result<Option<u32>, Missed> {
        let mut bytes = files.stat(path(whole)?)?.size;
        if let Some(with) = with {
            bytes = bytes.saturating_add(weigh(files, with)?);
        }
        let who = if self.is_front { Who::Person } else { Who::Program(Text::default()) };
        let gone = Gone { path: whole, with, who: &who, when: self.clock.date(), bytes };
        match put(files, gone, room(files.space()?.total)) {
            Err(Missed::Card(Error::Corrupt)) if with.is_none() => files.delete(path(whole)?).map(|()| None),
            thrown => thrown.map(Some),
        }
    }

    fn delete(&self, files: PlainFiles<'_>, whole: &str, how: Delete) -> Result<Option<u32>, Trouble> {
        let known = self.known_of(files, whole)?;
        let its_home = match &known.folder {
            Some(folder) if !how.keeps_files => home_of(files, folder)?,
            _ => None,
        };

        let mut number = None;
        if how.is_for_good {
            if let Some(home) = &its_home {
                clear(files, home.as_str())?;
            }
            self.counter.show(Item::Progress(1, 2));
            files.delete(path(whole)?)?;
        } else {
            number = self.throw(files, whole, its_home.as_ref().map(Line::as_str))?;
        }
        self.counter.show(Item::Progress(2, 2));
        if let Some(own) = known.own() {
            // Its folder and its key are its own for as long as it can come back, or its files are there.
            _ = if how.is_for_good && home_of(files, &own.folder) == Ok(None) {
                self.grants.forget(files, &own.folder)
            } else {
                self.grants.keep(files, &Grant { is_deleted: true, ..own.clone() })
            };
        }
        Ok(number)
    }
}

fn throw_away(files: PlainFiles<'_>) -> Result<(), Missed> {
    files.delete(path(NEW)?).or_else(but(Error::NotFound))
}

fn version_of(files: PlainFiles<'_>, whole: &str) -> Result<Text<16>, Trouble> {
    let mut stored = Stored::open(files, path(whole)?)?;
    let mut room = [0; LONGEST_CARD];
    Ok(Text::of(Package::look(&mut stored.on(files), &mut room)?.card.version))
}

/// Where a file of this name is in this group of `apps`.
fn place_of(group: &str, name: &str) -> Line {
    let between = if group.is_empty() { "" } else { "/" };
    Line::from_format(format_args!("{APPS}{between}{group}/{name}"))
}

fn move_in(files: PlainFiles<'_>, group: &str, name: &str) -> Result<Line, Missed> {
    let wanted = place_of(group, name);
    let folder = split(wanted.as_str()).0;
    make_way(files, folder)?;
    let to = find_free(files, folder, name)?;
    files.rename(path(NEW)?, path(to.as_str())?)?;
    Ok(to)
}

/// The folder of a mod, when it is there.
fn home_of(files: PlainFiles<'_>, folder: &HomeName) -> Result<Option<Line>, Missed> {
    let home = home(folder.as_str());
    Ok(files.find(path(home.as_str())?)?.map(|_| home))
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

/// The names of licenses are the same in every language.
fn license(license: Option<License>) -> &'static str {
    match license {
        None => "",
        Some(License::Gpl3) => "GPL 3.0",
        Some(License::Lgpl3) => "LGPL 3.0",
        Some(License::Mit) => "MIT",
        Some(License::Bsd2) => "BSD 2-Clause",
        Some(License::Bsd3) => "BSD 3-Clause",
        Some(License::Apache2) => "Apache 2.0",
        Some(License::PublicDomain) => "Public domain",
    }
}

const fn kit_right(right: Right) -> KitRight {
    match right {
        Right::Keyboard => KitRight::Keyboard,
        Right::AllFiles => KitRight::AllFiles,
        Right::Write => KitRight::Write,
        Right::Pins => KitRight::Pins,
        Right::Radio => KitRight::Radio,
        Right::Card => KitRight::Card,
        Right::Internet => KitRight::Internet,
        Right::Accessory => KitRight::Accessory,
        Right::Terminal => KitRight::Terminal,
        Right::Identity => KitRight::Identity,
    }
}

/// These rights, with this one or without it.
fn with(rights: KitRights, right: KitRight, is_allowed: bool) -> KitRights {
    let others = rights.iter().filter(|other| *other != right);
    others.chain(is_allowed.then_some(right)).fold(KitRights::NONE, KitRights::with)
}
