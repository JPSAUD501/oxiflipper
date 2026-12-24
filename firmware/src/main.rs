// SPDX-License-Identifier: GPL-3.0-only

#![no_std]
#![no_main]

use defmt_rtt as _;
use panic_probe as _;

use embassy_executor::Spawner;
use embassy_stm32::{
    gpio::{Input, Level, Output, Pull, Speed},
    spi::{self, Spi},
    time::Hertz,
};
use oxiflipper_ui::{Key, Language, System};

mod display;
mod keys;

use display::Display;
use keys::{Button, Keys};

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let p = embassy_stm32::init(embassy_stm32::Config::default());

    // The SD card is on the same bus and must not listen to what goes to the display.
    let _sd_card_select = Output::new(p.PC12, Level::High, Speed::Low);

    let mut config = spi::Config::default();
    config.frequency = Hertz(4_000_000);
    let mut display = defmt::unwrap!(
        Display::start(
            Spi::new_blocking_txonly(p.SPI2, p.PD1, p.PB15, config),
            Output::new(p.PC11, Level::High, Speed::Low),
            Output::new(p.PB1, Level::Low, Speed::Low),
            Output::new(p.PB0, Level::Low, Speed::Low),
        )
        .await
    );

    let mut keys = Keys::new([
        Button::new(Key::Up, Input::new(p.PB10, Pull::Up), Level::Low),
        Button::new(Key::Down, Input::new(p.PC6, Pull::Up), Level::Low),
        Button::new(Key::Left, Input::new(p.PB11, Pull::Up), Level::Low),
        Button::new(Key::Right, Input::new(p.PB12, Pull::Up), Level::Low),
        Button::new(Key::Ok, Input::new(p.PH3, Pull::Down), Level::High),
        Button::new(Key::Back, Input::new(p.PC13, Pull::Up), Level::Low),
    ]);

    let mut system = System::new(Language::English);
    loop {
        defmt::unwrap!(display.show(&system.draw()));
        system.press(keys.next().await);
    }
}
