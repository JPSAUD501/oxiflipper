// SPDX-License-Identifier: GPL-3.0-only

use std::cell::RefCell;
use std::ops::ControlFlow;
use std::rc::Rc;
use std::task::{Context, Poll};

use oxiflipper_design::Text;
use oxiflipper_ports::mods::{
    About, Among, Answer, Ask, Installed, Key, Listed, Next, Right, Rights, Shelf, Trouble, Trust, Which, Wiring,
    is_for,
};

use crate::Card;

/// The mods of a card. They have a name and a page, and nothing in them runs: one that is opened closes at once.
#[derive(Clone)]
pub struct Mods(Rc<Inside>);

struct Inside {
    card: Card,
    items: RefCell<Vec<Item>>,
    opened: RefCell<Vec<String>>,
    trashed: RefCell<Vec<String>>,
    /// What the next one that closes leads to.
    next: RefCell<Option<Next>>,
}

struct Item {
    folder: String,
    about: About,
    /// The files that it opens.
    files: Vec<String>,
}

impl Mods {
    pub fn new(card: Card) -> Self {
        Self(Rc::new(Inside {
            card,
            items: RefCell::default(),
            opened: RefCell::default(),
            trashed: RefCell::default(),
            next: RefCell::default(),
        }))
    }

    /// More than fit on the display, and one in another folder.
    pub fn many(card: Card) -> Self {
        let mods = Self::new(card);
        (0..40).for_each(|at| mods.put("Games", &format!("Game {at:02}")));
        mods.put("Da Ana", "Agenda");
        mods
    }

    /// Puts one with this name in this folder of `apps`.
    pub fn put(&self, folder: &str, name: &str) {
        self.put_for(folder, name, &[]);
    }

    /// The same for one that opens these files, in the words of [`is_for`].
    pub fn put_for(&self, folder: &str, name: &str, files: &[&str]) {
        let files = files.iter().map(|file| (*file).to_owned()).collect();
        self.0.items.borrow_mut().push(Item { files, ..item(folder, name) });
    }

    /// Looks at the one in this place, or changes it.
    ///
    /// # Panics
    ///
    /// When there are not so many.
    pub fn at<T>(&self, at: usize, with: impl FnOnce(&mut About) -> T) -> T {
        with(&mut self.0.items.borrow_mut()[at].about)
    }

    /// Somebody takes this one off the card.
    ///
    /// # Panics
    ///
    /// When there are not so many.
    pub fn remove(&self, at: usize) {
        self.0.items.borrow_mut().remove(at);
    }

    /// The next one that closes leads to this.
    pub fn leads_to(&self, next: Next) {
        self.0.next.replace(Some(next));
    }

    /// The names of those that were opened, one after the other, each with the file that it was given.
    pub fn opened(&self) -> Vec<String> {
        self.0.opened.borrow().clone()
    }

    /// Where the file of each one is.
    pub fn paths(&self) -> Vec<String> {
        self.0.items.borrow().iter().map(|item| item.about.path.as_str().to_owned()).collect()
    }

    pub fn trashed(&self) -> Vec<String> {
        self.0.trashed.borrow().clone()
    }

    fn change<T>(&self, key: &Key, with: impl FnOnce(&mut About) -> T) -> Result<T, Trouble> {
        let mut items = self.0.items.borrow_mut();
        let found = items.iter_mut().find(|item| item.about.key == *key);
        found.map(|item| with(&mut item.about)).ok_or(Trouble::NotFound)
    }

    fn answer(&self, ask: &mut Ask<'_>) -> Result<Answer, Trouble> {
        self.0.card.is_in().then_some(()).ok_or(Trouble::NoCard)?;
        let items = &self.0.items;
        match ask {
            Ask::Folders(each) => {
                let items = items.borrow();
                let mut folders: Vec<_> = items.iter().map(|item| item.folder.as_str()).collect();
                folders.dedup();
                folders.into_iter().for_each(&mut **each);
                Ok(Answer::Count(items.len() as u16))
            }
            Ask::List { of, from, each } => {
                let items = items.borrow();
                let is_in = |item: &&Item| match of {
                    Among::All => true,
                    Among::Keys(keys) => keys.contains(&item.about.key),
                    Among::Opening(path) => item.files.iter().any(|files| is_for(files, path)),
                    Among::Folders(folders) => folders.contains(&item.folder.as_str()),
                    Among::With(word) => item.about.name.as_str().to_lowercase().contains(&word.to_lowercase()),
                };
                let all: Vec<_> = items.iter().filter(is_in).collect();
                for Item { about, .. } in all.iter().skip((*from).into()) {
                    let (key, name) = (about.key.clone(), about.name.clone());
                    let listed = Listed { key, name, icon: None, bytes: about.bytes, refused: about.refused };
                    if let ControlFlow::Break(()) = each(listed) {
                        break;
                    }
                }
                Ok(Answer::Count(all.len() as u16))
            }
            Ask::About { which, show } => {
                let items = items.borrow();
                let is_it = |item: &&Item| match which {
                    Which::Key(key) => item.about.key == **key,
                    Which::Path(path) => item.about.path.as_str() == *path,
                };
                show(items.iter().find(is_it).ok_or(Trouble::NotFound)?.about.clone());
                Ok(Answer::Done)
            }
            Ask::Trust { key, .. } => self.change(key, |about| about.trust = Trust::Accepted).map(|()| Answer::Done),
            Ask::Allow { key, right, is_allowed } => {
                self.change(key, |about| about.rights.set(*right, *is_allowed)).map(|()| Answer::Done)
            }
            Ask::Open { key, file } => {
                let mut name = self.change(key, |about| about.name.as_str().to_owned())?;
                name.extend(file.iter().flat_map(|file| [" with ", file]));
                self.0.opened.borrow_mut().push(name);
                Ok(self.0.next.take().map_or(Answer::Done, Answer::Next))
            }
            Ask::Explain { .. } => Ok(Answer::Done),
            Ask::Install { from, folder, is_unsigned, progress } => {
                let path = from.trim_start_matches("/ext/");
                self.0.card.file(path).ok_or(Trouble::NotFound)?;
                if !*is_unsigned {
                    return Err(Trouble::Unsigned);
                }
                progress(1, 2);
                let name = path.rsplit('/').next().unwrap_or(path).trim_end_matches(".oxi");
                let mut new = item(folder, name);
                new.about.trust = Trust::Accepted;
                let Key::Mod(id) = new.about.key.clone() else { return Err(Trouble::Failed) };
                let mut items = items.borrow_mut();
                let before = items.iter().position(|item| item.about.key == new.about.key);
                let replaced = before.map(|at| items.remove(at).about.version);
                items.push(new);
                Ok(Answer::Installed(Installed { id, version: Text::of("1.0"), replaced }))
            }
            Ask::Delete { key, how, progress, .. } => {
                let name = self.change(key, |about| about.name.as_str().to_owned())?;
                progress(1, 1);
                if !how.is_for_good {
                    self.0.trashed.borrow_mut().push(name);
                }
                items.borrow_mut().retain(|item| item.about.key != **key);
                Ok(Answer::Trashed((!how.is_for_good).then_some(7)))
            }
        }
    }
}

fn item(folder: &str, name: &str) -> Item {
    let mut rights = Rights::default();
    rights.set(Right::Radio, true);
    let about = About {
        key: Key::Mod(Text::of(&name.to_lowercase())),
        name: Text::of(name),
        purpose: Text::of("Something to do"),
        version: Text::of("1.0"),
        maker: Text::of("Somebody"),
        trust: Trust::Checked,
        bytes: 2048,
        file_bytes: None,
        folder: Text::default(),
        rights,
        wiring: Wiring::default(),
        transmits: false,
        is_for_fun: false,
        made_for: Text::of("0.1"),
        here: Text::of("0.1"),
        license: Text::of("MIT"),
        path: Text::from_format(format_args!("/ext/apps/{folder}/{name}.oxi")),
        refused: None,
        before: None,
    };
    Item { folder: folder.into(), about, files: Vec::new() }
}

impl Shelf for Mods {
    fn poll_ask(&self, _: &mut Context<'_>, ask: &mut Ask<'_>) -> Poll<Result<Answer, Trouble>> {
        Poll::Ready(self.answer(ask))
    }

    fn give_up(&self) {}
}
