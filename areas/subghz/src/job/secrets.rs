// SPDX-License-Identifier: GPL-3.0-only

//! What the card has of the keys and tables of the makers, and a file of them that somebody encrypts.

use oxiflipper_design::Line;
use oxiflipper_files::{Error, Fault, Reader};
use oxiflipper_ports::codes::{Needs, Sealer, Secret, SecretReader, Secrets};
use oxiflipper_ports::{Random, Saving};

use super::{Bench, KEYS, Trouble, card::number, place, read_secrets, secret_of_new, table};
use crate::{Brand, Found, Tables};

/// Which of the files with keys of makers have any.
pub async fn makers(bench: &mut Bench<'_>) -> [bool; KEYS.len()] {
    let mut has_any = [false; KEYS.len()];
    for (path, has_any) in KEYS.into_iter().zip(&mut has_any) {
        read_secrets(&mut bench.files, bench.cipher, bench.codes, path, &mut |secrets| {
            *has_any |= matches!(secrets, Secrets::Key(_));
            *has_any
        })
        .await;
    }
    has_any
}

pub async fn tables(bench: &mut Bench<'_>) -> Tables {
    let has_makers = makers(bench).await.contains(&true);
    let Bench { files, cipher, codes, .. } = bench;
    let has_nice = table(files, *cipher, *codes, Needs::NiceFlorSTable).await != Secret::None;
    let has_alutech = table(files, *cipher, *codes, Needs::AlutechAt4nTable).await != Secret::None;
    Tables { has_makers, has_nice, has_alutech }
}

pub async fn known(brand: Option<Brand>, bench: &mut Bench<'_>) -> Result<(), Trouble> {
    let Some(brand) = brand else { return Ok(()) };
    let mut known = 0;
    for (at, model) in brand.models().enumerate() {
        if secret_of_new(bench, model.recipe()).await.is_ok() {
            known |= 1 << at;
        }
    }
    bench.tell.fact(Found::Known(known)).await;
    Ok(())
}

/// Goes through the plain file once, and has one secret in memory at a time.
pub async fn encrypt<'f>(
    from: &str,
    to: &mut Line,
    start: Option<[u8; 16]>,
    is_numbered: bool,
    bench: &'f mut Bench<'_>,
    random: &dyn Random,
) -> Result<Saving<'f>, Trouble> {
    let mut file = bench.files.open(place(from)?).await?;
    number(to, is_numbered, bench).await?;
    let Bench { files, cipher, codes, .. } = bench;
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
            let Some(secret) = codes.read_secret(&mut secrets, &part, *cipher)? else { continue };
            if !has_any {
                saving.write_text(sealer.header(&secret)).await?;
                has_any = true;
            }
            saving.write(sealer.seal(&secret, *cipher).as_bytes()).await?;
        }
        if count == 0 {
            return match secrets.missing() {
                None if has_any => Ok(saving),
                fault => Err(Error { line, fault: fault.unwrap_or(Fault::TooFew) }.into()),
            };
        }
    }
}
