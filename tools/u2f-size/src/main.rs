// SPDX-License-Identifier: GPL-3.0-only

//! Calls everything that the security key has for the firmware, so that the linker keeps all of it. It is only measured,
//! and never runs. The card and the chip do nothing here, so AES, the random numbers and P-256 are not in the number. When
//! the firmware is a security key, the firmware is what to measure, and this can go.
//!
//! ```sh
//! export RUSTFLAGS="-C link-arg=--entry=_start -C target-cpu=cortex-m4"
//! cargo build --locked --release --manifest-path tools/u2f-size/Cargo.toml --target-dir target/u2f-size \
//!     --target thumbv7em-none-eabihf
//! size -A target/u2f-size/thumbv7em-none-eabihf/release/u2f-size    # .text and .rodata
//! ```

#![no_std]
#![no_main]

use core::future::Future;
use core::hint::black_box;
use core::mem::size_of;
use core::panic::PanicInfo;
use core::pin::pin;
use core::task::{Context, Waker};

use oxiflipper_u2f::{
    Card, Chip, ChipFault, File, Hid, LONGEST, Packet, Received, Reply, Slot, Start, Token,
};

struct Device;

impl Card for Device {
    type Fault = u8;

    async fn read(&mut self, file: File, into: &mut [u8]) -> Result<Option<usize>, u8> {
        black_box((file.path(), into));
        black_box(Ok(Some(1)))
    }

    async fn save(&mut self, file: File, text: &[u8]) -> Result<(), u8> {
        black_box((file.path(), text));
        black_box(Ok(()))
    }

    async fn set_aside(&mut self, file: File) -> Result<(), u8> {
        black_box(file.old_path());
        black_box(Ok(()))
    }
}

impl Chip for Device {
    async fn random(&mut self, into: &mut [u8]) -> Result<(), ChipFault> {
        black_box(into);
        black_box(Ok(()))
    }

    async fn encrypt(&mut self, slot: Slot, iv: &[u8; 16], data: &mut [u8]) -> Result<(), ChipFault> {
        black_box((slot.number(), iv, data));
        black_box(Ok(()))
    }

    async fn decrypt(&mut self, slot: Slot, iv: &[u8; 16], data: &mut [u8]) -> Result<(), ChipFault> {
        black_box((slot.number(), iv, data));
        black_box(Ok(()))
    }

    async fn public_key(&mut self, private: &[u8; 32]) -> Result<[u8; 64], ChipFault> {
        black_box(private);
        black_box(Ok([0; 64]))
    }

    async fn sign(
        &mut self,
        private: &[u8; 32],
        digest: &[u8; 32],
        number: &[u8; 32],
    ) -> Result<Option<[u8; 64]>, ChipFault> {
        black_box((private, digest, number));
        black_box(Ok(Some([0; 64])))
    }
}

/// What has to be there all the time while the device is a key.
#[unsafe(no_mangle)]
static STATE_BYTES: [usize; 2] = [size_of::<Hid>(), size_of::<Token>()];

async fn work(packets: &[Packet]) {
    let (mut card, mut chip) = (Device, Device);
    let mut hid = Hid::new(black_box(1));
    let mut token = None;
    for start in [Start::AsItIs, Start::NewCounter, Start::NewKey] {
        // The key opens before the first packet, so it can borrow the room of the messages.
        let Received::Message(message) = hid.receive(&packets[0], 0) else { continue };
        match Token::open(&mut card, &mut chip, start, black_box(0), message.room).await {
            Ok(opened) => {
                black_box((opened.is_new, opened.certificate));
                token = Some(opened.token);
            }
            Err(trouble) => _ = black_box(trouble),
        }
    }
    let Some(mut token) = token else { return };
    for (packet, now) in packets.iter().zip(0..) {
        black_box((hid.wakes_at(), hid.tick(now)));
        match hid.receive(packet, now) {
            Received::Nothing => {}
            Received::Answer(packets) | Received::Wink(packets) => packets.for_each(|packet| _ = black_box(packet)),
            Received::Message(message) => {
                let answer = token.answer(&mut card, &mut chip, message.room, message.length, now).await;
                black_box(answer.news);
                message.answer(answer.length).for_each(|packet| _ = black_box(packet));
            }
        }
        black_box((token.question(now), token.question_ends(now)));
        token.reply(black_box(Reply::Agree), now);
        token.forget();
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

// SAFETY: this program has no other function with that name, and nothing calls this one.
#[unsafe(no_mangle)]
extern "C" fn _start() -> ! {
    black_box((&STATE_BYTES, LONGEST));
    let packets = [[0; 64]; 4];
    let mut work = pin!(work(black_box(&packets)));
    while work.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending() {}
    loop {}
}
