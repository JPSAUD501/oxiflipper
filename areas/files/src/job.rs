// SPDX-License-Identifier: GPL-3.0-only

//! Something that changes the card, from the key that began it to what came of it.

use oxiflipper_design::Line;
use oxiflipper_protocol::oxi::{OnTaken, ProblemCode};
use oxiflipper_ui::{Both, Stays};

use crate::{
    names::image_of,
    work::{Parts, Work},
};

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub enum Task {
    Copy,
    Move {
        /// Two folders with the same name become one.
        merges: bool,
        /// Between the card and a disk image, so it is a copy, and what it was made from is deleted.
        is_copy: bool,
    },
    Unpack,
    /// Only a program asks for it.
    Pack,
    /// A disk image with nothing on it.
    MakeDisk {
        megabytes: u32,
    },
    /// The keyboard is on until it is done.
    Rename,
    ToTrash,
    Delete,
    /// One thing in the trash, for good.
    Remove(u32),
    Restore(u32),
    Empty,
}

#[derive(Stays)]
pub struct Job {
    pub task: Task,
    /// Where it goes. Nothing for what goes away.
    pub to: Line,
    pub on_taken: OnTaken,
    /// Its row among the favorites, which goes to the trash with it.
    pub favorite: Option<u32>,
    pub state: State,
    /// Its number in the trash, how many got another name, or how many are left.
    pub number: u32,
    /// How many there have to be more on the card, or how many went for good.
    pub bytes: u64,
    pub now: Option<Now>,
}

/// Where the thing is once the job is over. Until then the job is known by where it was.
#[derive(Stays)]
pub struct Now {
    pub path: Line,
    pub is_folder: bool,
    /// The row that it had among the favorites.
    pub favorite: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub enum State {
    /// The total is 0 until it was counted.
    Going {
        done: u32,
        total: u32,
    },
    /// For the card, which is out.
    Waiting,
    Done,
    Stopped,
    /// The copy of a move is whole, and not all of what it was made from was deleted.
    InBoth,
    Failed(ProblemCode),
}

impl State {
    pub const BEGINS: Self = Self::Going { done: 0, total: 0 };
}

impl Task {
    /// From one place to another.
    pub fn between(from: &Line, to: &Line, merges: bool) -> Self {
        Self::Move { merges, is_copy: image_of(from.as_str()) != image_of(to.as_str()) }
    }

    pub const fn on_screen(self) -> &'static str {
        match self {
            Self::Copy | Self::Move { .. } | Self::Unpack | Self::Pack => "job",
            Self::MakeDisk { .. } => "new-disk",
            Self::Rename => "name.saved",
            Self::ToTrash | Self::Delete | Self::Remove(_) => "deleted",
            Self::Restore(_) => "trash.back",
            Self::Empty => "trash.empty",
        }
    }

    pub const fn going(self) -> Both {
        match self {
            Self::Copy => Both("Copying", "Copiando"),
            Self::Move { .. } => Both("Moving", "Movendo"),
            Self::Unpack => Both("Unpacking", "Extraindo"),
            Self::Pack => Both("Packing", "Fazendo pacote"),
            Self::MakeDisk { .. } => Both("Making the disk", "Criando o disco"),
            Self::Rename => Both("Renaming", "Renomeando"),
            Self::ToTrash | Self::Delete | Self::Remove(_) => Both("Deleting", "Apagando"),
            Self::Restore(_) => Both("Restoring", "Devolvendo"),
            Self::Empty => Both("Emptying", "Esvaziando"),
        }
    }

    pub const fn done(self) -> Both {
        match self {
            Self::Copy => Both("Copied", "Copiado"),
            Self::Move { .. } => Both("Moved", "Movido"),
            Self::Unpack => Both("Unpacked", "Extraído"),
            Self::Pack => Both("Packed", "Pacote feito"),
            Self::MakeDisk { .. } => Both("Disk made", "Disco criado"),
            Self::Rename => Both("Renamed", "Renomeado"),
            Self::ToTrash => Both("In the trash", "Na lixeira"),
            Self::Delete | Self::Remove(_) => Both("Deleted", "Apagado"),
            Self::Restore(_) => Both("Restored", "Devolvido"),
            Self::Empty => Both("Emptied", "Esvaziada"),
        }
    }

    const fn failed(self) -> Both {
        match self {
            Self::Copy => Both("The copy failed", "A cópia falhou"),
            Self::Move { .. } => Both("Not moved", "Não moveu"),
            Self::Unpack => Both("Not unpacked", "Não extraiu"),
            Self::Pack => Both("Not packed", "Não fez o pacote"),
            Self::MakeDisk { .. } => Both("Disk not made", "Não criou o disco"),
            Self::Rename => Both("Not renamed", "Não renomeou"),
            Self::ToTrash | Self::Delete | Self::Remove(_) => Both("Not deleted", "Não apagou"),
            Self::Restore(_) => Both("Not restored", "Não devolveu"),
            Self::Empty => Both("Not all of it is gone", "Nem tudo foi apagado"),
        }
    }

    /// Whether it left something in a folder, so that the person has to know which one.
    pub const fn leaves_it_there(self) -> bool {
        matches!(self, Self::Copy | Self::Move { .. } | Self::Unpack | Self::Pack | Self::Restore(_))
    }

    /// What did not happen, and why.
    pub const fn trouble(self, code: ProblemCode, in_image: bool) -> (Both, Both) {
        match code {
            ProblemCode::Busy | ProblemCode::FileInUse => IN_USE,
            _ => (self.failed(), self.why(code, in_image)),
        }
    }

    /// What is true after the person stopped it.
    pub const fn stopped(self) -> Both {
        match self {
            Self::Delete => Both("What is left is still there", "O que sobrou continua lá"),
            Self::Empty | Self::Remove(_) => LEFT_IN_TRASH,
            Self::Move { merges: true, .. } => Both("Part of it is in the new folder", "Parte está na pasta nova"),
            _ => Both("Nothing has changed", "Nada mudou"),
        }
    }

    /// `in_image` is for what was to be written in a disk image.
    const fn why(self, code: ProblemCode, in_image: bool) -> Both {
        match (self, code) {
            (_, ProblemCode::Full | ProblemCode::FolderFull) if in_image => {
                Both("The disk image is full", "A imagem de disco está cheia")
            }
            (Self::ToTrash, ProblemCode::Unsupported) => {
                Both("It is too big for the trash", "É grande demais para a lixeira")
            }
            (Self::ToTrash, ProblemCode::Full) => {
                Both("The card is too full for the trash", "O cartão está cheio até para a lixeira")
            }
            (Self::Restore(_), ProblemCode::NotFound) => {
                Both("It is not in the trash any more", "Não está mais na lixeira")
            }
            (_, ProblemCode::NotFound) => GONE,
            (_, ProblemCode::Exists) => Both("Name in use", "Nome em uso"),
            (_, ProblemCode::Protected) => Both("This file is protected", "Este arquivo está protegido"),
            (Self::MakeDisk { .. }, ProblemCode::Invalid) => {
                Both("The card takes no file this large", "O cartão não aceita um arquivo tão grande")
            }
            (Self::Unpack, ProblemCode::Invalid | ProblemCode::Damaged) => {
                Both("The archive is damaged. Nothing has changed", "O pacote está com defeito. Nada mudou")
            }
            // The file, or the disk image that it is in.
            (Self::Copy | Self::Move { .. } | Self::Pack, ProblemCode::Damaged) => {
                Both("It is damaged. Nothing has changed", "Está com defeito. Nada mudou")
            }
            (Self::Copy | Self::Move { is_copy: true, .. } | Self::Unpack | Self::Pack, ProblemCode::Changed) => {
                Both("This is another card. Nothing has changed", "Este é outro cartão. Nada mudou")
            }
            (Self::Copy | Self::Unpack | Self::Pack, _) => {
                Both("Check the SD card. Nothing has changed", "Veja o cartão SD. Nada mudou")
            }
            (Self::Empty, _) => LEFT_IN_TRASH,
            _ => Both("Check the SD card", "Veja o cartão SD"),
        }
    }

    /// Whether it can take so long that the person wants to know how far it is, and to stop it. The others change a name
    /// on the card and are over before anybody could.
    pub const fn is_long(self) -> bool {
        matches!(
            self,
            Self::Copy
                | Self::Move { is_copy: true, .. }
                | Self::Move { merges: true, .. }
                | Self::Unpack
                | Self::Pack
                | Self::MakeDisk { .. }
                | Self::Delete
                | Self::Remove(_)
                | Self::Empty
        )
    }
}

const LEFT_IN_TRASH: Both = Both("What is left is still in the trash", "O que sobrou segue na lixeira");
/// What did not happen because of it, and what to do.
pub const IN_USE: (Both, Both) = (
    Both("It is open somewhere else", "Está aberto em outro lugar"),
    Both("Close it there and try again", "Feche lá e tente de novo"),
);
pub const GONE: Both = Both("It is not there any more", "Não está mais lá");

impl Job {
    pub fn new(task: Task, to: Line) -> Self {
        let (on_taken, state) = (OnTaken::Refuse, State::BEGINS);
        Self { task, to, on_taken, favorite: None, state, number: 0, bytes: 0, now: None }
    }

    pub fn begins(&mut self) {
        (self.state, self.now) = (State::BEGINS, None);
    }

    pub fn work(&self, path: &Line, parts: &Parts) -> Option<Work> {
        if !matches!(self.state, State::Going { .. } | State::Waiting) {
            return None;
        }
        let (from, to, parts, on_taken) = (|| path.clone(), || self.to.clone(), || parts.clone(), self.on_taken);
        Some(match self.task {
            Task::Copy => Work::Copy { from: from(), to: to(), parts: parts(), on_taken },
            Task::Move { merges, .. } => Work::Move { from: from(), to: to(), parts: parts(), on_taken, merges },
            Task::Rename => Work::Move { from: from(), to: to(), parts: parts(), on_taken, merges: false },
            Task::Unpack => Work::Unpack { from: from(), to: to() },
            Task::Pack => Work::Pack { from: from(), to: to() },
            Task::MakeDisk { megabytes } => Work::MakeImage { path: to(), megabytes },
            Task::ToTrash => Work::ToTrash { path: from(), parts: parts(), favorite: self.favorite },
            Task::Delete => Work::Delete { path: from(), parts: parts() },
            Task::Remove(id) => Work::Remove { id },
            Task::Restore(id) => Work::Restore { id },
            Task::Empty => Work::Empty,
        })
    }

    /// Whether the trash is no way out, and it can still go for good.
    pub fn has_to_go_for_good(&self) -> bool {
        self.task == Task::ToTrash && matches!(self.state, State::Failed(ProblemCode::Unsupported | ProblemCode::Full))
    }
}
