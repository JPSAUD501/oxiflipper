// SPDX-License-Identifier: GPL-3.0-only

//! The simulated device and its card, for the messages that every Flipper knows. `crates/device` answers them, as on a
//! real one.

use oxiflipper_design::{Key, Text};
use oxiflipper_device::{
    Boot, Card, DateOrder, Device, End, Facts, Firmware, HeapTrack, Hours, Light, LogLevel, Memory, Moment, NotOpen,
    Power, PowerDebug, Rail, Setting, Settings, State, Still, Task, Units, Unpacked,
};
use oxiflipper_ports::bench::{Charging, Inside as _};
use oxiflipper_protocol::gui::{InputKey, InputType};
use oxiflipper_services::calendar;
use oxiflipper_storage::{Error, Format, Stamp, Storage, sd};
use oxiflipper_ui::{
    Shell,
    settings::{DateOrder as OrderShown, Hours as HoursShown, LogLevel as LevelKept, TrackMemory, Units as UnitsShown},
};
use oxiflipper_update::{Extraction, Found, Workspace};
use tokio::sync::MutexGuard;

use super::{
    device::{FIRMWARE, Notice, number},
    room::{Body, Room, System},
};

pub struct CardDoor<'a, 'b> {
    pub room: &'a Room<'b>,
}

pub struct DeviceDoor<'a> {
    pub body: &'a Body,
    pub shell: &'a mut Shell<System>,
    pub version: &'a str,
    pub notices: &'a mut Vec<Notice>,
    /// What it does once the answers are out.
    pub ends: &'a mut Option<End>,
    /// When it was turned on, by the clock of the body.
    pub since: u64,
}

impl Card for CardDoor<'_, '_> {
    type Blocks = oxiflipper_pretend::Card;
    type Guard<'a>
        = MutexGuard<'a, Storage<oxiflipper_pretend::Card>>
    where
        Self: 'a;
    type Format = Format;

    async fn storage(&mut self) -> Result<Self::Guard<'_>, Error> {
        Ok(self.room.storage.lock().await)
    }

    fn changed(&mut self) {
        self.room.body.files_changed();
    }

    fn changed_at(&self) -> u32 {
        self.room.body.files_changed_at()
    }

    async fn identity(&mut self) -> Option<sd::Identity> {
        None
    }

    fn device_name(&self) -> Option<Text<8>> {
        Some(Text::of(NAME))
    }

    async fn start_format(&mut self) -> Result<Format, Error> {
        self.room.storage.lock().await.start_format(NAME, number()).await
    }

    async fn go_on_formatting(&mut self, format: &mut Format) -> Result<bool, Error> {
        Ok(self.room.storage.lock().await.go_on_formatting(format).await?.1.is_some())
    }

    async fn unpack(&mut self, archive: &str, folder: &str) -> Result<(), NotOpen> {
        let mut work = Box::new(Workspace::new());
        let storage = &mut *self.room.storage.lock().await;
        let open = Extraction::new(storage, archive, folder, &mut work).await;
        let open = open.map_err(|_| NotOpen::NoArchive)?;
        *self.room.unpacking.lock().await = Some((open, work));
        Ok(())
    }

    async fn go_on_unpacking(&mut self, name: &mut [u8]) -> Unpacked {
        let mut open = self.room.unpacking.lock().await;
        let Some((extraction, work)) = &mut *open else { return Unpacked::Failed };
        let storage = &mut *self.room.storage.lock().await;
        let (is_file, text) = match extraction.step(storage, work).await {
            Ok(Found::Nothing) => return Unpacked::More,
            Ok(Found::Folder(name)) => (false, name),
            Ok(Found::File(name)) => (true, name),
            Ok(Found::End) => return Unpacked::Done,
            Err(_) => return Unpacked::Failed,
        };
        let Some(room) = name.get_mut(..text.len()) else { return Unpacked::Failed };
        room.copy_from_slice(text.as_bytes());
        if is_file { Unpacked::File(text.len()) } else { Unpacked::Folder(text.len()) }
    }

    async fn stop_unpacking(&mut self) {
        if let Some((mut extraction, _)) = self.room.unpacking.lock().await.take() {
            // Without a card there is no half file to delete.
            let _ = extraction.stop(&mut *self.room.storage.lock().await).await;
        }
    }
}

/// No longer than the factory could write it.
const NAME: &str = "Virtual";

impl Device for DeviceDoor<'_> {
    fn facts(&self) -> Facts<'_> {
        let mut chip = [0; 8];
        if let Ok(bytes) = data_encoding::HEXUPPER.decode(self.body.chip.as_bytes()) {
            chip.iter_mut().zip(bytes).for_each(|(place, byte)| *place = byte);
        }
        let settings = &self.shell.settings;
        // What the factory writes in a device of our days, and no country.
        Facts {
            chip,
            record: 2,
            made_at: 0,
            board: 12,
            target: 7,
            body: 9,
            connect: 6,
            display: 1,
            color: 0,
            region: 0,
            country: "",
            name: Some(Text::of(NAME)),
            firmware: Firmware {
                commit: "",
                is_dirty: false,
                branch: "",
                branch_number: "0",
                version: self.version,
                built: "",
                api: (0, 0),
                origin: FIRMWARE,
                source: env!("CARGO_PKG_REPOSITORY"),
            },
            radio: None,
            settings: Settings {
                is_debug: settings.system.debug,
                is_locked: self.shell.is_locked(),
                is_left_handed: settings.is_left_handed,
                sleeps_lightly: !settings.system.deep_sleep,
                is_silent: settings.sound == Some(false),
                heap_track: match settings.system.track_memory {
                    TrackMemory::None => HeapTrack::None,
                    TrackMemory::Main => HeapTrack::Main,
                    TrackMemory::Tree => HeapTrack::Tree,
                    TrackMemory::All => HeapTrack::All,
                },
                boot: Boot::Normal,
                hours: match settings.clock.hours {
                    HoursShown::H24 => Hours::TwentyFour,
                    HoursShown::H12 => Hours::Twelve,
                },
                dates: match settings.clock.date {
                    OrderShown::DayFirst => DateOrder::DayFirst,
                    OrderShown::MonthFirst => DateOrder::MonthFirst,
                    OrderShown::YearFirst => DateOrder::YearFirst,
                },
                units: match settings.advanced.units {
                    UnitsShown::Metric => Units::Metric,
                    UnitsShown::Imperial => Units::Imperial,
                },
                log: match settings.log.level {
                    LevelKept::Default => LogLevel::Default,
                    LevelKept::None => LogLevel::None,
                    LevelKept::Error => LogLevel::Error,
                    LevelKept::Warning => LogLevel::Warn,
                    LevelKept::Info => LogLevel::Info,
                    LevelKept::Debug => LogLevel::Debug,
                    LevelKept::Trace => LogLevel::Trace,
                },
            },
        }
    }

    async fn power(&mut self) -> Power {
        const DESIGN: u32 = 2_100;
        let power = self.body.power();
        let current = i16::try_from(power.milliamps).unwrap_or(i16::MAX);
        Power {
            percent: power.percent,
            state: match power.state {
                Charging::Charges => State::Charging,
                Charging::Full => State::Charged,
                Charging::Drains => State::Discharging,
            },
            charge_limit: power.limit_millivolts as u16,
            voltage: power.battery_millivolts as u16,
            current: if power.state == Charging::Drains { -current } else { current },
            celsius: 25,
            health: 100,
            remaining: DESIGN * u32::from(power.percent) / 100,
            full: DESIGN,
            design: DESIGN,
        }
    }

    async fn power_debug(&mut self) -> PowerDebug {
        let power = self.body.power();
        let charger =
            [power.input_millivolts, power.battery_millivolts, power.battery_millivolts, power.limit_millivolts];
        PowerDebug { charger: charger.map(|part| part as u16), charge_current: 0, charger_heat: 0, gauge: None }
    }

    fn uptime(&self) -> u64 {
        self.body.parts.clock.time() - self.since
    }

    fn clock(&self) -> Moment {
        let Stamp { year, month, day, hour, minute, second } = self.body.date();
        let weekday = calendar::seconds(self.body.date()).map_or(0, calendar::weekday) + 1;
        Moment { year, month, day, weekday, hour, minute, second }
    }

    fn set_clock(&mut self, now: Moment) {
        let Moment { year, month, day, hour, minute, second, .. } = now;
        self.body.set_date(Stamp { year, month, day, hour, minute, second });
    }

    fn end(&mut self, end: End) -> bool {
        let can = matches!(end, End::Off | End::Restart | End::Dfu);
        if can {
            *self.ends = Some(end);
        }
        can
    }

    fn alert(&mut self) {
        self.notices.push(Notice::IsHere);
    }

    /// As a program that reads the screen presses it, so that none can say yes for the person.
    fn press(&mut self, key: InputKey, r#type: InputType) {
        let is_held = match r#type {
            InputType::Short => false,
            InputType::Long => true,
            // These come with the two others.
            _ => return,
        };
        // A key that does nothing has no other answer in this message.
        let _ = self.shell.press_key(0, key_of(key), is_held);
    }

    fn letter(&mut self, letter: u8) {
        let key = match letter {
            0x11 => InputKey::Up,
            0x12 => InputKey::Down,
            0x13 => InputKey::Right,
            0x14 => InputKey::Left,
            0x0d => InputKey::Ok,
            0x08 | 0x1b => InputKey::Back,
            // Text has no message of its own on a screen of ours.
            _ => return,
        };
        self.press(key, InputType::Short);
    }

    fn unlock(&mut self) {
        let _ = self.shell.unlock_for_program();
    }

    // No message asks for what follows. It is for the command line, which this device does not have.

    async fn set_rail(&mut self, _: Rail, _: bool) {}

    fn set(&mut self, _: Setting) {}

    fn light(&mut self, _: Light, _: u8) {}

    async fn vibrate(&mut self, _: bool) -> Result<(), Still> {
        Ok(())
    }

    fn follow_keys(&mut self, _: bool) {}

    fn next_key(&mut self) -> Option<(InputKey, InputType)> {
        None
    }

    fn follow_log(&mut self, _: Option<LogLevel>) {}

    fn read_log(&mut self, _: &mut [u8]) -> usize {
        0
    }

    fn memory(&self) -> Memory {
        let memory = self.body.parts.bench.memory();
        Memory {
            total: memory.total,
            free: memory.free,
            least: memory.least,
            largest: memory.largest,
            pool_free: 0,
            pool_largest: 0,
        }
    }

    fn free_block(&self, _: usize) -> Option<(u32, u32)> {
        None
    }

    fn look_at_tasks(&mut self) -> (usize, u16) {
        (0, 0)
    }

    fn task(&self, _: usize) -> Option<Task<'_>> {
        None
    }
}

const fn key_of(key: InputKey) -> Key {
    match key {
        InputKey::Up => Key::Up,
        InputKey::Down => Key::Down,
        InputKey::Right => Key::Right,
        InputKey::Left => Key::Left,
        InputKey::Ok => Key::Ok,
        InputKey::Back => Key::Back,
    }
}
