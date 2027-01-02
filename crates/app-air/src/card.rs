// SPDX-License-Identifier: GPL-3.0-only

//! What is read from the card, and written to it, for the radio. The app never sees any of the secrets.

use core::ops::ControlFlow;

use oxiflipper_files::{Place, Update};
use oxiflipper_kit::Buttons;
use oxiflipper_ports::codes::{
    BinRaw, Cipher, Code, Codes, Key, Needs, Player, Recording, Saved, Search, Secret, SecretReader, Secrets, Settings,
    SettingsReader, Signal, SubReader,
};
use oxiflipper_ports::{Files, Folder, Path};
use oxiflipper_storage::{Error, File};

use crate::parts::{Opens, Trouble, Vault};

const ASSETS: Folder = Folder::new("subghz/assets");
/// The frequencies and presets that the person added.
const LISTS: &str = "setting_user";
const MAKERS: [&str; 2] = ["keeloq_mfcodes", "keeloq_mfcodes_user"];
const NICE_FLOR_S: &str = "nice_flor_s";
const ALUTECH_AT_4N: &str = "alutech_at_4n";

/// By a name from the root of the card, which the sandbox looked at.
fn place(name: &str) -> Result<Path<'_>, Error> {
    Folder::CARD.path(name)
}

/// A file that cannot be read is as none, and one line that is wrong is only about itself.
pub(crate) async fn read_settings(files: &mut Files<'_>, settings: &mut Settings) {
    *settings = Settings::new();
    let mut reader = SettingsReader::default();
    if let Ok(path) = ASSETS.path(LISTS)
        && let Ok(mut file) = files.open(path).await
    {
        let each = |part: oxiflipper_files::Part<'_>| -> ControlFlow<()> {
            let _ = reader.read(&part, settings);
            ControlFlow::Continue(())
        };
        let _ = files.read_text(&mut file, Place::START, each).await;
    }
}

/// All that a file says, and the file to read a recording on from. `bits` gets those of a signal that nobody knows.
pub(crate) async fn read(files: &mut Files<'_>, name: &str, bits: &mut BinRaw) -> Result<(Saved, File), Trouble> {
    let mut file = files.open(place(name)?).await?;
    let mut reader = SubReader::new(Some(bits));
    let each = |part: oxiflipper_files::Part<'_>| match reader.read(&part) {
        Ok(false) => ControlFlow::Continue(()),
        Ok(true) => ControlFlow::Break(Ok(())),
        Err(error) => ControlFlow::Break(Err(error)),
    };
    if let ControlFlow::Break(Err(error)) = files.read_text(&mut file, Place::START, each).await? {
        return Err(error.into());
    }
    Ok((reader.finish()?, file))
}

/// Puts what changed in a code into its file, and is over when it is there.
pub(crate) async fn update(files: &mut Files<'_>, name: &str, code: &Code) -> Result<(), Trouble> {
    let path = place(name)?;
    let mut file = files.open(path).await?;
    let mut update: Update<'_, 2> = code.update();
    let each = |part: oxiflipper_files::Part<'_>| -> ControlFlow<()> {
        update.scan(&part);
        ControlFlow::Continue(())
    };
    let _ = files.read_text(&mut file, Place::START, each).await?;
    let mut saving = files.save(path).await?;
    saving.write_pieces(&mut file, &mut update.pieces()).await?;
    Ok(saving.finish().await?)
}

/// The buttons that a remote has besides the one that was saved.
pub(crate) async fn buttons(
    files: &mut Files<'_>,
    vault: &impl Vault,
    codes: &dyn Codes,
    name: &str,
) -> Result<Buttons, Trouble> {
    let mut bits = BinRaw::EMPTY;
    let (saved, _) = read(files, name, &mut bits).await?;
    let Signal::Code(code) = saved.signal else { return Ok(Buttons::NONE) };
    let (code, secret) = secret(files, vault, codes, code).await;
    let keys = [Key::Up, Key::Down, Key::Left, Key::Right].into_iter();
    Ok(keys.filter(|key| codes.button(&code, *key, &secret).is_some()).fold(Buttons::NONE, Buttons::with))
}

/// What a protocol needs to read or make its codes, and the code with the name of who made the remote. Without the file
/// it is as if the card did not know that maker.
pub(crate) async fn secret(files: &mut Files<'_>, vault: &impl Vault, codes: &dyn Codes, code: Code) -> (Code, Secret) {
    let table = match code.protocol().needs() {
        Needs::Nothing => return (code, Secret::None),
        Needs::Maker => {
            let mut search = Search::new(codes, &code);
            for name in MAKERS {
                if search.is_over() {
                    break;
                }
                let offer = |secrets| matches!(secrets, Secrets::Key(key) if search.offer(codes, &key));
                read_secrets(files, vault, name, offer).await;
            }
            return search.finish(codes);
        }
        Needs::NiceFlorSTable => NICE_FLOR_S,
        Needs::AlutechAt4nTable => ALUTECH_AT_4N,
    };
    let mut secret = Secret::None;
    let keep = |secrets| {
        if let Secrets::Table(table) = secrets {
            secret = Secret::Table(table);
        }
        true
    };
    read_secrets(files, vault, table, keep).await;
    (code, secret)
}

/// Gives each secret of a file, until one was the last that somebody needs.
async fn read_secrets(files: &mut Files<'_>, vault: &impl Vault, name: &str, mut is_last: impl FnMut(Secrets) -> bool) {
    let Ok(path) = ASSETS.path(name) else { return };
    let Ok(mut file) = files.open(path).await else { return };
    let mut reader = SecretReader::default();
    let mut cipher = Opened(vault.open().await);
    let each = |part: oxiflipper_files::Part<'_>| match reader.read(&part, &mut cipher) {
        Ok(Some(secrets)) if is_last(secrets) => ControlFlow::Break(()),
        // A line that is wrong is only about its own key.
        _ => ControlFlow::Continue(()),
    };
    let _ = files.read_text(&mut file, Place::START, each).await;
}

/// Without the key of the chip only a file that is not encrypted makes sense.
struct Opened<C>(Option<C>);

impl<C: Opens> Cipher for Opened<C> {
    fn decrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        self.0.as_mut().map_or(block, |cipher| cipher.decrypt(block))
    }

    /// Nothing here makes such a file.
    fn encrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        block
    }
}

/// A recording that is read while it goes out.
pub(crate) struct OnCard<'f, 'p> {
    files: &'f mut Files<'p>,
    file: &'f mut File,
    at: u64,
}

impl<'f, 'p> OnCard<'f, 'p> {
    pub fn play(files: &'f mut Files<'p>, file: &'f mut File, from: Place) -> Player<Self> {
        Player::new(Self { files, file, at: from.offset.into() }, from)
    }
}

impl Recording for OnCard<'_, '_> {
    type Error = Trouble;

    async fn read(&mut self, out: &mut [u8]) -> Result<usize, Trouble> {
        let count = self.files.read(self.file, self.at, out).await?;
        self.at += count as u64;
        Ok(count)
    }
}
