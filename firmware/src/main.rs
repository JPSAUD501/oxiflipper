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
use embassy_time::Instant;
use oxiflipper_design::{Key, Turn};
use oxiflipper_ui::{Language, Settings, Shell, System};

mod display;
mod keys;

use display::Display;
use keys::{Button, Buttons};

const MINUTE: u32 = 60_000;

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

    let mut buttons = Buttons::new([
        Button::new(Key::Up, Input::new(p.PB10, Pull::Up), Level::Low),
        Button::new(Key::Down, Input::new(p.PC6, Pull::Up), Level::Low),
        Button::new(Key::Left, Input::new(p.PB11, Pull::Up), Level::Low),
        Button::new(Key::Right, Input::new(p.PB12, Pull::Up), Level::Low),
        Button::new(Key::Ok, Input::new(p.PH3, Pull::Down), Level::High),
        Button::new(Key::Back, Input::new(p.PC13, Pull::Up), Level::Low),
    ]);

    let settings = Settings {
        language: Language::English,
        turn: Turn::Landscape,
        sideways: Turn::Landscape,
        sound: None,
        code: None,
        lock_after: Some(MINUTE),
    };
    let mut shell = Shell::new(System::new(), settings);
    shell.start_up(Instant::now().as_millis() as u32);
    loop {
        if let Some(picture) = shell.picture() {
            defmt::unwrap!(display.show(picture));
        }
        buttons.read(&mut shell).await;
    }
}
