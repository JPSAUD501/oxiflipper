// SPDX-License-Identifier: GPL-3.0-only

//! What each sound is made of. The heights of the three waves come from what was measured in men: Klatt, "Software for a
//! cascade/parallel formant synthesizer" (1980), and Peterson and Barney, "Control methods used in a study of the
//! vowels" (1952). The loudness and the noise are ours, set by ear and by a speech recognizer.

/// The name of a sound is the one the rules write, in the manner of the ARPABET.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sound {
    Pause,
    Iy,
    Ih,
    Eh,
    Ae,
    Aa,
    Ao,
    Ah,
    Ax,
    Uh,
    Uw,
    /// The UW that follows a sound made with the tip of the tongue.
    Ux,
    Er,
    /// The closed E and the closed O of Portuguese.
    Ec,
    Oc,
    Ey,
    Ay,
    Oy,
    Aw,
    Ow,
    /// What is left of R, L, W and Y after a vowel.
    Rx,
    Lx,
    Wx,
    Yx,
    R,
    L,
    W,
    Wh,
    Y,
    M,
    N,
    Ng,
    /// The nose that a nasal vowel of Portuguese closes with.
    Nv,
    Z,
    Zh,
    V,
    Dh,
    S,
    Sh,
    F,
    Th,
    Hh,
    B,
    D,
    G,
    /// G and K before a vowel made at the back of the mouth.
    Gx,
    P,
    T,
    K,
    Kx,
    Ch,
    J,
    /// The T and the D that only touch, as in "water" and "caro".
    Dx,
    /// The throat closes.
    Q,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Pause,
    Vowel,
    /// A vowel that moves from one place to another.
    Diphthong,
    Ending,
    Liquid,
    Glide,
    Nasal,
    /// Z, ZH, V and DH: the voice, with noise at the end of each pulse.
    Buzz,
    /// S, SH, F and TH.
    Hiss,
    Breath,
    /// B, D and G: closed for as long as the sound lasts, but for the frames at the end where it opens.
    SoftStop,
    HardStop,
    /// CH and J: closed, and then a noise.
    Burst,
    Flap,
    Glottal,
}

/// A colour of noise: where its middle is, in hertz, how wide it is, and how loud, up to 15.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Noise {
    pub hertz: u16,
    pub width: u16,
    pub loud: u8,
}

pub(crate) struct Row {
    pub name: &'static str,
    pub sound: Sound,
    pub kind: Kind,
    /// Frames when the sound has no stress, and when it has.
    pub plain: u8,
    pub strong: u8,
    /// The three waves at the start and at the end, in hertz.
    pub from: [u16; 3],
    pub to: [u16; 3],
    /// How loud each wave is, up to 15.
    pub loud: [u8; 3],
    pub noise: Noise,
}

const NONE: Noise = Noise { hertz: 1000, width: 1000, loud: 0 };

const fn noise(hertz: u16, width: u16, loud: u8) -> Noise {
    Noise { hertz, width, loud }
}

/// A sound that stays where it is.
#[allow(clippy::too_many_arguments)]
const fn still(
    name: &'static str,
    sound: Sound,
    kind: Kind,
    plain: u8,
    strong: u8,
    hertz: [u16; 3],
    loud: [u8; 3],
    noise: Noise,
) -> Row {
    Row { name, sound, kind, plain, strong, from: hertz, to: hertz, loud, noise }
}

const fn moving(
    name: &'static str,
    sound: Sound,
    plain: u8,
    strong: u8,
    from: [u16; 3],
    to: [u16; 3],
    loud: [u8; 3],
) -> Row {
    Row { name, sound, kind: Kind::Diphthong, plain, strong, from, to, loud, noise: NONE }
}

use Kind::{Breath, Burst, Buzz, Ending, Flap, Glide, Glottal, HardStop, Hiss, Liquid, Nasal, SoftStop, Vowel};

/// In the order of [`Sound`].
static ROWS: [Row; 54] = [
    still("", Sound::Pause, Kind::Pause, 18, 18, [500, 1500, 2500], [0, 0, 0], NONE),
    still("IY", Sound::Iy, Vowel, 8, 11, [280, 2250, 2960], [12, 8, 5], NONE),
    still("IH", Sound::Ih, Vowel, 5, 8, [400, 1900, 2560], [13, 9, 5], NONE),
    still("EH", Sound::Eh, Vowel, 6, 9, [550, 1770, 2490], [14, 9, 5], NONE),
    still("AE", Sound::Ae, Vowel, 8, 13, [660, 1700, 2430], [14, 9, 5], NONE),
    still("AA", Sound::Aa, Vowel, 9, 13, [730, 1150, 2500], [15, 10, 3], NONE),
    still("AO", Sound::Ao, Vowel, 9, 13, [580, 900, 2480], [15, 9, 2], NONE),
    still("AH", Sound::Ah, Vowel, 6, 9, [630, 1200, 2480], [15, 9, 3], NONE),
    still("AX", Sound::Ax, Vowel, 5, 6, [500, 1350, 2450], [12, 8, 3], NONE),
    still("UH", Sound::Uh, Vowel, 6, 9, [440, 1060, 2300], [14, 8, 2], NONE),
    still("UW", Sound::Uw, Vowel, 8, 11, [310, 880, 2240], [13, 6, 1], NONE),
    still("UX", Sound::Ux, Vowel, 8, 11, [310, 1350, 2240], [13, 6, 2], NONE),
    still("ER", Sound::Er, Vowel, 9, 13, [480, 1300, 1650], [14, 9, 7], NONE),
    still("EC", Sound::Ec, Vowel, 7, 11, [380, 2050, 2650], [13, 9, 5], NONE),
    still("OC", Sound::Oc, Vowel, 8, 12, [400, 800, 2400], [14, 8, 2], NONE),
    moving("EY", Sound::Ey, 11, 15, [480, 1820, 2560], [310, 2200, 2800], [13, 9, 5]),
    moving("AY", Sound::Ay, 12, 17, [700, 1200, 2530], [380, 2000, 2560], [15, 9, 4]),
    moving("OY", Sound::Oy, 13, 18, [540, 900, 2400], [350, 1950, 2500], [15, 8, 3]),
    moving("AW", Sound::Aw, 12, 17, [700, 1250, 2530], [380, 880, 2300], [15, 9, 3]),
    moving("OW", Sound::Ow, 11, 15, [530, 1000, 2350], [370, 840, 2300], [14, 8, 2]),
    still("RX", Sound::Rx, Ending, 6, 7, [450, 1250, 1600], [13, 8, 6], NONE),
    still("LX", Sound::Lx, Ending, 6, 7, [440, 850, 2600], [13, 6, 2], NONE),
    still("WX", Sound::Wx, Ending, 6, 7, [330, 800, 2250], [12, 5, 1], NONE),
    still("YX", Sound::Yx, Ending, 6, 7, [290, 2150, 2850], [11, 7, 4], NONE),
    still("R", Sound::R, Liquid, 6, 8, [320, 1080, 1420], [11, 7, 6], NONE),
    still("L", Sound::L, Liquid, 6, 8, [330, 1050, 2800], [11, 5, 3], NONE),
    still("W", Sound::W, Glide, 6, 8, [290, 640, 2150], [11, 5, 1], NONE),
    still("WH", Sound::Wh, Glide, 6, 8, [290, 640, 2150], [10, 5, 1], noise(1000, 900, 2)),
    still("Y", Sound::Y, Glide, 6, 8, [265, 2150, 3000], [10, 7, 5], NONE),
    still("M", Sound::M, Nasal, 7, 8, [270, 1150, 2130], [13, 1, 1], NONE),
    still("N", Sound::N, Nasal, 7, 8, [270, 1550, 2500], [13, 1, 1], NONE),
    still("NG", Sound::Ng, Nasal, 7, 8, [270, 2000, 2700], [13, 1, 1], NONE),
    still("NV", Sound::Nv, Nasal, 6, 6, [270, 1300, 2400], [13, 2, 1], NONE),
    still("Z", Sound::Z, Buzz, 7, 8, [250, 1450, 2530], [8, 2, 1], noise(5400, 1600, 7)),
    still("ZH", Sound::Zh, Buzz, 7, 8, [260, 1840, 2650], [7, 1, 0], noise(2700, 900, 12)),
    still("V", Sound::V, Buzz, 6, 7, [240, 1100, 2080], [9, 3, 2], noise(3500, 4000, 2)),
    still("DH", Sound::Dh, Buzz, 5, 6, [270, 1350, 2540], [9, 3, 2], noise(4500, 4000, 2)),
    still("S", Sound::S, Hiss, 9, 11, [320, 1450, 2530], [0, 0, 0], noise(5600, 1400, 13)),
    still("SH", Sound::Sh, Hiss, 9, 11, [300, 1840, 2650], [0, 0, 0], noise(2700, 800, 13)),
    still("F", Sound::F, Hiss, 8, 9, [340, 1100, 2080], [0, 0, 0], noise(3500, 5000, 4)),
    still("TH", Sound::Th, Hiss, 8, 9, [320, 1350, 2540], [0, 0, 0], noise(5000, 4500, 4)),
    still("HH", Sound::Hh, Breath, 6, 7, [500, 1500, 2500], [0, 0, 0], noise(1500, 500, 9)),
    still("B", Sound::B, SoftStop, 7, 8, [200, 900, 2150], [6, 0, 0], noise(900, 1200, 5)),
    still("D", Sound::D, SoftStop, 7, 8, [200, 1700, 2600], [6, 0, 0], noise(3800, 1800, 7)),
    still("G", Sound::G, SoftStop, 7, 8, [200, 2150, 2650], [6, 0, 0], noise(2300, 700, 10)),
    still("GX", Sound::Gx, SoftStop, 7, 8, [200, 1250, 2100], [6, 0, 0], noise(1350, 600, 10)),
    still("P", Sound::P, HardStop, 8, 10, [350, 900, 2150], [0, 0, 0], noise(900, 1500, 6)),
    still("T", Sound::T, HardStop, 8, 10, [350, 1700, 2600], [0, 0, 0], noise(4200, 1800, 10)),
    still("K", Sound::K, HardStop, 8, 10, [320, 2150, 2700], [0, 0, 0], noise(2400, 800, 11)),
    still("KX", Sound::Kx, HardStop, 8, 10, [320, 1250, 2100], [0, 0, 0], noise(1450, 650, 11)),
    still("CH", Sound::Ch, Burst, 11, 12, [320, 1800, 2700], [0, 0, 0], noise(2900, 900, 13)),
    still("J", Sound::J, Burst, 9, 10, [250, 1800, 2700], [7, 1, 1], noise(2800, 900, 9)),
    still("DX", Sound::Dx, Flap, 3, 3, [350, 1500, 2100], [6, 2, 1], NONE),
    still("Q", Sound::Q, Glottal, 5, 5, [450, 1500, 2500], [0, 0, 0], NONE),
];

const _: () = {
    let mut at = 0;
    while at < ROWS.len() {
        assert!(ROWS[at].sound as usize == at);
        at += 1;
    }
};

impl Sound {
    pub(crate) fn named(name: &str) -> Option<Self> {
        ROWS.iter().skip(1).find(|row| row.name == name).map(|row| row.sound)
    }

    pub(crate) fn row(self) -> &'static Row {
        &ROWS[self as usize]
    }

    pub(crate) fn kind(self) -> Kind {
        self.row().kind
    }

    pub(crate) fn is_vowel(self) -> bool {
        matches!(self.kind(), Kind::Vowel | Kind::Diphthong)
    }

    /// Whether the voice goes on through the sound.
    pub(crate) fn has_voice(self) -> bool {
        self == Self::J || !matches!(self.kind(), Kind::Pause | Hiss | Breath | HardStop | Burst | Glottal)
    }

    pub(crate) fn is_stop(self) -> bool {
        matches!(self.kind(), SoftStop | HardStop | Burst)
    }
}
