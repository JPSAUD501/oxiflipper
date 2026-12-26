// SPDX-License-Identifier: GPL-3.0-only

use crate::CHIPS;

/// A model of memory chip.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Chip {
    pub vendor: Vendor,
    /// What is printed on it. One that ends in `1.8V` does not stand the 3.3 V of the Flipper.
    pub name: &'static str,
    pub id: Id,
    /// In bytes.
    pub size: u32,
    pub writes: Writes,
}

/// The three bytes with which a chip says what it is: who made it, the type, and the capacity.
///
/// Many models share one, and a chip that is not there has one of all zeros or all ones.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Id(pub [u8; 3]);

/// How a chip takes what is written to it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Writes {
    /// Pages of so many bytes.
    Pages(u16),
    /// One byte after the other, while the chip counts the address. It is the way of the oldest chips of SST.
    Bytes,
    /// Two bytes at a time, in the same way.
    Words,
    /// Pages with 8 or 16 more bytes than a power of two, with commands of their own. Each is erased as it is written.
    DataFlash(u16),
}

macro_rules! vendors {
    ($($vendor:ident $name:literal,)*) => {
        /// Who sells it.
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
        pub enum Vendor {
            $($vendor,)*
        }

        impl Vendor {
            pub const ALL: &[Self] = &[$(Self::$vendor,)*];

            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$vendor => $name,)*
                }
            }
        }
    };
}

vendors! {
    Adesto "Adesto",
    Amic "AMIC",
    Boya "Boya",
    Eon "EON",
    PFlash "PFlash",
    Terra "Terra",
    Generalplus "Generalplus",
    Deutron "Deutron",
    Efst "EFST",
    ExcelSemi "Excel Semi.",
    Fidelix "Fidelix",
    GigaDevice "GigaDevice",
    Ice "ICE",
    Intel "Intel",
    Khic "KHIC",
    Macronix "Macronix",
    Micron "Micron",
    Mshine "Mshine",
    Nantronics "Nantronics",
    Nexflash "Nexflash",
    Numonyx "Numonyx",
    Pct "PCT",
    Spansion "Spansion",
    Sst "SST",
    St "ST",
    Winbond "Winbond",
    Zempro "Zempro",
    Zbit "Zbit",
    BergMicro "Berg Micro.",
    Atmel "Atmel",
    Ace "ACE",
    Ato "ATO",
    Douqi "Douqi",
    Fremont "Fremont",
    Fudan "Fudan",
    Genitop "Genitop",
    Paragon "Paragon",
    Xtx "XTX",
    Xmc "XMC",
}

/// Every model with this id, those of a vendor together. There are up to 13 of them, and only the print on the chip says
/// which it is. That matters where they differ in size or in how they are written.
pub fn find(id: Id) -> impl Iterator<Item = &'static Chip> + Clone {
    CHIPS.iter().filter(move |chip| chip.id == id)
}

impl Id {
    /// Whether nobody answered.
    pub const fn is_nobody(self) -> bool {
        matches!(self.0[0], 0x00 | 0xFF)
    }
}

/// How a chip of more than 16 MiB takes addresses of four bytes. It forgets it when its power goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Reach {
    /// The three bytes that all chips begin with are enough.
    Three,
    /// With commands to go in and out.
    Command,
    /// The same, but it has to be allowed to write before.
    Allowed,
    /// With a bit of its bank register.
    Bank,
}

impl Chip {
    /// As Linux does it for each of these vendors, in `drivers/mtd/spi-nor`.
    pub(crate) const fn reach(&self) -> Reach {
        match self.vendor {
            _ if self.size <= 1 << 24 => Reach::Three,
            Vendor::Micron => Reach::Allowed,
            Vendor::Spansion => Reach::Bank,
            _ => Reach::Command,
        }
    }
}
