// SPDX-License-Identifier: GPL-3.0-only

//! The files that upstream keeps, so that a key made there goes on working here and the other way round.

use oxiflipper_files::{Data, Error, Fault, Header, Kind, Line, Value, Writer, header, parts};

use crate::doors::{Card, Chip, ChipFault, Slot};

/// What is kept on the SD card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum File {
    /// What every other key is made from. Whoever loses it is locked out.
    Key,
    /// How many times it has signed.
    Counter,
    /// The certificate that a site gets with a new key, in DER. It may not be there.
    Certificate,
    /// The private key that belongs to it.
    CertificateKey,
}

impl File {
    pub const fn path(self) -> &'static str {
        match self {
            Self::Key => "/ext/u2f/key.u2f",
            Self::Counter => "/ext/u2f/cnt.u2f",
            Self::Certificate => "/ext/u2f/assets/cert.der",
            Self::CertificateKey => "/ext/u2f/assets/cert_key.u2f",
        }
    }

    /// Where an older firmware kept it, in the memory of the device. Upstream moves it to the card at each start, and
    /// gives it the name of the new one with `.old` after it if there is one already.
    pub const fn old_path(self) -> Option<&'static str> {
        match self {
            Self::Key => Some("/int/.key.u2f"),
            Self::Counter => Some("/int/.cnt.u2f"),
            Self::Certificate | Self::CertificateKey => None,
        }
    }
}

const KEY: &str = "Flipper U2F Device Key File";
const COUNTER: &str = "Flipper U2F Counter File";
const CERTIFICATE_KEY: &str = "Flipper U2F Certificate Key File";

const KINDS: &[Kind<File>] = &[
    Kind { name: KEY, versions: 1..=1, kind: File::Key },
    // Version 1 has the bytes of the counter the wrong way round.
    Kind { name: COUNTER, versions: 1..=2, kind: File::Counter },
    Kind { name: CERTIFICATE_KEY, versions: 1..=1, kind: File::CertificateKey },
];

/// At the end of a counter, so that one that was opened with the wrong key is noticed.
const CONTROL: u32 = 0xAA55_00FF;

/// Room for the longest that is written here, and for comments in one that a person wrote.
const LONGEST: usize = 512;

/// How a private key lies in its file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Lock {
    In(Slot),
    /// As it is. The person wrote it, and it is locked at once.
    Open,
}

/// A file with a secret of 32 bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Secret {
    version: u32,
    lock: Lock,
    iv: [u8; 16],
    data: [u8; 32],
}

/// Why a secret could not be had.
#[derive(Debug)]
pub(crate) enum Missed<F> {
    Card(F),
    Chip(ChipFault),
    File(Error),
    /// It was opened, and what came out makes no sense: another device closed it.
    Sealed,
}

impl<F> From<ChipFault> for Missed<F> {
    fn from(fault: ChipFault) -> Self {
        Self::Chip(fault)
    }
}

impl<F> From<Error> for Missed<F> {
    fn from(error: Error) -> Self {
        Self::File(error)
    }
}

/// The key of this device, and what tells its file from another.
pub(crate) struct DeviceKey {
    pub key: [u8; 32],
    iv: [u8; 16],
}

impl DeviceKey {
    pub async fn load<C: Card>(card: &mut C, chip: &mut impl Chip) -> Result<Option<Self>, Missed<C::Fault>> {
        let Some(secret) = Secret::load(card, File::Key).await? else { return Ok(None) };
        Ok(Some(Self { key: secret.open(chip).await?, iv: secret.iv }))
    }

    pub async fn make<C: Card>(card: &mut C, chip: &mut impl Chip) -> Result<Self, Missed<C::Fault>> {
        let mut key = [0; 32];
        chip.random(&mut key).await?;
        let secret = Secret::close(chip, 1, &key).await?;
        secret.save(card, File::Key).await?;
        Ok(Self { key, iv: secret.iv })
    }

    /// Whether the card that is in now is the one that this came from. No two files have the same start.
    pub async fn is_on<C: Card>(&self, card: &mut C) -> Result<bool, C::Fault> {
        match Secret::load(card, File::Key).await {
            Ok(secret) => Ok(secret.is_some_and(|secret| secret.iv == self.iv)),
            Err(Missed::Card(fault)) => Err(fault),
            Err(_) => Ok(false),
        }
    }
}

pub(crate) async fn load_counter<C: Card>(card: &mut C, chip: &mut impl Chip) -> Result<Option<u32>, Missed<C::Fault>> {
    let Some(secret) = Secret::load(card, File::Counter).await? else { return Ok(None) };
    let plain = secret.open(chip).await?;
    let ([counter, .., control], []) = plain.as_chunks::<4>() else { return Err(Missed::Sealed) };
    if u32::from_le_bytes(*control) != CONTROL {
        return Err(Missed::Sealed);
    }
    if secret.version == 1 {
        let counter = u32::from_be_bytes(*counter);
        save_counter(card, chip, counter).await?;
        return Ok(Some(counter));
    }
    Ok(Some(u32::from_le_bytes(*counter)))
}

pub(crate) async fn save_counter<C: Card>(
    card: &mut C,
    chip: &mut impl Chip,
    counter: u32,
) -> Result<(), Missed<C::Fault>> {
    let mut plain = [0; 32];
    // Between the two there is only chance, so that the same counter never looks the same.
    chip.random(&mut plain[4..28]).await?;
    plain[..4].copy_from_slice(&counter.to_le_bytes());
    plain[28..].copy_from_slice(&CONTROL.to_le_bytes());
    Secret::close(chip, 2, &plain).await?.save(card, File::Counter).await
}

pub(crate) async fn load_certificate_key<C: Card>(
    card: &mut C,
    chip: &mut impl Chip,
) -> Result<Option<[u8; 32]>, Missed<C::Fault>> {
    let Some(secret) = Secret::load(card, File::CertificateKey).await? else { return Ok(None) };
    let key = secret.open(chip).await?;
    if secret.lock == Lock::Open {
        Secret::close(chip, 1, &key).await?.save(card, File::CertificateKey).await?;
    }
    Ok(Some(key))
}

impl Secret {
    async fn load<C: Card>(card: &mut C, file: File) -> Result<Option<Self>, Missed<C::Fault>> {
        let mut text = [0; LONGEST];
        let Some(length) = card.read(file, &mut text).await.map_err(Missed::Card)? else { return Ok(None) };
        let text = text.get(..length).ok_or(Error { line: 1, fault: Fault::TooLong })?;
        Ok(Some(Self::read(text, file)?))
    }

    fn read(text: &[u8], file: File) -> Result<Self, Error> {
        let mut header = Header::new(KINDS);
        let (mut version, mut lock, mut iv, mut data) = (None, None, None, None);
        let mut line = 1;
        parts(text, |part| {
            line = part.place.line;
            if let Some((kind, found)) = header.read(&part)? {
                if kind != file {
                    return Err(Error { line, fault: Fault::OtherKind });
                }
                version = Some(found);
            }
            let Some(field) = part.field else { return Ok(()) };
            match field.key {
                "Type" => {
                    lock = Some(match field.value.numbers::<u32>().one()? {
                        0 => Lock::In(Slot::Factory),
                        1 => Lock::In(Slot::Own),
                        2 => Lock::Open,
                        _ => return Err(field.value.error(Fault::Unknown)),
                    });
                }
                "IV" => iv = Some(field.value.bytes().all()?),
                "Data" => data = Some(first(field.value)?),
                _ => {}
            }
            Ok(())
        })?;
        let missing = |key| Error { line, fault: Fault::Missing(key) };
        let version = version.ok_or(Error { line, fault: header.missing().unwrap_or(Fault::OtherKind) })?;
        let lock = match file {
            File::CertificateKey => lock.ok_or(missing("Type"))?,
            _ => Lock::In(Slot::Own),
        };
        let iv = if lock == Lock::Open { [0; 16] } else { iv.ok_or(missing("IV"))? };
        Ok(Self { version, lock, iv, data: data.ok_or(missing("Data"))? })
    }

    async fn open(&self, chip: &mut impl Chip) -> Result<[u8; 32], ChipFault> {
        let Lock::In(slot) = self.lock else { return Ok(self.data) };
        let mut data = turned(&self.data);
        chip.decrypt(slot, &turned(&self.iv), &mut data).await?;
        Ok(turned(&data))
    }

    async fn close(chip: &mut impl Chip, version: u32, plain: &[u8; 32]) -> Result<Self, ChipFault> {
        let mut iv = [0; 16];
        chip.random(&mut iv).await?;
        let mut data = turned(plain);
        chip.encrypt(Slot::Own, &turned(&iv), &mut data).await?;
        Ok(Self { version, lock: Lock::In(Slot::Own), iv, data: turned(&data) })
    }

    async fn save<C: Card>(&self, card: &mut C, file: File) -> Result<(), Missed<C::Fault>> {
        // Upstream reads 48 bytes and uses 32. The last 16 are whatever was in its memory.
        let mut data = [0; 48];
        data[..32].copy_from_slice(&self.data);
        let name = KINDS.iter().find(|kind| kind.kind == file).map_or("", |kind| kind.name);
        let [filetype, version] = header(name, self.version);
        let mut text = [0; LONGEST];
        let kind = (file == File::CertificateKey).then_some(Line::Field("Type", Data::Number(1)));
        let lines = [Some(filetype), Some(version), kind]
            .into_iter()
            .flatten()
            .chain([Line::Field("IV", Data::Bytes(&self.iv)), Line::Field("Data", Data::Bytes(&data))]);
        let length = Writer::new(lines).fill(&mut text);
        card.save(file, &text[..length]).await.map_err(Missed::Card)
    }
}

/// The 32 bytes that count. After them there may be 16 that do not.
fn first(value: Value<'_>) -> Result<[u8; 32], Error> {
    let mut bytes = value.bytes();
    let mut first = [0; 32];
    for byte in &mut first {
        *byte = bytes.next().ok_or(value.error(Fault::TooFew))??;
    }
    Ok(first)
}

/// Upstream gives the bytes to the chip as numbers of 32 bits and leaves the chip set for numbers, so each four are the
/// other way round from what AES has them.
fn turned<const COUNT: usize>(bytes: &[u8; COUNT]) -> [u8; COUNT] {
    let mut turned = *bytes;
    turned.as_chunks_mut::<4>().0.iter_mut().for_each(|word| word.reverse());
    turned
}
