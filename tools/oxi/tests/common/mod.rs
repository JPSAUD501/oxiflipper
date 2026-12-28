// SPDX-License-Identifier: GPL-3.0-only

//! A device that runs in the test, and the person who holds it.

#![allow(dead_code, reason = "each test uses a part of it")]

use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::{Mutex, mpsc::Receiver},
    thread,
    time::Duration,
};

use oxiflipper_client::{Device, Error, Keys};
use oxiflipper_oxi::simulate::{Act, Clock, Notice, Simulator};
use serde_json::Value;

/// Longer than anything here takes, so that what never comes fails and does not hang.
pub const LONG: Duration = Duration::from_secs(30);

pub struct Bench {
    pub flipper: Simulator,
    /// What the person saw, and no test looked at yet.
    pub notices: Mutex<Receiver<Notice>>,
    /// Where this computer keeps its secrets, as `OXI_HOME`.
    pub home: PathBuf,
}

impl Bench {
    /// Its clock stands still, so a job goes on only when the test says so.
    pub fn new(name: &str, is_planned: bool) -> Self {
        let (flipper, notices) = Simulator::start(0, is_planned, Clock::ByHand).expect("a free port");
        let home = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = std::fs::remove_dir_all(&home);
        Self { flipper, notices: Mutex::new(notices), home }
    }

    pub fn paired(name: &str, is_planned: bool) -> (Self, Device) {
        let bench = Self::new(name, is_planned);
        let device = bench.device();
        bench.answer(&device, Act::Yes).expect("the person said yes");
        (bench, device)
    }

    pub fn device(&self) -> Device {
        Device::new(self.flipper.address(), Keys::at(self.home.join("keys")))
    }

    /// The person answers the question of a program.
    pub fn answer(&self, device: &Device, answer: Act) -> Result<(), Error> {
        self.answer_as("test", device, answer)
    }

    /// The same, for one that says another name.
    pub fn answer_as(&self, program: &str, device: &Device, answer: Act) -> Result<(), Error> {
        thread::scope(|scope| {
            let asks = scope.spawn(|| device.pair(program, 1234));
            self.sees(|notice| *notice == Notice::Asks { program: program.into(), code: Some(1234) });
            self.flipper.act(answer);
            asks.join().expect("it does not panic")
        })
    }

    /// Waits until the person sees something, and gives it.
    pub fn sees(&self, is_it: impl Fn(&Notice) -> bool) -> Notice {
        loop {
            let notices = self.notices.lock().expect("one test uses it");
            let notice = notices.recv_timeout(LONG).expect("the person sees it");
            if is_it(&notice) {
                return notice;
            }
        }
    }
}

/// The program itself, as somebody types it.
pub fn oxi(bench: &Bench, arguments: &[&str]) -> Output {
    oxi_in(bench, Path::new("."), arguments)
}

pub fn oxi_in(bench: &Bench, folder: &Path, arguments: &[&str]) -> Output {
    program(bench).current_dir(folder).args(arguments).output().expect("it runs")
}

pub fn program(bench: &Bench) -> Command {
    let mut program = Command::new(env!("CARGO_BIN_EXE_oxi"));
    program.env("OXI_HOME", &bench.home).env("OXI_DEVICE", bench.flipper.address().to_string());
    program
}

/// The exit code, and what it says to a program.
pub fn json_of(bench: &Bench, arguments: &[&str]) -> (Option<i32>, Value) {
    let output = oxi(bench, &[&["--json"], arguments].concat());
    let said = serde_json::from_slice(&output.stdout);
    (output.status.code(), said.unwrap_or_else(|error| panic!("{error}: {output:?}")))
}
