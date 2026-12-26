// SPDX-License-Identifier: GPL-3.0-only

//! A key to log in, with a job as small as it can be, for scripts/usb-test/login.py. Its card is only memory, its random
//! numbers can be guessed, and AES and P-256 are those of RustCrypto: only the cable is on trial. OK says yes to what a
//! program wants, Back ends it, and Left locks the device.

use core::{
    future::poll_fn,
    task::{Context, Poll},
};

use aes::{
    Aes256,
    cipher::{BlockCipherDecrypt, BlockCipherEncrypt, KeyInit},
};
use ecdsa::hazmat::sign_prehashed;
use embassy_stm32::gpio::Input;
use embassy_time::{Instant, Timer};
use heapless::{String, Vec};
use oxiflipper_ports::Plugged;
use oxiflipper_u2f::{Card, Chip, ChipFault, File, News, Packet, Received, Reply, Slot, Start, Token};
use p256::{NonZeroScalar, ecdsa::SigningKey};

use crate::{
    arena::Arena,
    platform::cable::Users,
    ports::key_cable::{KeyCable, LoginKey, packets},
};

/// The 1st of January of 2026.
const DATE: u32 = 1_767_225_600;
/// In milliseconds.
const LOOKS: u64 = 10;

pub struct Keys {
    pub ok: Input<'static>,
    pub back: Input<'static>,
    pub left: Input<'static>,
}

/// What came of it, which a computer asks for later.
#[derive(Clone, Default)]
pub struct Tally {
    /// Who had the cable, when that was in the way.
    pub user: String<48>,
    pub asked: u32,
    pub done: u32,
    /// Questions of programs that stopped asking.
    pub expired: u32,
    /// How often a computer came.
    pub computers: u32,
    /// How much of the arena was free while a computer was there, in bytes.
    pub free: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum End {
    Back,
    Lock,
    InUse,
}

pub struct Login {
    pub key: &'static LoginKey,
    pub keys: Keys,
    pub card: Memory,
    pub chip: Software,
}

enum Event {
    Change,
    Packet(Packet),
    Time,
}

impl Login {
    /// Is a key until the person ends it. Whatever it had is gone when this returns.
    pub async fn go_on(&mut self, users: &'static Users, arena: &Arena, insists: bool, tally: &mut Tally) -> End {
        let Self { key, keys, card, chip } = self;
        let mut hid = defmt::unwrap!(packets(arena));
        let opened = Token::open(card, chip, Start::AsItIs, DATE, hid.room()).await;
        let mut token = defmt::unwrap!(opened.ok()).token;
        hid.restart(Instant::now().as_ticks() as u32);
        let mut cable = KeyCable::new(users, key);
        let mut cable = match Plugged::new(&mut cable, insists) {
            Ok(cable) => cable,
            Err(user) => {
                tally.user = defmt::unwrap!(String::try_from(user.as_str()).ok());
                return End::InUse;
            }
        };

        let (mut is_here, mut asked, mut was_ok) = (false, None, false);
        loop {
            if keys.back.is_low() {
                return End::Back;
            }
            if keys.left.is_low() {
                return End::Lock;
            }
            let is_ok = keys.ok.is_high();
            if is_ok
                && !was_ok
                && let Some(question) = token.question(now())
            {
                token.reply(question, Reply::Agree, now());
                asked = None;
            }
            was_ok = is_ok;
            if asked.is_some() && token.question(now()).is_none() {
                asked = None;
                tally.expired += 1;
            }

            let mut looks = Timer::after_millis(LOOKS);
            let event = poll_fn(|context: &mut Context<'_>| {
                if cable.poll_change(context, is_here).is_ready() {
                    return Poll::Ready(Event::Change);
                }
                if let Poll::Ready(packet) = cable.poll_read(context) {
                    return Poll::Ready(Event::Packet(packet));
                }
                core::pin::Pin::new(&mut looks).poll(context).map(|()| Event::Time)
            });
            match event.await {
                Event::Change => {
                    is_here = !is_here;
                    if is_here {
                        tally.computers += 1;
                        tally.free = arena.free();
                    } else {
                        token.forget();
                        asked = None;
                    }
                }
                Event::Packet(packet) => match hid.receive(&packet, now()) {
                    Received::Nothing => {}
                    // Nobody is left to hear of an answer that did not arrive.
                    Received::Answer(packets) | Received::Wink(packets) => _ = cable.send(packets).await,
                    Received::Message(message) => {
                        let answer = token.answer(card, chip, message.room, message.length, now()).await;
                        let is_sent = cable.send(message.answer(answer.length)).await.is_ok();
                        if is_sent && matches!(answer.news, Some(News::Done(_))) {
                            tally.done += 1;
                        }
                        let question = token.question(now());
                        if question.is_some() && question != asked {
                            asked = question;
                            tally.asked += 1;
                        }
                    }
                },
                Event::Time => {
                    if let Some(late) = hid.tick(now()) {
                        let _ = cable.send([late]).await;
                    }
                }
            }
        }
    }
}

fn now() -> u64 {
    Instant::now().as_millis()
}

#[derive(Default)]
pub struct Memory(Vec<(File, Vec<u8, 512>), 4>);

#[derive(Debug)]
pub struct Full;

impl Card for Memory {
    type Fault = Full;

    async fn read(&mut self, file: File, into: &mut [u8]) -> Result<Option<usize>, Full> {
        let Some((_, text)) = self.0.iter().find(|(name, _)| *name == file) else { return Ok(None) };
        into.iter_mut().zip(text).for_each(|(place, byte)| *place = *byte);
        Ok(Some(text.len()))
    }

    async fn save(&mut self, file: File, text: &[u8]) -> Result<(), Full> {
        self.set_aside(file).await?;
        self.0.push((file, Vec::from_slice(text).map_err(|_| Full)?)).map_err(|_| Full)
    }

    async fn set_aside(&mut self, file: File) -> Result<(), Full> {
        self.0.retain(|(name, _)| *name != file);
        Ok(())
    }
}

/// Its random numbers are 1, 2, 3 and so on.
#[derive(Default)]
pub struct Software(u8);

impl Software {
    fn cipher(slot: Slot) -> Aes256 {
        Aes256::new(&[slot.number(); 32].into())
    }
}

impl Chip for Software {
    async fn random(&mut self, into: &mut [u8]) -> Result<(), ChipFault> {
        for byte in into {
            self.0 = self.0.wrapping_add(1);
            *byte = self.0;
        }
        Ok(())
    }

    async fn encrypt(&mut self, slot: Slot, iv: &[u8; 16], data: &mut [u8]) -> Result<(), ChipFault> {
        let mut before = *iv;
        for block in data.as_chunks_mut::<16>().0 {
            block.iter_mut().zip(before).for_each(|(byte, before)| *byte ^= before);
            Self::cipher(slot).encrypt_block(block.into());
            before = *block;
        }
        Ok(())
    }

    async fn decrypt(&mut self, slot: Slot, iv: &[u8; 16], data: &mut [u8]) -> Result<(), ChipFault> {
        let mut before = *iv;
        for block in data.as_chunks_mut::<16>().0 {
            let closed = *block;
            Self::cipher(slot).decrypt_block(block.into());
            block.iter_mut().zip(before).for_each(|(byte, before)| *byte ^= before);
            before = closed;
        }
        Ok(())
    }

    async fn public_key(&mut self, private: &[u8; 32]) -> Result<[u8; 64], ChipFault> {
        let key = SigningKey::from_slice(private).map_err(|_| ChipFault::Failed)?;
        key.verifying_key().to_sec1_point(false).as_bytes()[1..].try_into().map_err(|_| ChipFault::Failed)
    }

    async fn sign(
        &mut self,
        private: &[u8; 32],
        digest: &[u8; 32],
        number: &[u8; 32],
    ) -> Result<Option<[u8; 64]>, ChipFault> {
        let scalar = |number: &[u8; 32]| NonZeroScalar::try_from(&number[..]).map_err(|_| ChipFault::Failed);
        let signed = sign_prehashed::<p256::NistP256>(&scalar(private)?, &scalar(number)?, digest);
        Ok(signed.ok().map(|(signature, _)| signature.to_bytes().into()))
    }
}
