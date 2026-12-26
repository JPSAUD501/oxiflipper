// SPDX-License-Identifier: GPL-3.0-only

//! The lines of trains in Japan, from Metroflip's `suica_assets.h`. They take about 3 KB, and can live on the card.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Railway {
    /// Its number on a card. Lines that share one also share the numbers of their stations, and only the
    /// [station](crate::lists::StationOfJapan) says which of them it is.
    pub code: u8,
    pub name: &'static str,
    /// The letters in front of the numbers of its stations.
    pub letters: &'static str,
    pub company: Company,
    pub stations: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Company {
    JrEast,
    Mobile,
    JrCentral,
    JrWest,
    Twr,
    Yurikamome,
    Tokyu,
    Keikyu,
    TokyoMetro,
    Toei,
    TokyoMonorail,
    OsakaMetro,
}

impl Company {
    pub const fn name(self) -> &'static str {
        match self {
            Self::JrEast => "JR East",
            Self::Mobile => "Mobile Suica",
            Self::JrCentral => "JR Central",
            Self::JrWest => "JR West",
            Self::Twr => "TWR",
            Self::Yurikamome => "Yurikamome",
            Self::Tokyu => "Tokyu",
            Self::Keikyu => "Keikyu",
            Self::TokyoMetro => "Tokyo Metro",
            Self::Toei => "Toei",
            Self::TokyoMonorail => "Tokyo Monorail",
            Self::OsakaMetro => "Osaka Metro",
        }
    }
}

impl Railway {
    /// All that share a number, for a station that is not on the list.
    pub fn with_code(code: u8) -> impl Iterator<Item = &'static Self> {
        RAILWAYS.iter().filter(move |railway| railway.code == code)
    }

    /// By the number of the line, and by its name in the list of the stations.
    pub fn find(code: u8, name: &str) -> Option<&'static Self> {
        RAILWAYS.iter().find(|railway| railway.code == code && railway.name == name)
    }
}

const fn railway(code: u8, name: &'static str, letters: &'static str, company: Company, stations: u8) -> Railway {
    Railway { code, name, letters, company, stations }
}

static RAILWAYS: [Railway; 86] = [
    railway(0x01, "Keihin Tohoku", "JK", Company::JrEast, 14),
    railway(0x01, "East Tokaido", "JT", Company::JrEast, 21),
    railway(0x02, "Keihin Tohoku", "JK", Company::JrEast, 22),
    railway(0x02, "Utsunomiya", "JU", Company::JrEast, 33),
    railway(0x02, "Mobile Suica", "", Company::Mobile, 1),
    railway(0x03, "Chuo Rapid", "JC", Company::JrEast, 32),
    railway(0x03, "Chuo Main", "CO", Company::JrEast, 29),
    railway(0x03, "Chuo-Sobu", "JB", Company::JrEast, 18),
    railway(0x05, "Joban", "JJ", Company::JrEast, 71),
    railway(0x05, "Joban Local", "JL", Company::JrEast, 14),
    railway(0x1D, "Negishi", "JK", Company::JrEast, 10),
    railway(0x25, "Yamanote", "JY", Company::JrEast, 16),
    railway(0x01, "Central Tokaido", "CA", Company::JrCentral, 83),
    railway(0x03, "Central Chuo", "CF", Company::JrCentral, 37),
    railway(0x3D, "Gotemba", "CB", Company::JrCentral, 18),
    railway(0x3E, "Minobu", "CC", Company::JrCentral, 12),
    railway(0x43, "Taketoyo", "CD", Company::JrCentral, 10),
    railway(0x44, "Takayama", "CG", Company::JrCentral, 23),
    railway(0x58, "Taita", "CI", Company::JrCentral, 8),
    railway(0x5F, "Kansai Main", "CJ", Company::JrCentral, 17),
    railway(0x01, "Biwako", "A", Company::JrWest, 20),
    railway(0x01, "Kyoto", "A", Company::JrWest, 17),
    railway(0x01, "Kobe", "A", Company::JrWest, 16),
    railway(0x09, "Hokuriku Main", "A", Company::JrWest, 11),
    railway(0x0A, "Kobe", "A", Company::JrWest, 22),
    railway(0x0A, "San'yo Main", "A", Company::JrWest, 7),
    railway(0x0A, "San'yo MI-OY", "S", Company::JrWest, 11),
    railway(0x0A, "San'yo OY-FY", "W", Company::JrWest, 13),
    railway(0x0A, "San'yo FY-MH", "X", Company::JrWest, 6),
    railway(0x0A, "San'yo IZ-HS", "G", Company::JrWest, 17),
    railway(0x0A, "San'yo HS-IK", "R", Company::JrWest, 14),
    railway(0x0B, "Sagano", "E", Company::JrWest, 16),
    railway(0x0C, "Osaka Loop", "O", Company::JrWest, 11),
    railway(0x1F, "Seto-Ohashi", "M", Company::JrWest, 7),
    railway(0x20, "Kibi Momotaro", "U", Company::JrWest, 9),
    railway(0x23, "JR Tozai", "H", Company::JrWest, 8),
    railway(0x23, "Hakubi", "V", Company::JrWest, 13),
    railway(0x24, "Geibi", "P", Company::JrWest, 9),
    railway(0x26, "Kure", "Y", Company::JrWest, 27),
    railway(0x2D, "Kabe", "B", Company::JrWest, 13),
    railway(0x35, "Seto-Ohashi", "M", Company::JrWest, 4),
    railway(0x5B, "Osaka Loop", "O", Company::JrWest, 8),
    railway(0x5C, "Sakurajima", "P", Company::JrWest, 4),
    railway(0x5F, "Yamatoji", "Q", Company::JrWest, 22),
    railway(0x60, "Kyoto", "D", Company::JrWest, 22),
    railway(0x63, "Hanwa", "R", Company::JrWest, 34),
    railway(0x6A, "Osaka Higashi", "F", Company::JrWest, 5),
    railway(0x6D, "Kosai", "B", Company::JrWest, 19),
    railway(0x70, "Kansai Airport", "S", Company::JrWest, 2),
    railway(0x73, "Ako", "N", Company::JrWest, 12),
    railway(0x82, "Rinkai", "R", Company::Twr, 8),
    railway(0x82, "Yurikamome", "U", Company::Yurikamome, 16),
    railway(0xCE, "Toyoko", "TY", Company::Tokyu, 23),
    railway(0xCF, "Tamagawa", "TM", Company::Tokyu, 7),
    railway(0xCF, "Meguro", "MG", Company::Tokyu, 8),
    railway(0xD0, "Oimachi", "OM", Company::Tokyu, 15),
    railway(0xD0, "Den-en-toshi", "DT", Company::Tokyu, 20),
    railway(0xD1, "Ikegami", "IK", Company::Tokyu, 15),
    railway(0xD2, "Den-en-toshi", "DT", Company::Tokyu, 7),
    railway(0xD3, "Setagaya", "SG", Company::Tokyu, 10),
    railway(0xD5, "Keikyu Main", "KK", Company::Keikyu, 50),
    railway(0xD6, "Keikyu Airport", "KK", Company::Keikyu, 6),
    railway(0xE3, "Ginza", "G", Company::TokyoMetro, 19),
    railway(0xE3, "Chiyoda", "C", Company::TokyoMetro, 20),
    railway(0xE3, "Yurakucho", "Y", Company::TokyoMetro, 24),
    railway(0xE4, "Hibiya", "H", Company::TokyoMetro, 21),
    railway(0xE4, "Tozai", "T", Company::TokyoMetro, 23),
    railway(0xE5, "Marunouchi", "M", Company::TokyoMetro, 25),
    railway(0xE5, "M Honancho", "Mb", Company::TokyoMetro, 4),
    railway(0xE6, "Hanzomon", "Z", Company::TokyoMetro, 14),
    railway(0xE7, "Namboku", "N", Company::TokyoMetro, 19),
    railway(0xEF, "Asakusa", "A", Company::Toei, 20),
    railway(0xF0, "Mita", "I", Company::Toei, 27),
    railway(0xF1, "Shinjuku", "S", Company::Toei, 21),
    railway(0xF2, "Oedo", "E", Company::Toei, 26),
    railway(0xF3, "Oedo", "E", Company::Toei, 14),
    railway(0xFA, "Tokyo Monorail", "MO", Company::TokyoMonorail, 11),
    railway(0x81, "#1 Midosuji", "M", Company::OsakaMetro, 20),
    railway(0x82, "#2 Tanimachi", "T", Company::OsakaMetro, 26),
    railway(0x83, "#3 Yotsubashi", "Y", Company::OsakaMetro, 11),
    railway(0x84, "#4 Chuo", "C", Company::OsakaMetro, 14),
    railway(0x85, "#5 Sennichimae", "S", Company::OsakaMetro, 14),
    railway(0x86, "#6 Sakaisuji", "K", Company::OsakaMetro, 10),
    railway(0x87, "#7 Nagahori T-R", "N", Company::OsakaMetro, 17),
    railway(0x88, "#8 Imazatosuji", "I", Company::OsakaMetro, 11),
    railway(0x8C, "Nanko PortTown", "P", Company::OsakaMetro, 10),
];
