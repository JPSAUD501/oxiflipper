// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_ui::{
    Both, Choice, options,
    options::{Number, Rgb},
};

use crate::words;

/// For what is the same in every language.
pub(crate) const fn same(words: &'static str) -> Both {
    Both(words, words)
}

/// One of a few, each with its key and what the person reads.
macro_rules! choices {
    ($($(#[$note:meta])* enum $name:ident { $($(#[$about:meta])* $one:ident = $key:literal $words:expr,)+ })+) => {$(
        $(#[$note])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum $name { $($(#[$about])* $one,)+ }

        impl Choice for $name {
            const ALL: &'static [Self] = &[$(Self::$one),+];

            fn key(self) -> &'static str {
                match self { $(Self::$one => $key,)+ }
            }

            fn words(self) -> Both {
                match self { $(Self::$one => $words,)+ }
            }
        }
    )+};
}

choices! {
    /// The pins of one of the two serial ports, the output first.
    enum Port {
        First = "13_14" same("13, 14"),
        Second = "15_16" same("15, 16"),
    }

    /// Bits, parity and stop bits.
    enum Format {
        /// What the program on the computer asks for.
        Computer = "computer" COMPUTER,
        N81 = "8n1" same("8N1"),
        E81 = "8e1" same("8E1"),
        O81 = "8o1" same("8O1"),
        E71 = "7e1" same("7E1"),
        O71 = "7o1" same("7O1"),
        N82 = "8n2" same("8N2"),
    }

    /// Where RTS and DTR go, in this order.
    enum Lines {
        None = "none" words::NONE,
        A7A6 = "2_3" same("2, 3"),
        B2C3 = "6_7" same("6, 7"),
        C0C1 = "16_15" same("16, 15"),
    }

    /// The pin that tells a transceiver of RS-485 when to send.
    enum Direction {
        None = "none" words::NONE,
        A4 = "4" same("4"),
    }

    enum Level {
        Low = "low" words::LOW,
        High = "high" words::HIGH,
    }

    enum Usb {
        /// It takes the place of the command line.
        One = "one" Both("Only one", "Só uma"),
        /// It comes beside the command line.
        Two = "two" Both("Two", "Duas"),
    }

    enum Bits {
        Eight = "8" same("8"),
        Six = "6" same("6"),
        Seven = "7" same("7"),
        Nine = "9" same("9"),
    }

    enum Parity {
        None = "none" Both("None", "Nenhuma"),
        Even = "even" Both("Even", "Par"),
        Odd = "odd" Both("Odd", "Ímpar"),
    }

    enum StopBits {
        One = "1" same("1"),
        Half = "0.5" same("0.5"),
        OneAndHalf = "1.5" same("1.5"),
        Two = "2" same("2"),
    }

    /// Where a module is looked for.
    enum Listen {
        First = "13_14" same("13, 14"),
        Second = "15_16" same("15, 16"),
        Off = "off" Both("Off", "Desligado"),
    }

    /// The pin that selects a radio on the bus.
    enum Select {
        A4 = "4" same("4"),
        C3 = "7" same("7"),
    }

    /// The pin that was controlled last, by its number.
    enum Last {
        A7 = "2" same("2"),
        A6 = "3" same("3"),
        A4 = "4" same("4"),
        B3 = "5" same("5"),
        B2 = "6" same("6"),
        C3 = "7" same("7"),
        C1 = "15" same("15"),
        C0 = "16" same("16"),
        All = "all" Both("All", "Todos"),
    }

    /// The colors that the module for a TV draws with. Their values were read in Momentum, but for the last white: its
    /// own is a pink, from the table of the light of the display.
    enum TvColor {
        Own = "own" Both("Its own", "Do módulo"),
        Rainbow = "rainbow" Both("Rainbow", "Arco-íris"),
        Backlight = "backlight" Both("Backlight", "Como a luz"),
        Black = "black" Both("Black", "Preto"),
        Orange = "orange" Both("Orange", "Laranja"),
        Red = "red" Both("Red", "Vermelho"),
        Maroon = "maroon" Both("Maroon", "Vinho"),
        Yellow = "yellow" Both("Yellow", "Amarelo"),
        Olive = "olive" Both("Olive", "Oliva"),
        Lime = "lime" Both("Lime", "Lima"),
        Green = "green" Both("Green", "Verde"),
        Aqua = "aqua" Both("Aqua", "Água"),
        Cyan = "cyan" Both("Cyan", "Ciano"),
        Azure = "azure" Both("Azure", "Celeste"),
        Teal = "teal" Both("Teal", "Petróleo"),
        Blue = "blue" Both("Blue", "Azul"),
        Navy = "navy" Both("Navy", "Marinho"),
        Purple = "purple" Both("Purple", "Roxo"),
        Fuchsia = "fuchsia" Both("Fuchsia", "Fúcsia"),
        Pink = "pink" Both("Pink", "Rosa"),
        Brown = "brown" Both("Brown", "Marrom"),
        White = "white" Both("White", "Branco"),
        /// The one that the person typed.
        Typed = "typed" Both("Typed", "Digitada"),
    }
}

pub(crate) const COMPUTER: Both = Both("Computer", "PC");

impl TvColor {
    /// There is none for what is no color of its own.
    pub const fn color(self) -> Option<Rgb> {
        let color: u32 = match self {
            Self::Own | Self::Rainbow | Self::Backlight | Self::Typed => return None,
            Self::Black => 0x00_00_00,
            Self::Orange => 0xFF_82_00,
            Self::Red => 0xFF_00_00,
            Self::Maroon => 0x80_00_00,
            Self::Yellow => 0xFF_FF_00,
            Self::Olive => 0x80_80_00,
            Self::Lime => 0x00_FF_00,
            Self::Green => 0x00_80_00,
            Self::Aqua => 0x00_FF_7F,
            Self::Cyan => 0x00_D2_D2,
            Self::Azure => 0x00_7F_FF,
            Self::Teal => 0x00_80_80,
            Self::Blue => 0x00_00_FF,
            Self::Navy => 0x00_00_80,
            Self::Purple => 0x80_00_80,
            Self::Fuchsia => 0xFF_00_FF,
            Self::Pink => 0xAD_1F_AD,
            Self::Brown => 0xA5_2A_2A,
            Self::White => 0xFF_FF_FF,
        };
        let [_, red, green, blue] = color.to_be_bytes();
        Some(Rgb([red, green, blue]))
    }
}

/// In baud, as far as the port goes.
pub type Speed = Number<100, 4_000_000>;

/// Those that a person picks without typing.
pub(crate) const SPEEDS: [i32; 12] =
    [1200, 2400, 4800, 9600, 19_200, 28_800, 38_400, 57_600, 115_200, 230_400, 460_800, 921_600];

/// The choice so many places further, as Left and Right go. It goes round.
pub(crate) fn turned<C: Choice>(now: C, by: isize) -> C {
    let at = C::ALL.iter().position(|one| *one == now).unwrap_or(0);
    C::ALL.get(around(at, by, C::ALL.len())).copied().unwrap_or(now)
}

pub(crate) const fn around(at: usize, by: isize, count: usize) -> usize {
    (at as isize + by).rem_euclid(count as isize) as usize
}

options! {
    pub struct Options {
        pub pin: Last = Last::A7 => words::CONTROL,
        pub serial_follows: bool = true => Both("Speed of the computer", "Velocidade do computador"),
        pub serial_speed: Speed = Speed::near(115_200) => words::SPEED,
        pub serial_format: Format = Format::Computer => Both("Format", "Formato"),
        pub serial_pins: Port = Port::First => words::PINS,
        pub serial_lines: Lines = Lines::None => same("RTS, DTR"),
        /// Momentum always has them like this.
        pub serial_inverts: bool = true => Both("Inverted", "Invertido"),
        pub serial_rs485: Direction = Direction::None => Both("RS-485 pin", "Pino RS-485"),
        pub serial_sends_at: Level = Level::Low => Both("Sends at", "Envia em"),
        pub serial_usb: Usb = Usb::One => Both("USB port", "Porta USB"),
        pub serial_light: bool = true => Both("Keep light", "Luz acesa"),
        pub monitor_speed: Speed = Speed::near(230_400) => words::SPEED,
        pub monitor_bits: Bits = Bits::Eight => Both("Data bits", "Bits"),
        pub monitor_parity: Parity = Parity::None => words::PARITY,
        pub monitor_stop: StopBits = StopBits::One => Both("Stop bits", "Parada"),
        pub monitor_pins: Port = Port::First => words::PINS,
        pub monitor_codes: bool = false => Both("Codes", "Códigos"),
        pub modules_listen: Listen = Listen::First => Both("Listen on", "Ouvir em"),
        pub modules_wifi: Port = Port::First => Both("Wi-Fi board", "Placa Wi-Fi"),
        pub modules_nrf24: Select = Select::A4 => Both("nRF24 radio", "Rádio nRF24"),
        pub tv_drawing: TvColor = TvColor::Own => Both("Drawing", "Desenho"),
        /// It counts while the color of the drawing is the typed one.
        pub tv_drawing_color: Rgb = Rgb([0xFF, 0x82, 0]) => Both("Drawing hex", "Desenho hex"),
        pub tv_background: TvColor = TvColor::Own => Both("Background", "Fundo"),
        pub tv_background_color: Rgb = Rgb([0, 0, 0]) => Both("Backgr. hex", "Fundo hex"),
    }
}
