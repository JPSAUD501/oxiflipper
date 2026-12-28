// SPDX-License-Identifier: GPL-3.0-only

//! Opens a tag with a password or a key that somebody has: the person, the reader of the tag, or whoever made it.

use oxiflipper_felica::{Login as FelicaLogin, Trust};
use oxiflipper_nfc::{Trouble as Loss, a};
use oxiflipper_ports::Near;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_slix::{Knowing, Opening, Password, Slix, TONIEBOX};
use oxiflipper_ultralight::{Login, password};

use super::{Air, Trouble, read::Losing};
use crate::{
    card::{Felica, InHand, Kind, Uid},
    held::Dump,
    part::{Cards, Family, only, takes},
    said,
    work::{Found, Method, Risk, Secret, Unlocked, Wants},
};

/// Whether something of such a card can be behind a password or a key that this version knows how to say.
fn has_secret(kind: Kind) -> bool {
    match kind {
        Kind::Ultralight { model, .. } => {
            model.settings().is_some() || model == oxiflipper_ultralight::Model::UltralightC
        }
        Kind::Slix(_) | Kind::Felica(Felica::Lite | Felica::LiteS) => true,
        _ => false,
    }
}

/// What the tag will be opened with, or why it is not.
pub(super) fn prepare<C: Cards>(method: Method, of: Wants, dump: &mut Dump) -> Result<Found, Trouble> {
    let hand = match of {
        // It says nothing, not even its number, before it hears the password.
        Wants::SlixL => None,
        Wants::Hand | Wants::Ntag => Some(said::sum::<C>(dump).ok_or(Trouble::Code(ProblemCode::NotFound))?),
    };
    match &hand {
        Some(hand) if !has_secret(hand.kind) => return Ok(Found::Unlocked(Unlocked::NoPassword)),
        Some(hand) if hand.is_whole() => return Ok(Found::Unlocked(Unlocked::Already)),
        _ => {}
    }
    let of_number = |make: fn(&[u8; 7]) -> [u8; 4]| {
        let uid = hand.as_ref().and_then(|InHand { uid, .. }| uid.bytes().try_into().ok());
        uid.map(|uid| Secret::Password(make(&uid)))
    };
    let secret = match method {
        Method::Amiibo => of_number(password::amiibo),
        Method::Xiaomi => of_number(password::xiaomi),
        Method::Toniebox => Some(Secret::Password(TONIEBOX[0])),
        Method::Reader(password) => Some(Secret::Password(password)),
        Method::Typed(secret) => Some(secret),
    };
    Ok(match secret {
        Some(secret) => {
            let risk = if of == Wants::SlixL { Risk::NoLimit } else { said::risk(dump) };
            Found::Prepared { secret, risk }
        }
        // Such a password is made from a number of seven bytes, and this tag has another one.
        None => Found::Unlocked(Unlocked::NoPassword),
    })
}

/// Opens the tag and reads what was closed. Each password goes out once when the tag could lock itself.
pub(super) async fn unlock<C: Cards, N: Near>(
    air: &mut Air<'_, N>,
    secret: Secret,
    risk: Risk,
    of: Wants,
    chance: [u8; 16],
    dump: &mut Dump,
) -> Result<Unlocked, Trouble> {
    if of == Wants::SlixL {
        *dump = Dump::V { card: oxiflipper_iso15693::Card::new(), slix: Some(Slix::new()) };
    }
    match (dump, secret) {
        (Dump::Ultralight(card), secret) => {
            only!(takes::<C>(Family::Ultralight), unlock_ultralight(air, secret, risk, chance, card))
                .unwrap_or(Ok(Unlocked::NoPassword))
        }
        (Dump::V { card, slix: Some(slix) }, Secret::Password(password)) if of == Wants::SlixL => {
            only!(takes::<C>(Family::V), unlock_hidden(air, password, card, slix)).unwrap_or(Ok(Unlocked::NoPassword))
        }
        (Dump::V { card, slix: Some(slix) }, Secret::Password(password)) => {
            only!(takes::<C>(Family::V), unlock_slix(air, password, card, slix)).unwrap_or(Ok(Unlocked::NoPassword))
        }
        (Dump::Felica(card), Secret::Key(key)) => {
            only!(takes::<C>(Family::Felica), unlock_felica(air, key, chance, card)).unwrap_or(Ok(Unlocked::NoPassword))
        }
        _ => Ok(Unlocked::NoPassword),
    }
}

async fn unlock_ultralight<N: Near>(
    air: &mut Air<'_, N>,
    secret: Secret,
    risk: Risk,
    chance: [u8; 16],
    card: &mut oxiflipper_ultralight::Card,
) -> Result<Unlocked, Trouble> {
    let mut waiting = Losing::default();
    let [a, b, c, d, e, f, g, h, ..] = chance;
    let secret = match secret {
        Secret::Password(password) => oxiflipper_ultralight::Secret::Password(password),
        Secret::Key(key) => oxiflipper_ultralight::Secret::Key { key, random: [a, b, c, d, e, f, g, h] },
    };
    let before = card.known();
    loop {
        let reading = oxiflipper_ultralight::Reading::new(card).open_with(secret);
        let mut reader = a::Reader::new(reading);
        let mut telling = air.telling(&mut reader, 0, |reader| reader.identity().map(|_| (0, 0)));
        air.talk(&mut telling).await?;
        let (result, login) = (reader.result(), reader.dialog().login());
        let is_over = matches!(result, Some(Ok(())));
        match login {
            Login::Wrong => return Ok(Unlocked::Wrong),
            // Nobody knows if the tag counted it, so one that counts does not hear it again.
            Login::Unheard if is_over || risk != Risk::NoLimit => return Ok(Unlocked::Wrong),
            Login::NotTried if is_over => return Ok(Unlocked::Already),
            Login::Right if is_over => {
                let (read, total) = (card.known(), card.total());
                return Ok(match read {
                    _ if read == total => Unlocked::All { read, total },
                    _ if read == before => Unlocked::Wrong,
                    _ => Unlocked::Some { read, total },
                });
            }
            Login::NotTried | Login::Unheard | Login::Right => {}
        }
        match result {
            Some(Err(Loss::OtherCard | Loss::OtherKind)) => return Ok(Unlocked::Another),
            Some(Err(loss)) => waiting.wait(loss, air).await?,
            _ => waiting.wait(Loss::Gone, air).await?,
        }
    }
}

/// One that says nothing before it hears its password, and then has a number.
async fn unlock_hidden<N: Near>(
    air: &mut Air<'_, N>,
    password: [u8; 4],
    card: &mut oxiflipper_iso15693::Card,
    slix: &mut Slix,
) -> Result<Unlocked, Trouble> {
    let mut waiting = Losing::default();
    loop {
        // The figures of a Toniebox have one of two.
        let both = [password, TONIEBOX[1]];
        let passwords = if password == TONIEBOX[0] { &both[..] } else { &both[..1] };
        let reading = oxiflipper_slix::Reading::new(card, slix);
        let mut reader = oxiflipper_slix::Reader::looking_for(Opening::with(passwords), reading);
        air.talk(&mut reader).await?;
        match (reader.result(), reader.identity().copied()) {
            (Some(Ok(())), Some(tag)) => {
                return Ok(match tag.password {
                    Some(_) => Unlocked::Shown(Uid::new(&tag.tag.uid)),
                    None => Unlocked::Already,
                });
            }
            (Some(Err(Loss::Silent)), None) => return Ok(Unlocked::Wrong),
            (Some(Err(loss)), _) => waiting.wait(loss, air).await?,
            _ => waiting.wait(Loss::Gone, air).await?,
        }
    }
}

async fn unlock_slix<N: Near>(
    air: &mut Air<'_, N>,
    password: [u8; 4],
    card: &mut oxiflipper_iso15693::Card,
    slix: &mut Slix,
) -> Result<Unlocked, Trouble> {
    let mut waiting = Losing::default();
    let (uid, passwords) = (card.uid, [password]);
    loop {
        let mut reader = oxiflipper_slix::Reader::looking_for(Opening::with(&passwords), ());
        air.talk(&mut reader).await?;
        match (reader.result(), reader.identity()) {
            (Some(Ok(())), Some(tag)) if tag.tag.uid == uid => break,
            (Some(Ok(())), Some(_)) => return Ok(Unlocked::Another),
            (Some(Err(Loss::Silent)), None) => return Ok(Unlocked::Wrong),
            (Some(Err(loss)), _) => waiting.wait(loss, air).await?,
            _ => waiting.wait(Loss::Gone, air).await?,
        }
    }
    let passwords = [(Password::Read, password)];
    let reading = oxiflipper_slix::Reading::new(card, slix);
    let mut reader = oxiflipper_slix::Reader::looking_for(Opening::default(), Knowing::new(&passwords, reading));
    air.talk(&mut reader).await?;
    let (result, wrong) = (reader.result(), reader.dialog().wrong());
    let total = card.blocks();
    let read = total - card.missing().count() as u16;
    Ok(match result {
        _ if wrong.is_some() => Unlocked::Wrong,
        Some(Ok(())) if read == total => {
            slix.set_password(Password::Read, password);
            Unlocked::All { read, total }
        }
        Some(Ok(())) => Unlocked::Some { read, total },
        _ => Unlocked::Wrong,
    })
}

async fn unlock_felica<N: Near>(
    air: &mut Air<'_, N>,
    key: [u8; 16],
    chance: [u8; 16],
    card: &mut oxiflipper_felica::Card,
) -> Result<Unlocked, Trouble> {
    let mut waiting = Losing::default();
    let before = card.identity;
    loop {
        let mut reader = oxiflipper_felica::Reader::new(());
        air.talk(&mut reader).await?;
        match (reader.result(), reader.identity()) {
            (Some(Ok(())), Some(tag)) if tag.is_same_card(&before) => break,
            (Some(Ok(())), Some(_)) => return Ok(Unlocked::Another),
            (Some(Err(loss)), _) => waiting.wait(loss, air).await?,
            _ => waiting.wait(Loss::Gone, air).await?,
        }
    }
    let login = Some(FelicaLogin { key, challenge: chance });
    let mut reader = oxiflipper_felica::Reader::new(oxiflipper_felica::Reading::with(card, login));
    air.talk(&mut reader).await?;
    let trust = reader.dialog().trust();
    let is_over = reader.result() == Some(Ok(()));
    let total = oxiflipper_felica::LiteBlock::COUNT as u16;
    let read = total - card.missing().count() as u16;
    Ok(match trust {
        Trust::LoggedIn | Trust::Genuine if is_over && read == total => Unlocked::All { read, total },
        Trust::LoggedIn | Trust::Genuine => Unlocked::Some { read, total },
        Trust::None | Trust::WrongKey => Unlocked::Wrong,
    })
}
