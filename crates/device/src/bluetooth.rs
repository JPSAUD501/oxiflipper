// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_console::{Arguments, Around, Command, Commands, Effect, Hears, List, Next, Page, Row, Wrong, commands};

use crate::kept::is_stopped;

/// How often a test says how strong the signal is.
const SAY_EVERY: u64 = 250;

/// The second core and its radio.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Bluetooth {
    /// Whether the person looks for what is wrong with the device, and its radio stack can test the radio.
    fn can_test(&self) -> bool;
    /// None while the second core does not answer.
    async fn version(&mut self) -> Option<Version>;
    /// Whether a phone or a computer is connected by Bluetooth.
    fn has_company(&self) -> bool;

    /// Hangs up, takes the radio and begins a test.
    async fn begin(&mut self, test: Test) -> Result<(), NotTested>;
    /// Whether the test still has the radio. The person can open something that needs it.
    fn goes_on(&self) -> bool;
    /// In tenths of a dBm. None before the first one.
    fn strength(&mut self) -> Option<i32>;
    /// Ends the test, and everything is again as it was before, with the phones too. It says how many packets the test sent
    /// or got. Nothing happens without a test, so it can be called again when it was dropped.
    async fn end(&mut self) -> u32;
}

/// Why a test did not begin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotTested {
    /// Something else on the device has the radio.
    InUse,
    /// The second core does not answer.
    NotReady,
}

/// What the radio stack says of itself, as the numbers of the Bluetooth standard.
#[derive(Clone, Copy, Debug)]
pub struct Version {
    /// How it answered, which is 0 when nothing is wrong.
    pub status: u8,
    pub hci: u8,
    pub hci_revision: u16,
    pub link: u8,
    pub maker: u16,
    pub link_revision: u16,
}

/// What a test does until it is stopped. Channels go up to 39.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Test {
    /// Sends a tone, with 0 to 6 dBm.
    SendTone {
        channel: u8,
        power: u8,
    },
    /// Only listens to how strong a channel is.
    HearTone {
        channel: u8,
    },
    /// Sends packets full of a pattern from 0 to 5, with 1 or 2 megabits in a second.
    SendPackets {
        channel: u8,
        pattern: u8,
        megabits: u8,
    },
    HearPackets {
        channel: u8,
        megabits: u8,
    },
}

pub const LIST: List = commands![
    Row::new("bt", "<cmd> <args>", "Says what the Bluetooth radio is, or tests it")
        .words(&["hci_info", "rx_carrier", "rx_packet", "tx_carrier", "tx_packet"])
        .alone()
];

const USAGE: &str = "Usage:\r\nbt <cmd> <args>\r\nCmd list:\r\n\thci_info\t - HCI info\r\n";
const TESTS: &str = "\ttx_carrier <channel:0-39> <power:0-6>\t - start tx carrier test\r\n\
    \trx_carrier <channel:0-39>\t - start rx carrier test\r\n\
    \ttx_packet <channel:0-39> <pattern:0-5> <datarate:1-2>\t - start tx packet test\r\n\
    \trx_packet <channel:0-39> <datarate:1-2>\t - start rx packer test\r\n";
const HANGS_UP: &str = "Whoever is connected by Bluetooth is disconnected until this ends.\r\n";
const IN_USE: &str = "Something else on the device uses Bluetooth. Stop that there first.\r\n";
const PATTERNS: &str = "Incorrect or missing pattern, expected int 0-5 \r\n\
    0 - Pseudo-Random bit sequence 9\r\n\
    1 - Pattern of alternating bits '11110000'\r\n\
    2 - Pattern of alternating bits '10101010'\r\n\
    3 - Pseudo-Random bit sequence 15\r\n\
    4 - Pattern of All '1' bits\r\n\
    5 - Pattern of All '0' bits\r\n";

/// `bt`.
pub struct BluetoothCommands<B> {
    bluetooth: B,
}

pub enum Run {
    Usage,
    Version,
    Test { test: Test, is_on: bool },
}

impl<B: Bluetooth> BluetoothCommands<B> {
    pub const fn new(bluetooth: B) -> Self {
        Self { bluetooth }
    }
}

fn number(arguments: &mut Arguments<'_>, least: u8, most: u8, wrong: &'static str) -> Result<u8, Wrong> {
    let number = arguments.number().and_then(|number| u8::try_from(number).ok());
    number.filter(|number| (least..=most).contains(number)).ok_or(Wrong::Say(wrong))
}

fn read_test(word: &str, arguments: &mut Arguments<'_>) -> Result<Option<Test>, Wrong> {
    const RATE: &str = "Incorrect or missing datarate, expected int 1-2";
    let mut channel = || number(arguments, 0, 39, "Incorrect or missing channel, expected int 0-39");
    Ok(Some(match word {
        "tx_carrier" => {
            let channel = channel()?;
            Test::SendTone { channel, power: number(arguments, 0, 6, "Incorrect or missing power, expected int 0-6")? }
        }
        "rx_carrier" => Test::HearTone { channel: channel()? },
        "tx_packet" => {
            let channel = channel()?;
            let pattern = number(arguments, 0, 5, PATTERNS)?;
            Test::SendPackets { channel, pattern, megabits: number(arguments, 1, 2, RATE)? }
        }
        "rx_packet" => {
            let channel = channel()?;
            Test::HearPackets { channel, megabits: number(arguments, 1, 2, RATE)? }
        }
        _ => return Ok(None),
    }))
}

fn say_start(test: Test, page: &mut Page<'_>) {
    let (channel, megabits) = match test {
        Test::SendTone { channel, power } => {
            page.text("Transmitting carrier at ").number(channel.into()).text(" channel at ");
            page.number(power.into()).text(" dB power");
            (channel, None)
        }
        Test::HearTone { channel } => {
            page.text("Receiving carrier");
            (channel, None)
        }
        Test::SendPackets { channel, pattern, megabits } => {
            page.text("Transmitting ").number(pattern.into()).text(" pattern packet");
            (channel, Some(megabits))
        }
        Test::HearPackets { channel, megabits } => {
            page.text("Receiving packets");
            (channel, Some(megabits))
        }
    };
    if !matches!(test, Test::SendTone { .. }) {
        page.text(" at ").number(channel.into()).text(" channel");
    }
    if let Some(megabits) = megabits {
        page.text(" at ").number(megabits.into()).text(" M datarate");
    }
    page.text("\r\nPress CTRL+C to stop\r\n");
}

/// `-47.5`, with spaces before it up to this many letters.
fn say_strength(strength: i32, width: usize, page: &mut Page<'_>) {
    let mut digits = [0; 16];
    let mut number = Page::new(&mut digits);
    if strength < 0 {
        number.text("-");
    }
    number.number((strength.unsigned_abs() / 10).into()).text(".").number((strength.unsigned_abs() % 10).into());
    page.text("RSSI: ").spaces(width.saturating_sub(number.len())).raw(number.written()).text(" dB\r");
}

impl<B: Bluetooth> Commands for BluetoothCommands<B> {
    type Run = Run;

    const LIST: &'static List = &LIST;

    async fn start(&mut self, _: Command, arguments: &mut Arguments<'_>) -> Result<Run, Wrong> {
        Ok(match arguments.word() {
            Some("hci_info") => Run::Version,
            Some(word) if self.bluetooth.can_test() => {
                read_test(word, arguments)?.map_or(Run::Usage, |test| Run::Test { test, is_on: false })
            }
            _ => Run::Usage,
        })
    }

    fn effect(run: &Run) -> Effect {
        match run {
            Run::Usage | Run::Version => Effect::Open,
            Run::Test { test: Test::HearTone { .. } | Test::HearPackets { .. }, .. } => Effect::Listens,
            Run::Test { .. } => Effect::Sends,
        }
    }

    fn hears(run: &Run) -> Hears {
        match run {
            Run::Test { .. } => Hears::All,
            _ => Hears::Stop,
        }
    }

    async fn next(&mut self, run: &mut Run, around: Around<'_, '_>) -> Next {
        let Around { now, heard, page } = around;
        match run {
            Run::Usage => {
                page.text(USAGE).text(if self.bluetooth.can_test() { TESTS } else { "" });
            }
            Run::Version => {
                let Some(version) = self.bluetooth.version().await else {
                    page.text("BLE not ready");
                    return Next::Done;
                };
                for (name, number) in [
                    ("Ret: ", version.status.into()),
                    (", HCI_Version: ", version.hci.into()),
                    (", HCI_Revision: ", version.hci_revision),
                    (", LMP_PAL_Version: ", version.link.into()),
                    (", Manufacturer_Name: ", version.maker),
                    (", LMP_PAL_Subversion: ", version.link_revision),
                ] {
                    page.text(name).number(number.into());
                }
            }
            Run::Test { test, is_on } => {
                if !*is_on {
                    let has_company = self.bluetooth.has_company();
                    // It is ended also when this is dropped halfway.
                    *is_on = true;
                    if let Err(why) = self.bluetooth.begin(*test).await {
                        page.text(match why {
                            NotTested::InUse => IN_USE,
                            NotTested::NotReady => "BLE not ready",
                        });
                        return Next::Done;
                    }
                    page.text(if has_company { HANGS_UP } else { "" });
                    say_start(*test, page);
                    return Next::At(now + SAY_EVERY);
                }
                let is_lost = !self.bluetooth.goes_on();
                if is_lost || is_stopped(heard) {
                    let packets = self.bluetooth.end().await;
                    if is_lost {
                        page.text("\r\n").text(IN_USE);
                        return Next::Done;
                    }
                    match test {
                        Test::SendPackets { .. } => page.text("Transmitted ").number(packets.into()).text(" packets"),
                        Test::HearPackets { .. } => page.text("Received ").number(packets.into()).text(" packets"),
                        Test::SendTone { .. } | Test::HearTone { .. } => page,
                    };
                    return Next::Done;
                }
                let width = match test {
                    Test::HearTone { .. } => Some(6),
                    Test::HearPackets { .. } => Some(0),
                    Test::SendTone { .. } | Test::SendPackets { .. } => None,
                };
                if let Some(width) = width
                    && let Some(strength) = self.bluetooth.strength()
                {
                    say_strength(strength, width, page);
                }
                return Next::At(now + SAY_EVERY);
            }
        }
        Next::Done
    }

    async fn stop(&mut self, run: &mut Run) {
        if let Run::Test { is_on: true, .. } = run {
            self.bluetooth.end().await;
        }
    }
}
