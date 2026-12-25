// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_u2f::{Card, Chip, ChipFault, File, Hid, Message, Packets, REPORT_MAP, Slot, Start, Token};

use crate::{future, wait};

pub fn call() {
    keep![Hid::new, Hid::wakes_at, Hid::tick, Hid::receive, answer_with, Packets::next];
    keep![open, Token::question, Token::question_ends, Token::reply, Token::forget, answer];
    keep![File::path, File::old_path, Slot::number];
    core::hint::black_box(&REPORT_MAP);
}

fn answer_with(message: Message<'_>, length: usize) {
    crate::iterator(message.answer(length));
}

fn open(card: &mut Device, chip: &mut Device, start: Start, date: u32, room: &mut [u8]) {
    future(Token::open(card, chip, start, date, room));
}

fn answer(token: &mut Token, card: &mut Device, chip: &mut Device, room: &mut [u8], length: usize, now: u64) {
    future(token.answer(card, chip, room, length, now));
}

/// AES, the random numbers and P-256 are peripherals, and what drives them is in the firmware.
struct Device;

impl Card for Device {
    type Fault = u8;

    async fn read(&mut self, file: File, into: &mut [u8]) -> Result<Option<usize>, u8> {
        wait((file, into)).await;
        wait(Ok(Some(1))).await
    }

    async fn save(&mut self, file: File, text: &[u8]) -> Result<(), u8> {
        wait((file, text)).await;
        wait(Ok(())).await
    }

    async fn set_aside(&mut self, file: File) -> Result<(), u8> {
        wait(file).await;
        wait(Ok(())).await
    }
}

impl Chip for Device {
    async fn random(&mut self, into: &mut [u8]) -> Result<(), ChipFault> {
        wait(into).await;
        wait(Ok(())).await
    }

    async fn encrypt(&mut self, slot: Slot, iv: &[u8; 16], data: &mut [u8]) -> Result<(), ChipFault> {
        wait((slot, iv, data)).await;
        wait(Ok(())).await
    }

    async fn decrypt(&mut self, slot: Slot, iv: &[u8; 16], data: &mut [u8]) -> Result<(), ChipFault> {
        wait((slot, iv, data)).await;
        wait(Ok(())).await
    }

    async fn public_key(&mut self, private: &[u8; 32]) -> Result<[u8; 64], ChipFault> {
        wait(private).await;
        wait(Ok([0; 64])).await
    }

    async fn sign(
        &mut self,
        private: &[u8; 32],
        digest: &[u8; 32],
        number: &[u8; 32],
    ) -> Result<Option<[u8; 64]>, ChipFault> {
        wait((private, digest, number)).await;
        wait(Ok(Some([0; 64]))).await
    }
}
