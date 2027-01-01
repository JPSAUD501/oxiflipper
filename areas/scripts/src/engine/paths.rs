// SPDX-License-Identifier: GPL-3.0-only

//! What a script calls a file, where that is, and which places of the card it does not reach.

use oxiflipper_design::{Line, is_same_name};
use oxiflipper_ports::Path;
use oxiflipper_storage::Error;

use super::store::Why;

/// Whose files.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum On {
    Card,
    /// The disk image that the script has, which it finds under `/mnt`.
    Image,
}

/// A whole path. It begins with "/ext" on both, as each of them is a card of its own.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Where {
    pub on: On,
    path: Line,
}

const CARD: &str = "/ext";
const INTERNAL: &str = "/ext/.int";

/// The folders that Momentum gives to its app for scripts, which is where "/data" and "/assets" are for all of them.
const DATA: &str = "/ext/apps_data/js_app";
const ASSETS: &str = "/ext/apps_assets/js_app";

/// Where a new file is until it takes the place of the one that was there.
pub const BESIDE: &str = "/ext/.script";

/// The keys of the person for logins and for money, what they deleted, and what is on its way somewhere.
const SECRET: [&str; 6] =
    ["/ext/u2f", "/ext/apps_data/totp", "/ext/apps_data/flipbip", oxiflipper_trash::FOLDER, "/ext/.copy", BESIDE];

/// The folders that those are in, or that pairings are in.
const AROUND: [&str; 4] = [CARD, INTERNAL, "/ext/.config", "/ext/apps_data"];

/// Whether a path is this place or in it. Large and small letters are the same to a card, and these names are all ASCII.
fn is_in(path: &str, place: &str) -> bool {
    let is_start = path.get(..place.len()).is_some_and(|start| start.eq_ignore_ascii_case(place));
    is_start && matches!(path.as_bytes().get(place.len()), None | Some(b'/'))
}

/// The pairings of Bluetooth, under any name that a firmware gives to them or to a copy: `.bt.keys`, `.bt_hid.keys`.
fn is_pairing(name: &str) -> bool {
    let name = name.strip_prefix('.').unwrap_or(name).as_bytes();
    let is_of = |part: &[u8], wanted: &[u8]| part.eq_ignore_ascii_case(wanted);
    name.get(..2).is_some_and(|start| is_of(start, b"bt")) && name.windows(5).any(|part| is_of(part, b".keys"))
}

/// What this firmware remembers for itself.
fn is_ours(name: &str) -> bool {
    name.get(..5).is_some_and(|start| start.eq_ignore_ascii_case(".oxi."))
}

/// What is asked of a path. The firmware has the code for it, and lends it to the modules of a script.
pub trait Paths {
    /// As [`Where::set`].
    fn set(&self, place: &mut Where, given: &[u8]) -> Result<(), Why>;

    /// As [`Where::is_secret`].
    fn is_secret(&self, place: &Where) -> bool;

    /// Whether both are the same place, or that the first one is in the other.
    fn is(&self, one: &Where, other: &Where) -> bool;
    fn is_inside(&self, one: &Where, folder: &Where) -> bool;
}

struct Known;

pub const PATHS: &dyn Paths = &Known;

impl Paths for Known {
    fn set(&self, place: &mut Where, given: &[u8]) -> Result<(), Why> {
        place.set(given)
    }

    fn is_secret(&self, place: &Where) -> bool {
        place.is_secret()
    }

    fn is(&self, one: &Where, other: &Where) -> bool {
        one.is(other)
    }

    fn is_inside(&self, one: &Where, folder: &Where) -> bool {
        one.is_inside(folder)
    }
}

impl dyn Paths + '_ {
    /// Goes to a file of the card that a module may send or lend to others. It says whether the script means one.
    pub fn is_file(&self, place: &mut Where, given: &[u8]) -> bool {
        self.set(place, given).is_ok() && place.on == On::Card && !self.is_secret(place) && !place.is_root()
    }

    /// Whether what scripts stay out of is in it, so that it stays where it is with all that it has.
    pub fn has_secrets(&self, place: &Where) -> bool {
        let is_around = |around: &&str| place.as_str().eq_ignore_ascii_case(around);
        self.is_secret(place) || place.on == On::Card && AROUND.iter().any(is_around)
    }
}

impl Where {
    /// Before anybody says where.
    pub const NOWHERE: Self = Self { on: On::Card, path: Line::EMPTY };

    /// The place that a script means.
    pub fn new(given: &[u8]) -> Result<Self, Why> {
        let mut place = Self::NOWHERE;
        place.set(given).map(|()| place)
    }

    /// Goes to the place that a script means. A path begins with the name of what it is on, as in Momentum.
    pub fn set(&mut self, given: &[u8]) -> Result<(), Why> {
        let given = str::from_utf8(given).map_err(|_| Error::BadName)?;
        let mut names = given.strip_prefix('/').ok_or(Why::NotWhole)?.split('/').filter(|name| !name.is_empty());
        let (on, root) = match names.next().unwrap_or_default() {
            "ext" | "any" => (On::Card, CARD),
            "mnt" => (On::Image, CARD),
            "int" => (On::Card, INTERNAL),
            "data" => (On::Card, DATA),
            "assets" => (On::Card, ASSETS),
            _ => return Err(Error::NotFound.into()),
        };
        self.on = on;
        self.path = Line::of(root);
        for name in names {
            self.goes_into(&[name])?;
        }
        self.path()?;
        Ok(())
    }

    /// Goes to what has this name here. The name comes in pieces.
    pub fn goes_into(&mut self, name: &[&str]) -> Result<(), Error> {
        let is_whole = self.path.push('/') && name.iter().all(|piece| self.path.push_all(piece));
        if is_whole { Ok(()) } else { Err(Error::BadName) }
    }

    /// Something on the card that no script names.
    pub const fn on_card(path: Line) -> Self {
        Self { on: On::Card, path }
    }

    pub fn as_str(&self) -> &str {
        self.path.as_str()
    }

    pub fn path(&self) -> Result<Path<'_>, Error> {
        Path::named(self.as_str())
    }

    pub fn is_root(&self) -> bool {
        self.as_str() == CARD
    }

    /// As a script writes it.
    pub fn shown(&self) -> Line {
        let rest = self.as_str().strip_prefix(CARD).unwrap_or_default();
        let mut shown = Line::of(if self.on == On::Card { CARD } else { "/mnt" });
        // It is no longer than the path, and that has room.
        _ = shown.push_all(rest);
        shown
    }

    /// The folder that is made when a script first writes to it by its short name.
    pub fn own_root(&self) -> Option<&'static str> {
        [DATA, ASSETS].into_iter().find(|root| self.on == On::Card && is_in(self.as_str(), root))
    }

    /// Whether both are the same place.
    pub fn is(&self, other: &Self) -> bool {
        self.on == other.on && is_same_name(self.as_str(), other.as_str())
    }

    /// Whether it is somewhere in that folder.
    pub fn is_inside(&self, folder: &Self) -> bool {
        // A letter can have another length in its other form, so this goes by the names.
        let mut own = self.as_str().split('/');
        let is_way = folder.as_str().split('/').all(|name| own.next().is_some_and(|own| is_same_name(own, name)));
        self.on == folder.on && is_way && own.next().is_some()
    }

    /// Whether scripts stay out of here.
    pub fn is_secret(&self) -> bool {
        let path = self.as_str();
        self.on == On::Card
            && (SECRET.iter().any(|place| is_in(path, place))
                || path.split('/').any(is_pairing)
                || is_in(path, INTERNAL) && path.split('/').any(is_ours))
    }

    /// The folders that it is in, from the nearest on.
    pub fn around(&self) -> impl Iterator<Item = Self> {
        let path = self.as_str();
        let ends = path.rmatch_indices('/').map(|(at, _)| at).filter(|at| *at >= CARD.len());
        ends.map(|end| Self { on: self.on, path: Line::of(&path[..end]) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(path: &str) -> Where {
        Where::new(path.as_bytes()).expect("it is a path")
    }

    #[test]
    fn a_place_has_many_names_and_one_path() {
        for (given, path) in [
            ("/ext", "/ext"),
            ("/any//nfc/", "/ext/nfc"),
            ("/int/x", "/ext/.int/x"),
            ("/data/log.txt", "/ext/apps_data/js_app/log.txt"),
            ("/assets", "/ext/apps_assets/js_app"),
        ] {
            assert_eq!(at(given).as_str(), path);
        }
        assert_eq!((at("/mnt/a").on, at("/mnt/a").shown().as_str()), (On::Image, "/mnt/a"));
        for wrong in ["", "nfc", "/", "/dev/x", "/ext/../ext", "/ext/a/..", "/ext/a\0"] {
            assert!(Where::new(wrong.as_bytes()).is_err(), "{wrong}");
        }
        let mut long = [b'a'; 300];
        long[..5].copy_from_slice(b"/ext/");
        assert!(Where::new(&long).is_err());
        assert!(at("/ext/A/b").is(&at("/any/a/B")) && at("/ext/a/b").is_inside(&at("/ext/A")));
        assert!(!at("/ext/ab").is_inside(&at("/ext/a")) && !at("/mnt/a").is(&at("/ext/a")));
    }

    #[test]
    fn no_name_of_a_secret_leads_to_it() {
        for secret in [
            "/ext/u2f/key.u2f",
            "/any/U2F",
            "/ext//Apps_Data/totp/totp.conf",
            "/int/.bt.keys",
            "/ext/.int/.BT.Keys.bad",
            "/ext/backup/bt_hid.keys",
            "/ext/.int/.oxi.settings",
            "/ext/.trash/1",
            "/ext/.script",
        ] {
            assert!(at(secret).is_secret(), "{secret}");
        }
        for free in ["/ext/u2fish", "/ext/nfc/bt.nfc", "/int/x", "/data/btn.txt", "/mnt/u2f/key.u2f", "/ext/x.keys"] {
            assert!(!at(free).is_secret(), "{free}");
        }
        for around in ["/ext", "/ext/apps_data/", "/int"] {
            assert!(!at(around).is_secret() && PATHS.has_secrets(&at(around)), "{around}");
        }
    }
}
