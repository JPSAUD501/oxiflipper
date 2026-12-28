// SPDX-License-Identifier: GPL-3.0-only

//! The radio of the second core for the command `bt`, from the owner of the roles. It has it only while a test goes on.
//! When that ends the owner gives it back, and the phones find the device again by themselves.

use embassy_time::{Duration, with_timeout};
use oxiflipper_bluetooth::Power;
use oxiflipper_device::bluetooth::{Bluetooth, NotTested, Test, Version};
use oxiflipper_firmware_modules::{Begun, Tests};
use oxiflipper_second_core::{Channel, Kind, Pattern, Speed, Test as Trial, Use};

use super::waits::{Place, largest, size_of_wait};
use crate::{
    arena::Arena,
    bluetooth::{Order, State},
    calendar,
    platform::roles::{Hold, Roles, Standing},
};

/// The name that whoever wants the radio meanwhile reads.
const WHO: &str = "Command line";
/// The second core starts over for each role, and it may have to end a session before.
const READY_WITHIN: Duration = Duration::from_secs(10);
/// Longer than the second core has for a command.
const ANSWERED_WITHIN: Duration = Duration::from_secs(6);

pub struct Tester {
    roles: &'static Roles,
    hold: Option<Hold<'static>>,
    /// Whether the test that goes on counts packets.
    counts: bool,
    strength: Option<i16>,
}

impl Tester {
    pub const fn new(roles: &'static Roles) -> Self {
        Self { roles, hold: None, counts: false, strength: None }
    }

    /// Takes the radio, and waits until the second core is ready for a test.
    async fn take(&mut self) -> Result<(), NotTested> {
        let hold = self.roles.take(WHO, Use::Tests, false).map_err(|_| NotTested::InUse)?;
        let hold = self.hold.insert(hold);
        let ready = async {
            let mut standing = hold.standing();
            while matches!(standing, Standing::Waits | Standing::Has(State::Starting | State::Resting)) {
                standing = hold.changed(standing).await;
            }
            standing
        };
        match with_timeout(READY_WITHIN, ready).await {
            Ok(Standing::Has(State::Broken(_))) | Err(_) => Err(NotTested::NotReady),
            Ok(Standing::Lost) => Err(NotTested::InUse),
            Ok(_) => Ok(()),
        }
    }
}

impl Bluetooth for Tester {
    fn can_test(&self) -> bool {
        let stack = self.roles.bluetooth().found().and_then(|found| found.stack);
        calendar::system().is_debug() && stack.is_some_and(|stack| stack.kind == Kind::Full)
    }

    async fn version(&mut self) -> Option<Version> {
        let bluetooth = self.roles.bluetooth();
        let is_at_rest = matches!(bluetooth.now(), State::Resting);
        // It only answers while it has a role.
        if is_at_rest && self.take().await.is_err() {
            self.hold = None;
            return None;
        }
        bluetooth.version.reset();
        let answer = async {
            bluetooth.order(Order::Version).await;
            bluetooth.version.wait().await
        };
        let version = with_timeout(ANSWERED_WITHIN, answer).await.ok();
        if is_at_rest {
            self.hold = None;
        }
        let version = version?;
        Some(Version {
            status: version.status,
            hci: version.hci,
            hci_revision: version.hci_revision,
            link: version.link,
            maker: version.maker,
            link_revision: version.link_revision,
        })
    }

    fn has_company(&self) -> bool {
        self.roles.bluetooth().now().device().is_some()
    }

    async fn begin(&mut self, test: Test) -> Result<(), NotTested> {
        // The words were looked at before, and with others there is no such test.
        let trial = trial(test).ok_or(NotTested::NotReady)?;
        if let Err(why) = self.take().await {
            self.hold = None;
            return Err(why);
        }
        self.counts = matches!(test, Test::SendPackets { .. } | Test::HearPackets { .. });
        self.strength = None;
        let bluetooth = self.roles.bluetooth();
        bluetooth.strength.reset();
        bluetooth.count.reset();
        bluetooth.order(Order::Test(Some(trial))).await;
        Ok(())
    }

    fn goes_on(&self) -> bool {
        self.hold.as_ref().is_some_and(|hold| matches!(hold.standing(), Standing::Has(State::Alone(_))))
    }

    fn strength(&mut self) -> Option<i32> {
        self.strength = self.roles.bluetooth().strength.try_take().or(self.strength);
        self.strength.map(|dbm| i32::from(dbm) * 10)
    }

    async fn end(&mut self) -> u32 {
        let mut count = 0;
        if self.goes_on() {
            let bluetooth = self.roles.bluetooth();
            let ending = async {
                bluetooth.order(Order::Test(None)).await;
                if self.counts { bluetooth.count.wait().await } else { 0 }
            };
            count = with_timeout(ANSWERED_WITHIN, ending).await.unwrap_or(0);
        }
        self.hold = None;
        count
    }
}

/// The same for the commands of the cable, whose code comes from the SD card.
pub struct Testing<'b> {
    tester: &'b mut Tester,
    place: Place<'b, ROOM>,
}

impl<'b> Testing<'b> {
    /// None when there is no memory for a wait.
    pub fn new(tester: &'b mut Tester, arena: &'b Arena) -> Option<Self> {
        Some(Self { tester, place: Place::new(arena)? })
    }
}

impl Tests for Testing<'_> {
    fn can_test(&self) -> bool {
        self.tester.can_test()
    }

    fn version(&mut self) -> Begun<'_, Option<Version>> {
        let Self { tester, place } = self;
        place.begin(|| version(tester, ()))
    }

    fn has_company(&self) -> bool {
        self.tester.has_company()
    }

    fn begin(&mut self, test: Test) -> Begun<'_, Result<(), NotTested>> {
        let Self { tester, place } = self;
        place.begin(|| begin(tester, test))
    }

    fn goes_on(&self) -> bool {
        self.tester.goes_on()
    }

    fn strength(&mut self) -> Option<i32> {
        self.tester.strength()
    }

    fn end(&mut self) -> Begun<'_, u32> {
        let Self { tester, place } = self;
        place.begin(|| end(tester, ()))
    }
}

/// What the largest of the three waits takes.
const ROOM: usize = largest(&[size_of_wait(version), size_of_wait(begin), size_of_wait(end)]);

async fn version(tester: &mut Tester, (): ()) -> Option<Version> {
    tester.version().await
}

async fn begin(tester: &mut Tester, test: Test) -> Result<(), NotTested> {
    tester.begin(test).await
}

async fn end(tester: &mut Tester, (): ()) -> u32 {
    tester.end().await
}

fn trial(test: Test) -> Option<Trial> {
    Some(match test {
        Test::SendTone { channel, power } => {
            Trial::Carrier { channel: Channel::new(channel)?, power: Power::up_to_dbm(i8::try_from(power).ok()?) }
        }
        Test::HearTone { channel } => Trial::Strength { channel: Channel::new(channel)? },
        Test::SendPackets { channel, pattern, megabits } => Trial::Send {
            channel: Channel::new(channel)?,
            pattern: match pattern {
                0 => Pattern::Random,
                1 => Pattern::FourAndFour,
                2 => Pattern::OneAndOne,
                3 => Pattern::RandomLong,
                4 => Pattern::Ones,
                5 => Pattern::Zeros,
                _ => return None,
            },
            speed: speed(megabits)?,
        },
        Test::HearPackets { channel, megabits } => {
            Trial::Listen { channel: Channel::new(channel)?, speed: speed(megabits)? }
        }
    })
}

const fn speed(megabits: u8) -> Option<Speed> {
    match megabits {
        1 => Some(Speed::OneMegabit),
        2 => Some(Speed::TwoMegabits),
        _ => None,
    }
}
