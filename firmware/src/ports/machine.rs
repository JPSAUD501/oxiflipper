// SPDX-License-Identifier: GPL-3.0-only

//! The device as a whole, and the card as a whole. One task does what is asked, so that an erase goes on when the job that
//! wanted it is gone. What ends the device goes through `platform/ending.rs`.

use core::{
    alloc::Layout,
    future::pending,
    task::{Context, Poll},
};

use embassy_stm32::pac::FLASH;
use embassy_time::Instant;
use oxiflipper_card::{Piece, State};
use oxiflipper_design::Text;
use oxiflipper_parts::identity::{self, Identity, Region};
use oxiflipper_ports::{
    Stand, Store as _,
    machine::{
        self, CardFacts, CardIs, Case, Charger, Charging, Chip, Deed, Erase, Facts, Power, Speeds, Start, Told, Trouble,
    },
};
use oxiflipper_rescue::{POINTER, Page};
use oxiflipper_services::{battery::Use, calendar::at};
use oxiflipper_storage::{Error, System, sd};
use oxiflipper_whole::{Deeds, End, Kind, Next, Settings, Wiped};

use super::{built, files, store::Store};
use crate::{
    arena::Arena,
    bluetooth::Bluetooth,
    calendar,
    card::Keeper,
    errand::errand,
    from_card::{OnCard, gone},
    platform::ending::{self, Working},
    power,
    shared::Shared,
};

/// It is for one job at a time, as [`Deeds`] says.
pub struct Machine {
    deeds: Deeds,
    identity: Identity,
    store: &'static Store,
    keeper: &'static Keeper,
    bluetooth: &'static Bluetooth,
    arena: &'static Arena,
    shared: &'static Shared,
}

impl machine::Machine for Machine {
    fn chip(&self) -> Chip {
        const OPTIONS: *const [u8; 128] = 0x1fff_8000 as _;
        // On this device the radio stack can start before the usual place.
        let radio = FLASH.sfr().read().sfsa();
        Chip {
            target: self.identity.make.map_or(0, |make| make.target.into()),
            end: Page::COUNT.min(radio),
            // SAFETY: the option bytes are always there to read, and nothing here writes them.
            options: unsafe { OPTIONS.read_volatile() },
            radio: self.bluetooth.found().and_then(|found| found.stack).map(|stack| {
                let version = stack.version;
                [version.major, version.minor, version.patch, stack.branch, stack.release, stack.kind.number()]
            }),
        }
    }

    fn poll_do(
        &self,
        cx: &mut Context<'_>,
        what: &Deed,
        progress: &mut dyn FnMut(u32, u32),
    ) -> Poll<Result<Told, Trouble>> {
        self.deeds.poll_do(cx, what, progress)
    }

    fn give_up(&self) {
        self.deeds.give_up();
    }
}

#[embassy_executor::task]
pub async fn run(machine: &'static Machine) {
    machine.deeds.serve(async |what, progress| machine.act(what, progress).await).await
}

impl Machine {
    pub const fn new(
        identity: Identity,
        store: &'static Store,
        keeper: &'static Keeper,
        bluetooth: &'static Bluetooth,
        arena: &'static Arena,
        shared: &'static Shared,
    ) -> Self {
        Self { deeds: Deeds::new(), identity, store, keeper, bluetooth, arena, shared }
    }

    async fn act(&self, what: Deed, progress: &dyn Fn(u32, u32)) -> Result<Told, Trouble> {
        match what {
            Deed::Facts => Ok(Told::Facts(self.facts())),
            Deed::Power => Ok(Told::Power(power())),
            Deed::Card => self.card().await,
            Deed::SetDate(stamp) => calendar::set(stamp).then_some(Told::Done).ok_or(Trouble::Failed),
            Deed::Release => {
                self.has_a_turn().await?;
                self.keeper.release().await.map_err(trouble)?;
                self.card().await
            }
            Deed::TakeBack => match self.keeper.use_again().await {
                Err(Error::Gone) => Err(Trouble::NoCard),
                // What it is now says why, when it could not be read.
                Ok(_) | Err(_) => self.card().await,
            },
            Deed::Measure => self.measure(progress).await,
            Deed::Restart(Start::Again) => end(End::then(Next::Again)).await,
            Deed::Restart(Start::Recovery) => end(End::then(Next::Bootloader)).await,
            Deed::Restart(Start::OwnRecovery) => end(End::then(Next::Recovery)).await,
            Deed::Install => {
                errand(|here| self.turn(here)?.wait(async |files| files.stat(POINTER).await).map_err(trouble)).await?;
                end(End::then(Next::Updater)).await
            }
            Deed::Erase(Erase::Card { serial }) => {
                let _working = working()?;
                self.is_this_card(serial)?;
                self.format(progress).await?;
                self.card().await
            }
            Deed::Erase(Erase::Settings) => end(End { next: Next::Again, settings: Settings::Erased(None) }).await,
            Deed::Erase(Erase::Everything) => {
                let working = working()?;
                // When the power goes now, the next start says so. The settings are still there then, and the lock.
                calendar::keep(Wiped::WORD, Wiped::Halfway.word());
                let wiped = self.format(progress).await.map_or_else(Wiped::ButTheCard, |()| Wiped::Whole);
                let settings = Settings::Erased(Some(wiped));
                // First this, or somebody who turns the device off could be faster, and the settings would stay.
                ending::ask(End { next: Next::Again, settings });
                drop(working);
                pending().await
            }
        }
    }

    fn facts(&self) -> Facts {
        let Identity { serial, board, make, case, region, .. } = self.identity;
        let stack = self.bluetooth.found().and_then(|found| found.stack);
        Facts {
            name: Text::of(self.identity.name().unwrap_or_default()),
            made: at(built::SECONDS),
            commit: Text::of(
                Text::<40>::from_format(format_args!("{} {}", built::COMMIT, built::BRANCH)).as_str().trim_end(),
            ),
            api: Text::from_format(format_args!("{}", oxiflipper_calls::VERSION)),
            radio: stack.map_or_else(Text::default, |stack| {
                Text::from_format(format_args!("{} {}", stack.version, stack.kind))
            }),
            // As it is printed on the board.
            hardware: board.zip(make).map_or_else(Text::default, |(board, make)| {
                Text::from_format(format_args!("f7 {board}.F{}B{}C{}", make.target, make.body, make.connect))
            }),
            region: Text::of(match region {
                Some(Region::Europe) => "EU",
                Some(Region::America) => "US",
                Some(Region::Japan) => "JP",
                Some(Region::World) => "WW",
                None => "",
            }),
            case: match case {
                Some(identity::Case::Black) => Case::Black,
                Some(identity::Case::White) => Case::White,
                Some(identity::Case::Transparent) => Case::Clear,
                None => Case::Unknown,
            },
            serial: Text::from_format(format_args!("{serial}")),
            own_free_kilobytes: Some((self.store.free() / 1024) as u32),
            apps_free_kilobytes: (self.arena.free() / 1024) as u32,
        }
    }

    async fn card(&self) -> Result<Told, Trouble> {
        errand(|here| self.look_at_card(here)).await
    }

    fn look_at_card(&self, here: Stand<'_>) -> Result<Told, Trouble> {
        let mut card = self.turn(here)?;
        let State::Ready { system, identity } = self.keeper.state() else {
            return Ok(Told::Card(match self.keeper.state() {
                State::Empty => CardIs::None,
                State::Released => CardIs::Released { is_power_needed: self.shared.needs_low_rail() },
                State::Unread { .. } => CardIs::NotRead,
                State::Starting | State::Formatting | State::Ready { .. } => CardIs::Starting,
            }));
        };
        let space = card.wait(async |files| files.space().await).map_err(trouble)?;
        let name = card
            .wait(async |files| files.label().await.map(|label| Text::from_format(format_args!("{label}"))))
            .map_err(trouble)?;
        let (year, month) = identity.made();
        let product = identity.product();
        Ok(Told::Card(CardIs::InUse(CardFacts {
            name,
            format: Text::of(match system {
                System::Fat12 => "FAT12",
                System::Fat16 => "FAT16",
                System::Fat32 => "FAT32",
                System::ExFat => "exFAT",
            }),
            kilobytes: space.total / 1024,
            free_kilobytes: space.free / 1024,
            maker: maker(&identity),
            product: Text::of(printable(&product)),
            revision: identity.revision(),
            serial: identity.serial(),
            month,
            year,
            // Nothing here reads that register of the card yet, so a card that is locked only says so when it is written.
            is_locked: false,
        })))
    }

    async fn measure(&self, progress: &dyn Fn(u32, u32)) -> Result<Told, Trouble> {
        self.has_a_turn().await?;
        // Of the memory for apps, so that nobody keeps this for a measurement that is made once.
        let mut block = self.arena.block(Layout::new::<Piece>()).ok_or(Trouble::Failed)?;
        let piece = block.bytes().first_chunk_mut().ok_or(Trouble::Failed)?;
        let mut speeds = Speeds([machine::Speed::default(); Speeds::BLOCKS.len()]);
        let mut done = 0;
        let mut each = |speed: oxiflipper_card::Speed| {
            let place = Speeds::BLOCKS.iter().position(|block| usize::from(*block) == speed.size);
            if let Some(found) = place.and_then(|place| speeds.0.get_mut(place)) {
                *(if speed.is_write { &mut found.written } else { &mut found.read }) = speed.bytes_per_second;
            }
            done += 1;
            // Each size is written and read.
            progress(done, 2 * Speeds::BLOCKS.len() as u32);
        };
        self.keeper.measure(piece, &mut each).await.map_err(trouble)?;
        Ok(Told::Speeds(speeds))
    }

    async fn format(&self, progress: &dyn Fn(u32, u32)) -> Result<(), Trouble> {
        self.has_a_turn().await?;
        self.keeper.format(&mut |percent| progress(percent.into(), 100)).await.map(|_| ()).map_err(trouble)
    }

    /// The person said yes to one card, and it may have been changed for another one since.
    fn is_this_card(&self, serial: Option<u32>) -> Result<(), Trouble> {
        let found = match self.keeper.state() {
            State::Empty => return Err(Trouble::NoCard),
            State::Ready { identity, .. } => Some(identity.serial()),
            State::Starting | State::Formatting | State::Unread { .. } | State::Released => None,
        };
        if found == serial { Ok(()) } else { Err(Trouble::OtherCard) }
    }

    /// The card, for as long as somebody stands here with it.
    fn turn<'h>(&self, here: Stand<'h>) -> Result<OnCard<'h>, Trouble> {
        let files = here.wait(files::turn(self.keeper)).map_err(gone).and_then(|files| files);
        Ok(OnCard::new(files.map_err(trouble)?, here))
    }

    async fn has_a_turn(&self) -> Result<(), Trouble> {
        files::turn(self.keeper).await.map(drop).map_err(trouble)
    }
}

/// The device does not turn off in the middle of it.
fn working() -> Result<Working, Trouble> {
    ending::begin(Kind::Critical).ok_or(Trouble::Failed)
}

/// Nobody hears an answer, because the device is gone before.
async fn end(end: End) -> Result<Told, Trouble> {
    ending::ask(end);
    pending().await
}

fn power() -> Option<Power> {
    let (reading, does) = power::known().battery?;
    let charger = reading.charger;
    Some(Power {
        percent: reading.level,
        state: match does {
            Use::Feeds => Charging::InUse,
            Use::Charging => Charging::Charging,
            Use::Full => Charging::Full,
            Use::Held => Charging::Held,
            Use::Rests => Charging::Resting,
        },
        milliamps: reading.milliamperes,
        millivolts: reading.millivolts,
        charger: charger
            .cable
            .filter(|_| charger.has_cable())
            .map(|millivolts| Charger { millivolts, milliamps: charger.current }),
        temperature: reading.temperature,
        health: reading.health,
        on_for: Instant::now().as_secs() as u32,
    })
}

fn trouble(error: Error) -> Trouble {
    match error {
        Error::Gone => Trouble::NoCard,
        Error::InUse => Trouble::InUse,
        Error::Full | Error::FolderFull => Trouble::Full,
        Error::Protected | Error::Locked => Trouble::Locked,
        _ => Trouble::Failed,
    }
}

/// The SD Association gives the numbers and publishes no list. These are the ones that cards of these makers are known to
/// have (**Assumed**), and any other is shown as it is, with the two letters of who sells it.
fn maker(card: &sd::Identity) -> Text<16> {
    let name = match card.maker() {
        0x02 => "Toshiba",
        0x03 => "SanDisk",
        0x1b => "Samsung",
        0x1d => "ADATA",
        0x27 => "Phison",
        0x28 => "Lexar",
        0x41 => "Kingston",
        0x74 => "Transcend",
        number => return Text::from_format(format_args!("{number:02X} {}", printable(&card.brand()))),
    };
    Text::of(name)
}

/// What a card says of itself can be any bytes.
fn printable(bytes: &[u8]) -> &str {
    let end = bytes.iter().position(|byte| !byte.is_ascii_graphic()).unwrap_or(bytes.len());
    str::from_utf8(&bytes[..end]).unwrap_or_default()
}
