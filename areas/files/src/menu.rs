// SPDX-License-Identifier: GPL-3.0-only

//! What can be done with a file, a folder, or something in the trash.

use oxiflipper_ui::{Both, Stays, words::common};

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub enum Do {
    Open,
    /// A disk image, to the computer at the cable.
    ToComputer,
    View,
    /// With a mod, for what an area opens too.
    OpenWith,
    Unpack,
    Find,
    NewFolder,
    NewDisk,
    Trash,
    SdCard,
    Copy,
    Options,
    Rename,
    Favorite,
    /// To another place among the favorites.
    Reorder,
    /// To another folder.
    MoveTo,
    Restore,
    Details,
    Delete,
}

impl Do {
    pub const fn words(self) -> Both {
        match self {
            Self::Open => common::OPEN,
            Self::ToComputer => Both("To the PC", "Usar no PC"),
            Self::View => Both("View", "Ver"),
            Self::OpenWith => Both("Open with", "Abrir com"),
            Self::Unpack => Both("Unpack", "Extrair"),
            Self::Find => Both("Find", "Procurar"),
            Self::NewFolder => Both("New folder", "Nova pasta"),
            Self::NewDisk => Both("New disk", "Novo disco"),
            Self::Trash => Both("Trash", "Lixeira"),
            Self::SdCard => Both("SD card", "Cartão SD"),
            Self::Copy => Both("Copy", "Copiar"),
            Self::Options => Both("Options", "Opções"),
            Self::Rename => Both("Rename", "Renomear"),
            Self::Favorite => Both("Favorite", "Favorito"),
            Self::Reorder => Both("Reorder", "Ordenar"),
            Self::MoveTo => Both("Move to", "Mover para"),
            Self::Restore => Both("Restore", "Devolver"),
            Self::Details => Both("Details", "Detalhes"),
            Self::Delete => Both("Delete", "Apagar"),
        }
    }
}

/// Who opens a file.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Opens {
    Area,
    /// Files itself, or a mod that comes with the firmware.
    Known,
    /// Some mod of the card may, so what always works is before it.
    Unknown,
    /// It is in an image, where no other one gets at it.
    Nobody,
}

/// What a menu is of.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Of {
    File { opens: Opens, is_archive: bool, is_disk: bool },
    Folder { is_root: bool, is_in_disk: bool },
    InTrash,
}

/// The rows of a menu, in the order that every menu has.
pub struct Menu([Option<Do>; 12]);

impl Menu {
    /// Nothing for what no favorite can lead to.
    pub fn new(of: Of, is_favorite: Option<bool>) -> Self {
        let mut all = [None; 12];
        let mut count = 0;
        let mut add = |rows: &[Do]| {
            for row in rows {
                all[count] = Some(*row);
                count += 1;
            }
        };
        match of {
            Of::InTrash => {
                add(&[Do::Restore, Do::Details, Do::Delete]);
                return Self(all);
            }
            Of::Folder { is_root: true, .. } => {
                add(&[Do::Find, Do::NewFolder, Do::NewDisk, Do::Trash, Do::SdCard, Do::Options]);
                return Self(all);
            }
            Of::Folder { is_in_disk, .. } => {
                add(&[Do::Find, Do::NewFolder]);
                add(if is_in_disk { &[] } else { &[Do::NewDisk] });
                add(&[Do::Copy, Do::Options]);
            }
            Of::File { opens, is_archive, is_disk } => {
                let (first, then): (&[Do], &[Do]) = match opens {
                    Opens::Area => (&[Do::Open], &[Do::View, Do::OpenWith]),
                    Opens::Known => (&[Do::Open], &[Do::View]),
                    Opens::Unknown => (&[], &[Do::View, Do::Open]),
                    Opens::Nobody => (&[], &[Do::View]),
                };
                add(first);
                add(if is_disk { &[Do::ToComputer] } else { &[] });
                add(then);
                add(if is_archive { &[Do::Unpack] } else { &[] });
                add(&[Do::Copy]);
            }
        }
        add(&[Do::Rename]);
        add(match is_favorite {
            Some(true) => &[Do::Favorite, Do::Reorder],
            Some(false) => &[Do::Favorite],
            None => &[],
        });
        add(&[Do::MoveTo, Do::Details, Do::Delete]);
        Self(all)
    }

    pub fn count(&self) -> usize {
        self.0.iter().flatten().count()
    }

    pub fn get(&self, at: usize) -> Option<Do> {
        self.0.get(at).copied().flatten()
    }

    /// The row of this one. The first one when it is not there.
    pub fn row(&self, of: Do) -> usize {
        self.0.iter().position(|row| *row == Some(of)).unwrap_or(0)
    }
}
