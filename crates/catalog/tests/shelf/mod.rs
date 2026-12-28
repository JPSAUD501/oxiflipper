// SPDX-License-Identifier: GPL-3.0-only

//! Whoever has the mods, with made-up ones.

use std::cell::{Cell, RefCell};
use std::ops::ControlFlow;
use std::task::{Context, Poll};

use oxiflipper_design::Text;
use oxiflipper_ports::mods::{
    About, Among, Answer, Ask, Dots, Installed, Key, Listed, Next, Right, Rights, Shelf, Trouble, Trust, Which, Wiring,
    is_for,
};

pub struct Item {
    pub folder: &'static str,
    pub about: About,
    pub icon: Option<Dots>,
    /// The files that it opens.
    pub files: &'static [&'static str],
}

#[derive(Default)]
pub struct Pretend {
    pub items: RefCell<Vec<Item>>,
    pub has_card: Cell<bool>,
    /// What was opened, one after the other, and with which file. Each one closes at once.
    pub opened: RefCell<Vec<String>>,
    pub trashed: RefCell<Vec<String>>,
    /// What the next one that closes leads to.
    pub next: RefCell<Option<Next>>,
}

pub fn item(folder: &'static str, name: &str) -> Item {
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
        before: None,
        rights,
        wiring: Wiring::default(),
        transmits: false,
        made_for: Text::of("0.1"),
        here: Text::of("0.1"),
        license: Text::of("MIT"),
        path: Text::from_format(format_args!("/ext/apps/{folder}/{name}.oxi")),
        refused: None,
    };
    Item { folder, about, icon: None, files: &[] }
}

impl Pretend {
    pub fn new() -> Self {
        let games = (0..40).map(|at| item("Games", &format!("Game {at:02}")));
        let items = games.chain([item("Da Ana", "Agenda")]).collect();
        Self { items: RefCell::new(items), has_card: Cell::new(true), ..Self::default() }
    }

    fn change<T>(&self, key: &Key, with: impl FnOnce(&mut About) -> T) -> Result<T, Trouble> {
        let mut items = self.items.borrow_mut();
        let found = items.iter_mut().find(|item| item.about.key == *key);
        found.map(|item| with(&mut item.about)).ok_or(Trouble::NotFound)
    }

    fn answer(&self, ask: &mut Ask<'_>) -> Result<Answer, Trouble> {
        self.has_card.get().then_some(()).ok_or(Trouble::NoCard)?;
        match ask {
            Ask::Folders(each) => {
                let items = self.items.borrow();
                let mut folders: Vec<_> = items.iter().map(|item| item.folder).collect();
                folders.dedup();
                folders.into_iter().for_each(&mut **each);
                Ok(Answer::Count(items.len() as u16))
            }
            Ask::List { of, from, each } => {
                let items = self.items.borrow();
                let is_in = |item: &&Item| match of {
                    Among::Keys(keys) => keys.contains(&item.about.key),
                    Among::Opening(path) => item.files.iter().any(|files| is_for(files, path)),
                    Among::All => true,
                    Among::Folders(folders) => folders.contains(&item.folder),
                    Among::With(word) => item.about.name.as_str().to_lowercase().contains(&word.to_lowercase()),
                };
                let all: Vec<_> = items.iter().filter(is_in).collect();
                for Item { about, icon, .. } in all.iter().skip((*from).into()) {
                    let (key, name) = (about.key.clone(), about.name.clone());
                    let listed = Listed { key, name, icon: *icon, bytes: about.bytes, refused: about.refused };
                    if let ControlFlow::Break(()) = each(listed) {
                        break;
                    }
                }
                Ok(Answer::Count(all.len() as u16))
            }
            Ask::About { which, show } => {
                let items = self.items.borrow();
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
                self.opened.borrow_mut().push(name);
                Ok(self.next.take().map_or(Answer::Done, Answer::Next))
            }
            Ask::Explain { .. } => Ok(Answer::Done),
            Ask::Install { is_unsigned: false, .. } => Err(Trouble::Unsigned),
            Ask::Install { from, folder, progress, .. } => {
                assert_eq!((*from, *folder), ("/ext/Download/Snake.oxi", "Games"));
                progress(1, 2);
                let mut snake = item("Games", "Snake");
                snake.about.trust = Trust::Accepted;
                self.items.borrow_mut().push(snake);
                Ok(Answer::Installed(Installed { id: Text::of("snake"), version: Text::of("1.0"), replaced: None }))
            }
            Ask::Delete { key, how, progress, .. } => {
                let name = self.change(key, |about| about.name.as_str().to_owned())?;
                progress(1, 1);
                if !how.is_for_good {
                    self.trashed.borrow_mut().push(name);
                }
                self.items.borrow_mut().retain(|item| item.about.key != **key);
                Ok(Answer::Trashed((!how.is_for_good).then_some(7)))
            }
        }
    }
}

impl Shelf for Pretend {
    fn poll_ask(&self, _: &mut Context<'_>, ask: &mut Ask<'_>) -> Poll<Result<Answer, Trouble>> {
        Poll::Ready(self.answer(ask))
    }

    fn give_up(&self) {}
}
