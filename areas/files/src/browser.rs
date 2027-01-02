// SPDX-License-Identifier: GPL-3.0-only

//! The first part: the folders, the trash and what a search found, what can be done with a thing, and what is in it. It
//! only reads.

use oxiflipper_ui::{PackedCard, Route, Spot, options::Number};

use crate::menu::{Menu, Of, Opens};
#[allow(clippy::wildcard_imports, reason = "it is one part of the same thing")]
use crate::*;

impl Files {
    /// What can be done with the folder that is open.
    fn open_folder_menu(&mut self, chosen: Do) {
        self.take(self.folder.clone(), true, Source::Here);
        (self.chosen, self.screen) = (chosen, Screen::Menu);
    }

    /// OK, held in a list.
    pub(crate) fn look_at_folder(&mut self) -> Step {
        self.open_folder_menu(Do::Find);
        Change::Opened.into()
    }

    pub(crate) fn menu(&self, opens: Opens, is_favorite: bool) -> Menu {
        let of = match self.source {
            Source::Trash { .. } => Of::InTrash,
            _ if self.is_folder => Of::Folder {
                is_root: self.path.as_str() == CARD,
                is_in_disk: split_image(self.path.as_str()).is_some(),
            },
            _ => {
                let is_archive = archive_end(self.path.as_str()).is_some();
                Of::File { opens, is_archive, is_disk: is_image(self.path.as_str()) }
            }
        };
        // The other areas know nothing of what is in an image.
        Menu::new(of, image_of(self.path.as_str()).is_none().then_some(is_favorite))
    }

    pub(crate) fn opens(&self, mut cards: impl Iterator<Item = &'static PackedCard>) -> Opens {
        let path = self.path.as_str();
        match names::kind_of(path) {
            _ if image_of(path).is_some() => Opens::Nobody,
            _ if is_image(path) => Opens::Known,
            _ if cards.any(|card| card.opens(path)) => Opens::Area,
            Some(names::Kind { of_mod: Some(_), .. }) => Opens::Known,
            _ => Opens::Unknown,
        }
    }

    pub(crate) fn back_from_menu(&mut self) -> Step {
        if self.begin == Begin::Item {
            return Step::Leave;
        }
        match self.source {
            Source::Here => self.open_list(Kind::Browse, Seek::End),
            Source::List => {
                let path = self.path.clone();
                self.mark(path.as_str(), self.is_folder);
                self.open_list(Kind::Browse, Seek::Mark);
            }
            Source::Results(row) => self.open_list(Kind::Results, Seek::Row(row)),
            Source::Trash { row, .. } => self.open_list(Kind::Trash, Seek::Row(row)),
        }
        Change::Returned.into()
    }

    pub(crate) fn back_from_list(&mut self, kind: Kind) -> Step {
        match kind {
            Kind::Trash if self.begin == Begin::Trash => return Step::Leave,
            Kind::Trash => {
                (self.folder, self.depth, self.under) = (Line::of(CARD), 0, Under::Out);
                self.open_folder_menu(Do::Trash);
            }
            Kind::Results if self.begin == Begin::Find => return Step::Leave,
            Kind::Results => {
                (self.folder, self.under) = (self.root.clone(), Under::Out);
                self.depth = levels(self.folder.as_str());
                self.open_list(Kind::Browse, Seek::End);
            }
            _ if self.depth > 0 && !self.is_root() => return self.go_up(kind),
            _ => match self.under {
                Under::Out => return Step::Leave,
                Under::Trash(row) => self.open_list(Kind::Trash, Seek::Row(row)),
                Under::Results(row) => self.open_list(Kind::Results, Seek::Row(row)),
            },
        }
        Change::Returned.into()
    }

    /// OK in a list.
    pub(crate) fn choose(&mut self) -> Step {
        let (kind, thing) = match self.picked() {
            Some((kind, Picked::Thing(thing))) => (kind, thing),
            Some((kind, Picked::Front | Picked::Last)) => return self.choose_ours(kind),
            None => return Change::Stay.into(),
        };
        let ThingAt { name, is_folder, id, row } = thing;
        match kind {
            Kind::Results if is_folder => {
                (self.folder, self.depth, self.under) = (name, 0, Under::Results(row));
                self.open_list(Kind::Browse, Seek::Start);
            }
            Kind::Results | Kind::Trash => {
                let source = if kind == Kind::Trash { Source::Trash { id, row } } else { Source::Results(row) };
                self.take(name, is_folder, source);
                self.chosen = if kind == Kind::Trash { Do::Restore } else { Do::Open };
                self.screen = Screen::Menu;
            }
            _ if is_folder => return self.enter(name.as_str(), kind),
            _ => match join(self.folder.as_str(), name.as_str()) {
                Some(path) => {
                    self.take(path, false, Source::List);
                    (self.chosen, self.screen) = (Do::Open, Screen::Menu);
                }
                None => self.screen = Screen::Note(Note::TooLong, After::Folder(Seek::Row(row))),
            },
        }
        Change::Opened.into()
    }

    /// A row with words of ours.
    fn choose_ours(&mut self, kind: Kind) -> Step {
        let Screen::List(List { selected, total, bytes, failed, .. }) = self.screen else {
            return Change::Stay.into();
        };
        match kind {
            Kind::Trash if total == 0 => return self.back_from_list(kind),
            Kind::Trash => {
                self.take(Line::of(CARD), true, Source::Trash { id: 0, row: selected });
                self.screen = Screen::Question { ask: Ask::Empty { things: total, bytes }, selected: 0 };
            }
            Kind::Results if failed.is_some() => self.open_list(Kind::Results, Seek::Start),
            Kind::Results => {
                self.folder = self.root.clone();
                self.open_folder_menu(Do::Find);
                self.type_name(Naming::Find, "");
            }
            _ => self.open_folder_menu(Do::Find),
        }
        Change::Opened.into()
    }

    pub(crate) fn touch_menu(&mut self, touch: Touch, is_ok: bool, around: &mut Us<'_, '_>) -> Step {
        let opens = self.opens(around.menu());
        let target = self.target();
        let favorite = around.favorites().row(&target);
        let menu = self.menu(opens, favorite.is_some());
        let row = menu.row(self.chosen);
        let Some(chosen) = menu.get(row) else { return Change::Stay.into() };
        self.chosen = chosen;
        if chosen == Do::Favorite && (is_ok || matches!(touch, Touch::Press(Key::Left | Key::Right))) {
            let done = match favorite {
                Some(_) => around.favorites().remove(&target).map(|_| ()),
                None => {
                    // What an area opens is a thing of that area there.
                    let target =
                        if opens == Opens::Area && !self.is_folder { Target::Thing(self.path.clone()) } else { target };
                    around.favorites().add(target, None).map(|_| ())
                }
            };
            return if done.is_ok() { Change::Moved } else { Change::Heard(Signal::Failed) }.into();
        }
        if !is_ok {
            self.chosen = menu.get(step(row, menu.count(), touch)).unwrap_or(chosen);
            return if self.chosen == chosen { Change::Stay } else { Change::Moved }.into();
        }
        let name = Line::of(split(self.path.as_str()).1);
        match chosen {
            Do::Open if is_image(self.path.as_str()) => {
                (self.depth, self.under) = match self.source {
                    Source::Results(row) => (0, Under::Results(row)),
                    // Back leads to where it was chosen.
                    _ if self.begin == Begin::Item => (0, Under::Out),
                    _ => (self.depth + 1, self.under),
                };
                self.folder = self.path.clone();
                self.open_list(Kind::Browse, Seek::Start);
            }
            Do::Open => return Step::Go(Route::File(self.path.clone())),
            Do::OpenWith => {
                return Step::Go(Route::Spot(Spot::new("mods.with").about(self.path.clone())));
            }
            Do::Reorder => {
                let spot = Spot::new("mine.edit.favorites").on_row(favorite.unwrap_or(0));
                return Step::Go(Route::Spot(spot));
            }
            Do::SdCard => return Step::Go(Route::to("settings.card")),
            Do::View => self.screen = Screen::Reader(Reader::default()),
            Do::Unpack | Do::Copy | Do::MoveTo => {
                let act = match chosen {
                    Do::Unpack => Act::Unpack,
                    Do::Copy => Act::Copy,
                    _ => Act::Move,
                };
                self.begin_place(act);
            }
            Do::Find => self.type_name(Naming::Find, ""),
            Do::NewFolder => self.type_name(Naming::NewFolder(None), ""),
            Do::NewDisk => self.screen = Screen::Sizes { selected: disks::FIRST },
            Do::ToComputer => self.lend(around),
            Do::Trash => self.open_list(Kind::Trash, Seek::Start),
            Do::Options => self.screen = Screen::Options { selected: 0 },
            Do::Rename => self.type_name(Naming::Rename, name.as_str()),
            Do::Details => self.screen = Screen::Details(Known::default()),
            Do::Restore | Do::Delete => {
                if let Source::Trash { id, .. } = self.source {
                    if chosen == Do::Restore {
                        return self.begin_job(Task::Restore(id), Line::default(), around);
                    }
                    self.screen = Screen::Question { ask: Ask::ForGood, selected: 0 };
                } else if is_mod(self.path.as_str()) && !self.is_folder {
                    return Step::Go(Route::Errand(Errand::DeleteMod(self.path.clone())));
                } else {
                    self.screen = Screen::Weighing;
                }
            }
            Do::Favorite => {}
        }
        Change::Opened.into()
    }

    /// The keyboard with what to look for.
    pub(crate) fn touch_word(&mut self, touch: Touch, is_ok: bool, around: &mut Us<'_, '_>) -> Step {
        self.touch_keyboard(touch, is_ok, around, |area, _, word, _| {
            (area.word, area.root) = (Text::of(word.as_str()), area.folder.clone());
            area.open_list(Kind::Results, Seek::Start);
            Change::Opened.into()
        })
    }

    pub(crate) fn touch_options(&mut self, touch: Touch, is_ok: bool, around: &mut Us<'_, '_>) -> Step {
        let Screen::Options { selected } = &mut self.screen else { return Change::Stay.into() };
        let is_number = *selected == 3;
        let by = match touch {
            _ if is_ok => 1,
            Touch::Press(Key::Right) => 1,
            Touch::Press(Key::Left) => -1,
            Touch::Repeat(Key::Right) if is_number => 1,
            Touch::Repeat(Key::Left) if is_number => -1,
            _ => {
                let before = core::mem::replace(selected, step(*selected, 4, touch));
                return if before == *selected { Change::Stay } else { Change::Moved }.into();
            }
        };
        let files = &mut around.change_device().files;
        match *selected {
            0 => files.order = other(files.order, by),
            1 => files.hidden = !files.hidden,
            2 => files.path = other::<PathShown>(files.path, by),
            // OK goes round, because it has only one way to go.
            _ if is_ok && files.closes_after.get() == 60 => files.closes_after = Number::near(0),
            _ => files.closes_after = files.closes_after.step(by),
        }
        self.follow(around);
        Change::Moved.into()
    }
}

/// The one after it, or before it, going round.
fn other<C: Choice>(now: C, by: i32) -> C {
    let at = C::ALL.iter().position(|choice| *choice == now).unwrap_or(0) as i32;
    C::ALL.get((at + by).rem_euclid(C::ALL.len() as i32) as usize).copied().unwrap_or(now)
}
