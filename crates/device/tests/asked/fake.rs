// SPDX-License-Identifier: GPL-3.0-only

//! A device and a card that are not there, and what was done with them.

use std::{
    cell::{Cell, RefCell, RefMut},
    collections::VecDeque,
    rc::Rc,
};

use oxiflipper_design::Text;
use oxiflipper_device::{
    Boot, Card, DateOrder, Device, End, Facts, Firmware, Gauge, HeapTrack, Hours, Keys, Light, LogLevel, Memory,
    Moment, NotOpen, Power, PowerDebug, Radio, Rail, Setting, Settings, State, Still, Task, Units, Unpacked,
};
use oxiflipper_protocol::gui::{InputKey, InputType};
use oxiflipper_storage::{Error, Format, Storage, sd};

use crate::card::{Image, Ram, run};

/// Several can use the same files, as the command line and the messages do.
#[derive(Clone)]
pub struct Files {
    storage: Rc<RefCell<Storage<Ram>>>,
    pub ram: Ram,
    pub changes: Rc<Cell<u32>>,
    /// Somebody else has the card.
    pub is_in_use: Rc<Cell<bool>>,
    unpacked: Rc<RefCell<VecDeque<String>>>,
    /// The folder where the last archive went.
    into: Rc<RefCell<Option<String>>>,
}

impl Files {
    pub fn new(image: Image) -> Self {
        let ram = Ram::new(image);
        let mut storage = Storage::new(ram.clone());
        run(storage.mount()).expect("a card");
        Self {
            storage: Rc::new(RefCell::new(storage)),
            ram,
            changes: Rc::default(),
            is_in_use: Rc::default(),
            unpacked: Rc::default(),
            into: Rc::default(),
        }
    }

    pub fn get(&self) -> RefMut<'_, Storage<Ram>> {
        self.storage.borrow_mut()
    }

    pub fn save(&self, path: &str, content: &[u8]) {
        let mut storage = self.get();
        run(async {
            let mut save = storage.save(path).await?;
            save.write(content).await?;
            save.finish().await
        })
        .expect("a file");
    }

    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        let mut storage = self.get();
        let mut file = run(storage.open(path)).ok()?;
        let mut content = vec![0; file.size() as usize];
        assert_eq!(run(storage.read(&mut file, 0, &mut content)), Ok(content.len()));
        Some(content)
    }

    pub fn unpacked_into(&self) -> Option<String> {
        self.into.borrow().clone()
    }

    pub fn has(&self, path: &str) -> bool {
        run(self.get().stat(path)).is_ok()
    }
}

impl Files {
    pub fn is_unpacking(&self) -> bool {
        !self.unpacked.borrow().is_empty()
    }
}

impl Card for Files {
    type Blocks = Ram;
    type Guard<'a> = RefMut<'a, Storage<Ram>>;
    type Format = Format;

    async fn storage(&mut self) -> Result<Self::Guard<'_>, Error> {
        if self.is_in_use.get() { Err(Error::InUse) } else { Ok(self.storage.borrow_mut()) }
    }

    fn changed(&mut self) {
        self.changes.set(self.changes.get() + 1);
    }

    fn changed_at(&self) -> u32 {
        1_700_000_000 + self.changes.get()
    }

    async fn identity(&mut self) -> Option<sd::Identity> {
        None
    }

    fn device_name(&self) -> Option<Text<8>> {
        Text::whole("Lontra")
    }

    async fn start_format(&mut self) -> Result<Format, Error> {
        if self.is_in_use.get() {
            return Err(Error::InUse);
        }
        run(self.get().start_format("Flipper SD", 0x1234_5678))
    }

    async fn go_on_formatting(&mut self, format: &mut Format) -> Result<bool, Error> {
        if self.is_in_use.get() {
            return Err(Error::InUse);
        }
        Ok(run(self.get().go_on_formatting(format))?.1.is_some())
    }

    /// An archive here is a text with what is in it. A folder ends with a stroke, and `!` is where it is broken.
    async fn unpack(&mut self, archive: &str, folder: &str) -> Result<(), NotOpen> {
        *self.into.borrow_mut() = Some(folder.into());
        let Some(names) = self.read(archive) else { return Err(NotOpen::NoArchive) };
        *self.unpacked.borrow_mut() = String::from_utf8(names).expect("names").lines().map(Into::into).collect();
        Ok(())
    }

    async fn go_on_unpacking(&mut self, name: &mut [u8]) -> Unpacked {
        let Some(next) = self.unpacked.borrow_mut().pop_front() else { return Unpacked::Done };
        if next == "!" {
            return Unpacked::Failed;
        }
        let (length, is_folder) = next.strip_suffix('/').map_or((next.len(), false), |folder| (folder.len(), true));
        name[..length].copy_from_slice(&next.as_bytes()[..length]);
        if is_folder { Unpacked::Folder(length) } else { Unpacked::File(length) }
    }

    async fn stop_unpacking(&mut self) {
        self.unpacked.borrow_mut().clear();
    }
}

/// The parts that a test looks at while the device is in use can be held by both.
#[derive(Clone)]
pub struct Fake {
    pub did: Rc<RefCell<Vec<String>>>,
    pub now: Moment,
    pub settings: Settings,
    /// It is what counts, and not what the settings say.
    pub is_debug: Rc<Cell<bool>>,
    pub has_radio: bool,
    pub has_gauge: bool,
    pub still: Option<Still>,
    pub keys: Rc<RefCell<VecDeque<(InputKey, InputType)>>>,
    pub log: Rc<RefCell<VecDeque<u8>>>,
}

impl Default for Fake {
    fn default() -> Self {
        Self {
            did: Rc::default(),
            now: Moment { year: 2026, month: 12, day: 25, weekday: 5, hour: 18, minute: 5, second: 9 },
            settings: Settings {
                is_debug: false,
                is_locked: false,
                is_left_handed: true,
                sleeps_lightly: false,
                is_silent: false,
                heap_track: HeapTrack::None,
                boot: Boot::Normal,
                hours: Hours::TwentyFour,
                dates: DateOrder::DayFirst,
                units: Units::Metric,
                log: LogLevel::Default,
            },
            is_debug: Rc::default(),
            has_radio: true,
            has_gauge: true,
            still: None,
            keys: Rc::default(),
            log: Rc::default(),
        }
    }
}

impl Device for Fake {
    fn facts(&self) -> Facts<'_> {
        Facts {
            chip: [0, 1, 2, 0xab, 0xcd, 0xef, 0x80, 0xff],
            record: 2,
            made_at: 1_600_000_000,
            board: 12,
            target: 7,
            body: 9,
            connect: 6,
            display: 1,
            color: 2,
            region: 3,
            country: "BR",
            name: Text::whole("Lontra"),
            firmware: Firmware {
                commit: "96f9670",
                is_dirty: false,
                branch: "main",
                branch_number: "120",
                version: "1.0.0",
                built: "25-12-2026",
                api: (87, 1),
                origin: "Oxiflipper",
                source: "https://github.com/JPSAUD501/oxiflipper",
            },
            radio: self.has_radio.then_some(Radio {
                is_updating: false,
                updater: [1, 2, 0],
                updater_ram_2b: 16,
                updater_ram_2a: 0,
                updater_flash: 6,
                kind: 3,
                stack: [1, 20, 0, 0, 3],
                ram_2b: 19,
                ram_2a: 14,
                ram_1: 0,
                flash: 33,
                address: [0x80, 0xe1, 0x26, 0, 0x0a, 0xff],
                keys: Some(Keys { good: 10, is_all: true }),
            }),
            settings: Settings { is_debug: self.is_debug.get(), ..self.settings },
        }
    }

    async fn power(&mut self) -> Power {
        Power {
            percent: 87,
            state: State::Discharging,
            charge_limit: 4_208,
            voltage: 4_011,
            current: -23,
            celsius: 27,
            health: 98,
            remaining: 1_790,
            full: 2_061,
            design: 2_100,
        }
    }

    async fn power_debug(&mut self) -> PowerDebug {
        PowerDebug {
            charger: [0, 4_024, 4_004, 4_208],
            charge_current: 0,
            charger_heat: 46_500,
            gauge: self.has_gauge.then_some(Gauge {
                operation: 0b100_1101_0110,
                battery: 0b0001_0000_0100_1001,
                full: 2_061,
                design: 2_100,
                remaining: 1_790,
                percent: 87,
                health: 98,
                voltage: 4_011,
                current: -23,
                celsius: 27,
            }),
        }
    }

    async fn set_rail(&mut self, rail: Rail, is_on: bool) {
        self.did.borrow_mut().push(format!("{rail:?} {is_on}"));
    }

    fn uptime(&self) -> u64 {
        3_725_000
    }

    fn clock(&self) -> Moment {
        self.now
    }

    fn set_clock(&mut self, now: Moment) {
        self.now = now;
    }

    fn set(&mut self, setting: Setting) {
        if let Setting::Debug(is_on) = setting {
            self.is_debug.set(is_on);
        }
        self.did.borrow_mut().push(match setting {
            Setting::Debug(is_on) => format!("Debug {is_on}"),
            Setting::HeapTrack(track) => format!("HeapTrack {track:?}"),
            Setting::LightSleep(is_on) => format!("LightSleep {is_on}"),
            Setting::Log(level) => format!("Log {level:?}"),
        });
    }

    fn end(&mut self, end: End) -> bool {
        self.did.borrow_mut().push(format!("{end:?}"));
        true
    }

    fn light(&mut self, light: Light, level: u8) {
        self.did.borrow_mut().push(format!("{light:?} {level}"));
    }

    async fn vibrate(&mut self, is_on: bool) -> Result<(), Still> {
        if is_on && let Some(still) = self.still {
            return Err(still);
        }
        self.did.borrow_mut().push(format!("vibrate {is_on}"));
        Ok(())
    }

    fn alert(&mut self) {
        self.did.borrow_mut().push("alert".into());
    }

    fn press(&mut self, key: InputKey, r#type: InputType) {
        self.did.borrow_mut().push(format!("{key:?} {type:?}"));
    }

    fn letter(&mut self, letter: u8) {
        self.did.borrow_mut().push(format!("letter {letter:#x}"));
    }

    fn unlock(&mut self) {
        self.did.borrow_mut().push("unlock".into());
    }

    fn follow_keys(&mut self, follows: bool) {
        self.did.borrow_mut().push(format!("follow keys {follows}"));
    }

    fn next_key(&mut self) -> Option<(InputKey, InputType)> {
        self.keys.borrow_mut().pop_front()
    }

    fn follow_log(&mut self, level: Option<LogLevel>) {
        self.did.borrow_mut().push(format!("follow log {level:?}"));
    }

    fn read_log(&mut self, into: &mut [u8]) -> usize {
        let mut log = self.log.borrow_mut();
        let count = into.len().min(log.len());
        for (place, byte) in into.iter_mut().zip(log.drain(..count)) {
            *place = byte;
        }
        count
    }

    fn memory(&self) -> Memory {
        Memory {
            total: 190_000,
            free: 100_000,
            least: 90_000,
            largest: 80_000,
            pool_free: 14_000,
            pool_largest: 13_000,
        }
    }

    fn free_block(&self, number: usize) -> Option<(u32, u32)> {
        [(0x2000_8000, 80_000), (0x2001_f000, 20_000)].get(number).copied()
    }

    fn look_at_tasks(&mut self) -> (usize, u16) {
        self.did.borrow_mut().push("look".into());
        (2, 105)
    }

    fn task(&self, number: usize) -> Option<Task<'_>> {
        let screen = Task {
            owner: "gui",
            name: "GuiSrv",
            state: "Blocked",
            priority: 16,
            stack_start: 0x2001_23f0,
            stack: 2_048,
            stack_left: 1_100,
            heap: 5_120,
            time: 123,
        };
        let card = Task { owner: "storage", name: "StorageSrv", state: "Ready", time: 9, ..screen };
        [screen, card].get(number).copied()
    }
}
