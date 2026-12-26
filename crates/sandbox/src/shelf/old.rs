// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::Card;
use oxiflipper_design::Line;
use oxiflipper_ports::Files;
use oxiflipper_storage::Error;
use oxiflipper_trash::{make_way, split};

use super::{DATA, grants::HomeName, path};

/// Where the older versions of the apps that we wrote again kept their things, from the root of the card. A package names
/// where its own were, and what it names becomes its own. So without this list one could name `nfc`, or a folder of the
/// person, and take it.
const PLACES: [&str; 12] = [
    "qrcodes",
    "music_player",
    "tama_p1",
    "authenticator",
    ".blackjack.settings",
    "apps/Games/game15.save",
    "apps/Games/game_2048.save",
    "apps/Games/game_asteroids.save",
    "apps/Games/game_reversi.save",
    "apps/Games/game_simon_says.save",
    "apps/Games/jetpack.save",
    "apps/Games/slotmachine.save",
];

fn is_old(place: &str) -> bool {
    PLACES.contains(&place)
}

/// Moves what an older version left elsewhere, when the app does not have it yet. When that goes wrong the app opens as a new
/// one, and what was there is still there for the next time. Only a card that is gone counts.
pub(super) async fn take_over(files: &mut Files<'_>, card: &Card<'_>, folder: &HomeName) -> Result<(), Error> {
    let home = Line::from_format(format_args!("{DATA}/{}", folder.as_str()));
    if let Some(old) = card.old_folder.filter(|old| is_old(old)) {
        gone(carry(files, old, home.as_str()).await)?;
    }
    if let Some((old, new)) = card.old_file.filter(|(old, _)| is_old(old)) {
        let new = Line::from_format(format_args!("{}/{new}", home.as_str()));
        gone(carry(files, old, new.as_str()).await)?;
    }
    Ok(())
}

fn gone(end: Result<(), Error>) -> Result<(), Error> {
    if end == Err(Error::Gone) { end } else { Ok(()) }
}

async fn carry(files: &mut Files<'_>, old: &str, new: &str) -> Result<(), Error> {
    let old = Line::from_format(format_args!("/ext/{old}"));
    if files.stat(path(new)?).await != Err(Error::NotFound) {
        return Ok(());
    }
    files.stat(path(old.as_str())?).await?;
    make_way(files, split(new).0).await?;
    files.rename(path(old.as_str())?, path(new)?).await
}

#[cfg(test)]
mod tests {
    use oxiflipper_apps::{Visit, each};
    use oxiflipper_kit::App;

    use super::is_old;

    #[test]
    fn what_our_apps_left_elsewhere_is_known_here() {
        struct Look;
        impl Visit for Look {
            fn visit<A: App>(&mut self) {
                let places = [A::ABOUT.old_folder, A::OLD_FILE.map(|file| file.from)];
                for place in places.into_iter().flatten() {
                    assert!(is_old(place), "{place}, of {}", A::ABOUT.id);
                }
            }
        }
        each(&mut Look);
    }
}
