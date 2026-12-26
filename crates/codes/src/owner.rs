// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_stays::Stays;

use crate::{Code, Codes, Learning, MakerKey, Name};

/// What a protocol needs from the card to read or make its codes. [`Protocol::needs`](crate::Protocol::needs) says which.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
pub enum Secret {
    /// It needs nothing, or the card does not have it.
    #[default]
    None,
    Maker(Owner),
    /// The table of Nice FloR-S or of Alutech AT-4N.
    Table([u8; 32]),
}

/// Which secret a protocol needs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Needs {
    Nothing,
    /// The key of whoever made the remote, which a [`Search`] finds.
    Maker,
    NiceFlorSTable,
    AlutechAt4nTable,
}

/// Who made a remote, once it is known, and how its codes are read. It fits all remotes of that maker.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Owner {
    name: Name,
    lock: Lock,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Lock {
    /// Some makers encrypt nothing.
    Open,
    /// How it is used is known by now, also when the card did not say it.
    Key(Learning, u64),
}

/// Finds out who made a remote, by trying one key after the other.
///
/// There are a hundred of them on a card, so nobody has to have them all in memory.
#[derive(Clone, Copy, Debug)]
pub struct Search {
    code: Code,
    found: Option<Owner>,
}

impl Owner {
    /// Two makers that use the chips of KeeLoq and encrypt nothing, so they have no key.
    pub const AN_MOTORS: Self = Self::new(Name::literal("AN-Motors"), Lock::Open);
    pub const HCS101: Self = Self::new(Name::literal("HCS101"), Lock::Open);

    /// For a remote that does not exist yet. None when nobody knows how this key is used.
    pub fn of(key: &MakerKey) -> Option<Self> {
        let is_known = key.learning != Learning::Unknown;
        is_known.then(|| Self::new(key.name, Lock::Key(key.learning, key.key)))
    }

    pub const fn new(name: Name, lock: Lock) -> Self {
        Self { name, lock }
    }

    pub const fn name(&self) -> &Name {
        &self.name
    }

    pub const fn lock(&self) -> &Lock {
        &self.lock
    }
}

impl Search {
    /// Some codes say it themselves, and some files. So look at [`is_over`](Self::is_over) before the first key.
    pub fn new(codes: &dyn Codes, code: &Code) -> Self {
        Self { code: *code, found: codes.owner(code, None) }
    }

    pub fn is_over(&self) -> bool {
        self.found.is_some() || self.code.maker().name.is_some_and(|name| name == Name::UNKNOWN)
    }

    /// Whether that was the last key it needs. A file that says who made the remote only takes a key of that maker.
    pub fn offer(&mut self, codes: &dyn Codes, key: &MakerKey) -> bool {
        if !self.is_over() && self.code.maker().name.is_none_or(|name| name == key.name) {
            self.found = codes.owner(&self.code, Some(key));
        }
        self.is_over()
    }

    /// The secret, and the code as its file keeps it from now on.
    ///
    /// When no key fits and the file had a name, it stays. The key may only be missing on this card.
    pub fn finish(self, codes: &dyn Codes) -> (Code, Secret) {
        let code = codes.owned(&self.code, self.found.as_ref());
        (code, self.found.map_or(Secret::None, Secret::Maker))
    }
}
