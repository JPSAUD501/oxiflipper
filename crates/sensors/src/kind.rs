// SPDX-License-Identifier: GPL-3.0-only

use core::ops::RangeInclusive;

/// How a sensor is connected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bus {
    /// The one wire of the DHT, which is not the 1-Wire of Dallas. Each sensor has a pin of its own.
    SingleWire,
    /// The bus of Dallas. Many sensors share a pin, and each has its own address.
    OneWire,
    /// Two pins that never change, and an address that the chip has or lets a person choose with a bridge.
    I2c,
    /// Three pins that never change, and one that chooses the chip.
    Spi,
}

/// What a sensor measures besides the temperature, which each of them does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Quantities {
    pub humidity: bool,
    pub pressure: bool,
    pub co2: bool,
}

/// A kind of sensor, in the order in which Unitemp lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Dht11,
    Dht12,
    Dht20,
    Dht21,
    Dht22,
    Dallas,
    Am2320,
    Am2320I2c,
    Htu21,
    Aht10,
    Sht30,
    Gxht30,
    Lm75,
    Hdc1080,
    Bmp180,
    Bmp280,
    Bme280,
    Bme680,
    Max31855,
    Max6675,
    Scd30,
    Scd40,
}

impl Kind {
    pub const ALL: [Self; 22] = [
        Self::Dht11,
        Self::Dht12,
        Self::Dht20,
        Self::Dht21,
        Self::Dht22,
        Self::Dallas,
        Self::Am2320,
        Self::Am2320I2c,
        Self::Htu21,
        Self::Aht10,
        Self::Sht30,
        Self::Gxht30,
        Self::Lm75,
        Self::Hdc1080,
        Self::Bmp180,
        Self::Bmp280,
        Self::Bme280,
        Self::Bme680,
        Self::Max31855,
        Self::Max6675,
        Self::Scd30,
        Self::Scd40,
    ];

    /// Its name in the file, and the beginning of the name that a new one gets.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Dht11 => "DHT11",
            Self::Dht12 => "DHT12",
            Self::Dht20 => "DHT20",
            Self::Dht21 => "DHT21",
            Self::Dht22 => "DHT22",
            Self::Dallas => "Dallas",
            Self::Am2320 => "AM2320",
            Self::Am2320I2c => "AM2320_I2C",
            Self::Htu21 => "HTU21x",
            Self::Aht10 => "AHT10",
            Self::Sht30 => "SHT30",
            Self::Gxht30 => "GXHT30",
            Self::Lm75 => "LM75",
            Self::Hdc1080 => "HDC1080",
            Self::Bmp180 => "BMP180",
            Self::Bmp280 => "BMP280",
            Self::Bme280 => "BME280",
            Self::Bme680 => "BME680",
            Self::Max31855 => "MAX31855",
            Self::Max6675 => "MAX6675",
            Self::Scd30 => "SCD30",
            Self::Scd40 => "SCD40",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.key() == key)
    }

    /// What is printed on the chips that are read in this way.
    pub const fn models(self) -> &'static [&'static str] {
        match self {
            Self::Dht11 => &["DHT11"],
            Self::Dht12 => &["DHT12"],
            Self::Dht20 => &["DHT20", "AM2108", "AHT20"],
            Self::Dht21 => &["DHT21", "AM2301"],
            Self::Dht22 => &["DHT22", "AM2302"],
            Self::Dallas => &["DS18B20", "DS18S20", "DS1822"],
            Self::Am2320 | Self::Am2320I2c => &["AM2320"],
            Self::Htu21 => &["HTU21", "SI70xx", "SHT2x"],
            Self::Aht10 => &["AHT10"],
            Self::Sht30 => &["SHT30", "SHT31", "SHT35"],
            Self::Gxht30 => &["GXHT30", "GXHT31", "GXHT35"],
            Self::Lm75 => &["LM75"],
            Self::Hdc1080 => &["HDC1080"],
            Self::Bmp180 => &["BMP180"],
            Self::Bmp280 => &["BMP280"],
            Self::Bme280 => &["BME280"],
            Self::Bme680 => &["BME680"],
            Self::Max31855 => &["MAX31855"],
            Self::Max6675 => &["MAX6675"],
            Self::Scd30 => &["SCD30"],
            Self::Scd40 => &["SCD40"],
        }
    }

    pub const fn bus(self) -> Bus {
        match self {
            Self::Dht11 | Self::Dht12 | Self::Dht21 | Self::Dht22 | Self::Am2320 => Bus::SingleWire,
            Self::Dallas => Bus::OneWire,
            Self::Max31855 | Self::Max6675 => Bus::Spi,
            Self::Dht20
            | Self::Am2320I2c
            | Self::Htu21
            | Self::Aht10
            | Self::Sht30
            | Self::Gxht30
            | Self::Lm75
            | Self::Hdc1080
            | Self::Bmp180
            | Self::Bmp280
            | Self::Bme280
            | Self::Bme680
            | Self::Scd30
            | Self::Scd40 => Bus::I2c,
        }
    }

    pub const fn measures(self) -> Quantities {
        const NOTHING: Quantities = Quantities { humidity: false, pressure: false, co2: false };
        match self {
            Self::Dallas | Self::Lm75 | Self::Max31855 | Self::Max6675 => NOTHING,
            Self::Bmp180 | Self::Bmp280 => Quantities { pressure: true, ..NOTHING },
            Self::Bme280 | Self::Bme680 => Quantities { humidity: true, pressure: true, ..NOTHING },
            Self::Scd30 | Self::Scd40 => Quantities { humidity: true, co2: true, ..NOTHING },
            Self::Dht11
            | Self::Dht12
            | Self::Dht20
            | Self::Dht21
            | Self::Dht22
            | Self::Am2320
            | Self::Am2320I2c
            | Self::Htu21
            | Self::Aht10
            | Self::Sht30
            | Self::Gxht30
            | Self::Hdc1080 => Quantities { humidity: true, ..NOTHING },
        }
    }

    /// How long to leave it alone from the start of one measurement to the next. A sensor that is asked all the time gets
    /// warm, and a DHT does not answer then.
    pub const fn interval_ms(self) -> u32 {
        match self {
            Self::Htu21 | Self::Hdc1080 => 250,
            Self::Lm75 | Self::Bmp280 | Self::Bme280 | Self::Bme680 | Self::Max31855 | Self::Max6675 => 500,
            Self::Dht20 | Self::Dht21 | Self::Dallas | Self::Aht10 | Self::Sht30 | Self::Gxht30 | Self::Bmp180 => 1_000,
            Self::Dht11 | Self::Dht12 | Self::Dht22 | Self::Am2320 | Self::Am2320I2c | Self::Scd30 => 2_000,
            Self::Scd40 => 5_000,
        }
    }

    /// The addresses on I2C that it can have, in 7 bits. None on another bus.
    pub const fn addresses(self) -> Option<RangeInclusive<u8>> {
        let addresses = match self {
            Self::Dht20 => 0x38..=0x38,
            Self::Aht10 => 0x38..=0x39,
            Self::Htu21 => 0x40..=0x41,
            Self::Hdc1080 => 0x40..=0x40,
            Self::Sht30 | Self::Gxht30 => 0x44..=0x45,
            Self::Lm75 => 0x48..=0x4F,
            Self::Am2320I2c => 0x5C..=0x5C,
            Self::Scd30 => 0x61..=0x61,
            Self::Scd40 => 0x62..=0x62,
            Self::Bmp180 => 0x77..=0x77,
            Self::Bmp280 | Self::Bme280 | Self::Bme680 => 0x76..=0x77,
            Self::Dht11
            | Self::Dht12
            | Self::Dht21
            | Self::Dht22
            | Self::Am2320
            | Self::Dallas
            | Self::Max31855
            | Self::Max6675 => return None,
        };
        Some(addresses)
    }
}
