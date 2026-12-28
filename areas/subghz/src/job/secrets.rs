// SPDX-License-Identifier: GPL-3.0-only

//! What the card has of the keys and tables of the makers, and a file of them that somebody encrypts.

use oxiflipper_app::Tell;
use oxiflipper_design::Line;
use oxiflipper_files::{Error, Fault, Reader};
use oxiflipper_ports::codes::{Cipher, Codes, Needs, Sealer, Secret, SecretReader, Secrets};
use oxiflipper_ports::{Files, Random, Saving};

use super::{KEYS, Trouble, card::number, place, read_secrets, secret_of_new, table};
use crate::{Brand, Found, Tables};

/// Which of the files with keys of makers have any.
pub async fn makers(files: &mut Files<'_>, cipher: &mut dyn Cipher, codes: &dyn Codes) -> [bool; KEYS.len()] {
    let mut has_any = [false; KEYS.len()];
    for (path, has_any) in KEYS.into_iter().zip(&mut has_any) {
        read_secrets(files, cipher, codes, path, &mut |secrets| {
            *has_any |= matches!(secrets, Secrets::Key(_));
            *has_any
        })
        .await;
    }
    has_any
}

pub async fn tables(files: &mut Files<'_>, cipher: &mut dyn Cipher, codes: &dyn Codes) -> Tables {
    let has_makers = makers(files, cipher, codes).await.contains(&true);
    let has_nice = table(files, cipher, codes, Needs::NiceFlorSTable).await != Secret::None;
    let has_alutech = table(files, cipher, codes, Needs::AlutechAt4nTable).await != Secret::None;
    Tables { has_makers, has_nice, has_alutech }
}

pub async fn known(
    brand: Option<Brand>,
    files: &mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &dyn Codes,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let Some(brand) = brand else { return Ok(()) };
    let mut known = 0;
    for (at, model) in brand.models().enumerate() {
        if secret_of_new(files, cipher, codes, model.recipe()).await.is_ok() {
            known |= 1 << at;
        }
    }
    tell.fact(Found::Known(known)).await;
    Ok(())
}

/// Goes through the plain file once, and has one secret in memory at a time.
#[allow(clippy::too_many_arguments, reason = "each is a part of the device, or says what to make")]
pub async fn encrypt<'f>(
    from: &str,
    to: &mut Line,
    start: Option<[u8; 16]>,
    is_numbered: bool,
    files: &'f mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &dyn Codes,
    random: &dyn Random,
    tell: &Tell<'_, Found>,
) -> Result<Saving<'f>, Trouble> {
    let mut file = files.open(place(from)?).await?;
    number(to, is_numbered, files, tell).await?;
    let start = match start {
        Some(start) => start,
        None => {
            let mut start = [0; 16];
            random.fill(&mut start)?;
            start
        }
    };
    let (mut text, mut secrets, mut sealer) = (Reader::<256>::new(), SecretReader::default(), Sealer::new(start));
    let mut saving = files.save(place(to.as_str())?).await?;
    let (mut has_any, mut at, mut line) = (false, 0, 1);
    loop {
        let mut room = [0; 128];
        let count = saving.read(&mut file, at, &mut room).await?;
        at += count as u64;
        let mut bytes = &room[..count];
        loop {
            let part = if count == 0 { text.finish() } else { text.next(&mut bytes) };
            let Some(part) = part else { break };
            line = part.place.line;
            // Everything in it is to be in the new file, so one line that makes no sense is enough to stop.
            let Some(secret) = codes.read_secret(&mut secrets, &part, cipher)? else { continue };
            if !has_any {
                saving.write_text(sealer.header(&secret)).await?;
                has_any = true;
            }
            saving.write(sealer.seal(&secret, cipher).as_bytes()).await?;
        }
        if count == 0 {
            return match secrets.missing() {
                None if has_any => Ok(saving),
                fault => Err(Error { line, fault: fault.unwrap_or(Fault::TooFew) }.into()),
            };
        }
    }
}
