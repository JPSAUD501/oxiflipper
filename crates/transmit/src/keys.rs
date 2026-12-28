// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use oxiflipper_files::Place;
use oxiflipper_ports::Files;
use oxiflipper_ports::codes::{Cipher, Code, Codes, Needs, Owner, Search, Secret, SecretReader, Secrets};

use crate::place;

/// The keys of the makers, those that come with the firmware and those of the person.
pub const KEYS: [&str; 2] = ["/ext/subghz/assets/keeloq_mfcodes", "/ext/subghz/assets/keeloq_mfcodes_user"];

/// What a protocol needs to read or make its codes, and the code with the name of who made the remote. Without the file
/// it is as if the card did not know that maker.
pub async fn secret(files: &mut Files<'_>, cipher: &mut dyn Cipher, codes: &dyn Codes, code: Code) -> (Code, Secret) {
    match code.protocol().needs() {
        Needs::Maker => maker(files, cipher, codes, code).await,
        needs => (code, table(files, cipher, needs).await),
    }
}

/// The same for a protocol whose makers each have a key.
pub async fn maker(files: &mut Files<'_>, cipher: &mut dyn Cipher, codes: &dyn Codes, code: Code) -> (Code, Secret) {
    let mut search = Search::new(codes, &code);
    for path in KEYS {
        if search.is_over() {
            break;
        }
        let mut offer = |secrets| matches!(secrets, Secrets::Key(key) if search.offer(codes, &key));
        read_secrets(files, cipher, path, &mut offer).await;
    }
    search.finish(codes)
}

/// A maker, by the name that its key has on the card.
pub async fn owner(files: &mut Files<'_>, cipher: &mut dyn Cipher, name: &str) -> Option<Owner> {
    // Two of them encrypt nothing, and need no key.
    let mut owner = [Owner::AN_MOTORS, Owner::HCS101].into_iter().find(|owner| owner.name().as_str() == name);
    for path in KEYS {
        if owner.is_some() {
            break;
        }
        let mut offer = |secrets| {
            if let Secrets::Key(key) = secrets
                && key.name.as_str() == name
            {
                owner = Owner::of(&key);
            }
            owner.is_some()
        };
        read_secrets(files, cipher, path, &mut offer).await;
    }
    owner
}

/// The table that a protocol needs, if it needs one and the card has it.
pub async fn table(files: &mut Files<'_>, cipher: &mut dyn Cipher, needs: Needs) -> Secret {
    let table = match needs {
        Needs::Nothing | Needs::Maker => return Secret::None,
        Needs::NiceFlorSTable => "/ext/subghz/assets/nice_flor_s",
        Needs::AlutechAt4nTable => "/ext/subghz/assets/alutech_at_4n",
    };
    let mut secret = Secret::None;
    read_secrets(files, cipher, table, &mut |secrets| {
        if let Secrets::Table(table) = secrets {
            secret = Secret::Table(table);
        }
        true
    })
    .await;
    secret
}

/// Gives each secret of a file, until one was the last that somebody needs.
pub async fn read_secrets(
    files: &mut Files<'_>,
    cipher: &mut dyn Cipher,
    path: &str,
    is_last: &mut dyn FnMut(Secrets) -> bool,
) {
    let Ok(path) = place(path) else { return };
    let Ok(mut file) = files.open(path).await else { return };
    let mut reader = SecretReader::default();
    let mut cipher = Chip(cipher);
    // A line that is wrong is only about its own key.
    let _ = files
        .read_text(&mut file, Place::START, |part| match reader.read(&part, &mut cipher) {
            Ok(Some(secrets)) if is_last(secrets) => ControlFlow::Break(()),
            _ => ControlFlow::Continue(()),
        })
        .await;
}

/// The chip, for whoever wants to know what it is.
pub struct Chip<'c>(pub &'c mut dyn Cipher);

impl Cipher for Chip<'_> {
    fn decrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        self.0.decrypt(block)
    }

    fn encrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        self.0.encrypt(block)
    }
}
