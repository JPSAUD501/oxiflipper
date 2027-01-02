// SPDX-License-Identifier: GPL-3.0-only

//! One file for each protocol, and the list that joins them.
//!
//! A protocol is a type without values that says how to do each thing as a [`Kind`]. Nothing here is a trait object: the
//! compiler makes one function out of all of them for each question, and drops what nobody asks.

use core::mem;

use oxiflipper_signal::Pulse;

use self::fixed::{Hearing, Row};
use crate::{
    Action, Code, Extra, Fact, Key, MakerKey, Owner, Press, Protocol, Refused, Remote, Secret, Selection, count,
};

mod alutech_at_4n;
mod ansonic;
mod bett;
mod came;
mod came_atomo;
mod came_twee;
mod cham_code;
mod clemsa;
mod dickert_mahs;
mod doitrand;
mod dooya;
mod elplast;
mod faac_slh;
mod feron;
mod fixed;
mod gang_qi;
mod gate_tx;
mod hay21;
mod hollarm;
mod holtek;
mod holtek_ht12x;
mod honeywell;
mod honeywell_sec;
mod hormann_bisecur;
mod hormann_hsm;
mod ido;
mod intertechno_v3;
mod keeloq;
mod kia;
mod king_gates_stylo_4k;
mod legrand;
mod linear;
mod linear_delta3;
mod magellan;
mod marantec;
mod marantec24;
mod mastercode;
mod mega_code;
mod nero_radio;
mod nero_sketch;
mod nice_flo;
mod nice_flor_s;
mod pairs;
mod phoenix_v2;
mod power_smart;
mod princeton;
mod revers_rb2;
mod roger;
mod rolling;
mod scher_khan;
mod security_plus_1;
mod security_plus_2;
mod smc5326;
mod somfy_keytis;
mod somfy_telis;
mod star_line;
mod x10;

/// What a protocol knows. Whatever it does not answer has the answer of one that can do nothing.
pub(crate) trait Kind {
    /// What it remembers while it hears a code. All of them are in memory at once, so each byte counts.
    type Listener: Listener;

    /// With what [`remote`](Self::remote) says of the same code.
    fn facts(_code: &Code, _secret: &Secret, _remote: Option<&Remote>, _tell: &mut dyn FnMut(Fact)) {}

    fn remote(_code: &Code, _secret: &Secret) -> Option<Remote> {
        None
    }

    /// Makes it the code of the same remote with these numbers. Nobody uses it when that is refused.
    fn make(_code: &mut Code, _remote: &Remote, _secret: &Secret) -> Result<(), Refused> {
        Err(Refused::NoSuchButton)
    }

    /// Which button Up, Down, Left and Right stand for, when this is the one that was saved.
    fn button(_button: u8, _key: Key, _secret: &Secret) -> Option<u8> {
        None
    }

    fn count(counter: u32, press: &Press) -> u32 {
        count::next(counter, press.step)
    }

    /// Whether the counter does not move when this key sends this button, which shows the remote to a receiver and opens
    /// nothing.
    fn keeps_counter(_button: u8, _key: Key, _secret: &Secret) -> bool {
        false
    }

    /// Puts what every code has into one that is all zeros, to make a new remote of.
    fn blank(_code: &mut Code) -> Result<(), Refused> {
        Err(Refused::CannotBeSent)
    }

    /// Who made the remote, when the code or its file is enough to know.
    fn owner_without_key(_code: &Code) -> Option<Owner> {
        None
    }

    /// Whether the remote belongs to this key.
    fn owner(_code: &Code, _key: &MakerKey) -> Option<Owner> {
        None
    }

    /// Adds what its file says about who made it, or that nobody knows.
    fn owned(_code: &mut Code, _owner: Option<&Owner>) {}

    /// What changes in it once it was sent, for a remote that changes more than the counter.
    fn after(_code: &mut Code) {}

    /// Takes away what changes in it while a button is held, to know which ones come from one press.
    fn of_press(_code: &mut Code) {}

    /// The last look at it before its pulses are asked for.
    fn ready(_code: &mut Code, _secret: &Secret) -> Result<(), Refused> {
        Ok(())
    }

    /// The pulse at this place. None after the last one, which is where the code may start again.
    fn pulse(_code: &Code, _at: u32) -> Option<Pulse> {
        None
    }
}

/// Hears one protocol.
pub(crate) trait Listener: Default {
    /// For a protocol that is heard as most are. Then nobody asks for the rest of this.
    const ROW: Option<Row> = None;

    /// Says which code this pulse ends. After it, the listener is as after a [`reset`](Self::reset), unless there is
    /// something about this code that it has to remember, or its last pulse is the start of the next one too.
    fn hear(&mut self, _pulse: Pulse, _found: &mut Found) {}

    fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Where a listener puts the code that it heard.
#[derive(Debug)]
pub(crate) struct Found {
    /// Whose turn it is to hear.
    protocol: Protocol,
    /// None until there is a code, because every code has some.
    bits: u8,
    key: u64,
    extra: Extra,
}

impl Found {
    const NOTHING: Self = Self { protocol: Protocol::GateTx, bits: 0, key: 0, extra: Extra::None };

    pub fn code(&mut self, bits: u8, key: u64) {
        (self.bits, self.key) = (bits, key);
    }

    pub fn code_with(&mut self, bits: u8, key: u64, extra: Extra) {
        self.code(bits, key);
        self.extra = extra;
    }
}

/// What most codes say: whose they are, which button it was, and how often the remote was used.
fn tell_remote(remote: &Remote, action: Option<Action>, tell: &mut dyn FnMut(Fact)) {
    tell(Fact::serial(remote.serial));
    tell(Fact::Button(remote.button, action));
    if let Some(counter) = remote.counter {
        tell(Fact::Counter(counter));
    }
}

/// The bits of a code while they come, the first one the highest. It has no `u64`, whose alignment would cost each
/// listener four bytes.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) struct Bits {
    high: u32,
    low: u32,
    count: u8,
}

impl Bits {
    pub const EMPTY: Self = Self { high: 0, low: 0, count: 0 };
    /// More than any code has, however many still come.
    pub const SPOILED: Self = Self { high: 0, low: 0, count: u8::MAX };

    /// The first ones are lost when there are more than 64, and still count.
    pub fn push(&mut self, bit: bool) {
        self.high = self.high << 1 | self.low >> 31;
        self.low = self.low << 1 | u32::from(bit);
        self.skip();
    }

    /// Counts a bit that does not belong to the number.
    pub fn skip(&mut self) {
        self.count = self.count.saturating_add(1);
    }

    pub const fn count(self) -> u8 {
        self.count
    }

    pub const fn number(self) -> u64 {
        (self.high as u64) << 32 | self.low as u64
    }
}

/// Writes out a question once for each protocol.
macro_rules! protocols {
    ($($file:ident: $Name:ident,)+) => {
        const _: () = {
            let mut at = 0;
            $(
                assert!(Protocol::ALL[at] as u8 == Protocol::$Name as u8, "they hear in another order");
                at += 1;
            )+
            assert!(at == Protocol::COUNT);
        };

        const EACH: [Option<Row>; Protocol::COUNT] = [$(<$file::$Name as Kind>::Listener::ROW,)+];

        #[derive(Clone, Debug)]
        pub(crate) struct Listeners {
            /// What is remembered for each of [`ROWS`].
            rows: [Hearing; ROWS.len()],
            $($file: <$file::$Name as Kind>::Listener,)+
        }

        impl Default for Listeners {
            fn default() -> Self {
                Self { rows: [Hearing::default(); _], $($file: Default::default(),)+ }
            }
        }

        impl Listeners {
            /// Whoever comes after the one that found a code hears its last pulse as the first of the next one, as
            /// upstream has it.
            pub fn hear(&mut self, selection: Selection, pulse: Pulse) -> Option<Code> {
                let mut found = Found::NOTHING;
                let mut first = None;
                let mut at = 0;
                for protocol in Protocol::all() {
                    let row = ROWS.get(at).filter(|row| row.protocol == protocol);
                    let here = at;
                    at += usize::from(row.is_some());
                    if !selection.has(protocol) {
                        continue;
                    }
                    found.protocol = protocol;
                    match row {
                        Some(row) => row.hear(&mut self.rows[here], pulse, &mut found),
                        None => self.hear_one(pulse, &mut found),
                    }
                    if found.bits > 0 {
                        let Found { bits, key, extra, .. } = mem::replace(&mut found, Found::NOTHING);
                        first.get_or_insert(Code::heard(protocol, bits.into(), key).with(extra));
                        self.reset_but(Some(protocol));
                    }
                }
                first
            }

            // Inside the loop above, all that each of them asks of the pulse would be worked out before the loop.
            #[inline(never)]
            fn hear_one(&mut self, pulse: Pulse, found: &mut Found) {
                match found.protocol {
                    $(Protocol::$Name => self.$file.hear(pulse, found),)+
                }
            }

            pub fn reset(&mut self) {
                self.reset_but(None);
            }

            fn reset_but(&mut self, finder: Option<Protocol>) {
                for (row, hearing) in ROWS.iter().zip(&mut self.rows) {
                    if finder != Some(row.protocol) {
                        *hearing = Hearing::default();
                    }
                }
                $(if finder != Some(Protocol::$Name) {
                    self.$file.reset();
                })+
            }
        }

        pub(crate) fn facts(code: &Code, secret: &Secret, tell: &mut dyn FnMut(Fact)) {
            let remote = remote(code, secret);
            let remote = remote.as_ref();
            match code.protocol() {
                $(Protocol::$Name => $file::$Name::facts(code, secret, remote, tell),)+
            }
        }

        pub(crate) fn remote(code: &Code, secret: &Secret) -> Option<Remote> {
            match code.protocol() {
                $(Protocol::$Name => $file::$Name::remote(code, secret),)+
            }
        }

        pub(crate) fn make(code: &mut Code, remote: &Remote, secret: &Secret) -> Result<(), Refused> {
            match code.protocol() {
                $(Protocol::$Name => $file::$Name::make(code, remote, secret),)+
            }
        }

        pub(crate) fn button(protocol: Protocol, button: u8, key: Key, secret: &Secret) -> Option<u8> {
            match protocol {
                $(Protocol::$Name => $file::$Name::button(button, key, secret),)+
            }
        }

        pub(crate) fn count(protocol: Protocol, counter: u32, press: &Press) -> u32 {
            match protocol {
                $(Protocol::$Name => $file::$Name::count(counter, press),)+
            }
        }

        pub(crate) fn keeps_counter(protocol: Protocol, button: u8, key: Key, secret: &Secret) -> bool {
            match protocol {
                $(Protocol::$Name => $file::$Name::keeps_counter(button, key, secret),)+
            }
        }

        pub(crate) fn blank(code: &mut Code) -> Result<(), Refused> {
            match code.protocol() {
                $(Protocol::$Name => $file::$Name::blank(code),)+
            }
        }

        pub(crate) fn owner_without_key(code: &Code) -> Option<Owner> {
            match code.protocol() {
                $(Protocol::$Name => $file::$Name::owner_without_key(code),)+
            }
        }

        pub(crate) fn owner(code: &Code, key: &MakerKey) -> Option<Owner> {
            match code.protocol() {
                $(Protocol::$Name => $file::$Name::owner(code, key),)+
            }
        }

        pub(crate) fn owned(code: &mut Code, owner: Option<&Owner>) {
            match code.protocol() {
                $(Protocol::$Name => $file::$Name::owned(code, owner),)+
            }
        }

        pub(crate) fn after(code: &mut Code) {
            match code.protocol() {
                $(Protocol::$Name => $file::$Name::after(code),)+
            }
        }

        pub(crate) fn of_press(code: &mut Code) {
            match code.protocol() {
                $(Protocol::$Name => $file::$Name::of_press(code),)+
            }
        }

        pub(crate) fn ready(code: &mut Code, secret: &Secret) -> Result<(), Refused> {
            match code.protocol() {
                $(Protocol::$Name => $file::$Name::ready(code, secret),)+
            }
        }

        pub(crate) fn pulse(code: &Code, at: u32) -> Option<Pulse> {
            match code.protocol() {
                $(Protocol::$Name => $file::$Name::pulse(code, at),)+
            }
        }
    };
}

/// Those that are heard by their row, in the order in which all of them hear.
static ROWS: [Row; Row::count(&EACH)] = Row::all(&EACH);

// The order is upstream's (`lib/subghz/protocols/protocol_items.c`). Some signals can be read as more than one
// protocol, and then the first of them counts.
protocols! {
    gate_tx: GateTx,
    keeloq: KeeLoq,
    star_line: StarLine,
    nice_flo: NiceFlo,
    came: Came,
    faac_slh: FaacSlh,
    nice_flor_s: NiceFlorS,
    came_twee: CameTwee,
    came_atomo: CameAtomo,
    nero_sketch: NeroSketch,
    ido: Ido,
    kia: Kia,
    hormann_hsm: HormannHsm,
    nero_radio: NeroRadio,
    somfy_telis: SomfyTelis,
    somfy_keytis: SomfyKeytis,
    scher_khan: ScherKhan,
    princeton: Princeton,
    linear: Linear,
    security_plus_2: SecurityPlus2,
    security_plus_1: SecurityPlus1,
    mega_code: MegaCode,
    holtek: Holtek,
    cham_code: ChamCode,
    power_smart: PowerSmart,
    marantec: Marantec,
    bett: Bett,
    doitrand: Doitrand,
    phoenix_v2: PhoenixV2,
    honeywell_sec: HoneywellSec,
    honeywell: Honeywell,
    magellan: Magellan,
    intertechno_v3: IntertechnoV3,
    clemsa: Clemsa,
    ansonic: Ansonic,
    smc5326: Smc5326,
    holtek_ht12x: HoltekHt12x,
    linear_delta3: LinearDelta3,
    dooya: Dooya,
    alutech_at_4n: AlutechAt4n,
    king_gates_stylo_4k: KingGatesStylo4k,
    mastercode: Mastercode,
    x10: X10,
    hormann_bisecur: HormannBiSecur,
    legrand: Legrand,
    dickert_mahs: DickertMahs,
    gang_qi: GangQi,
    marantec24: Marantec24,
    hollarm: Hollarm,
    hay21: Hay21,
    revers_rb2: ReversRb2,
    feron: Feron,
    roger: Roger,
    elplast: Elplast,
}
