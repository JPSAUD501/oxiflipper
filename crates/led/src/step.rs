// SPDX-License-Identifier: GPL-3.0-only

//! The old messages about apps, with what they carry taken out of the link.

use oxiflipper_design::{Line, Text};
use oxiflipper_link::{Heard, say};
use oxiflipper_protocol::app::{AppButtonPressRequest, AppLoadFileRequest, StartRequest};

use crate::names::App;

/// How long the name of a button can be, as `signal.send` takes it.
const NAME: usize = 32;
/// With these arguments the program that starts an app leads it. With others the app only opens.
const LED: &str = "RPC";

pub(crate) type Button = Text<NAME>;

/// One message about an app, as [`Led::hear`](crate::Led::hear) takes it.
#[derive(Clone, Debug)]
pub struct Step(pub(crate) Asked);

#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant, reason = "it is used at once, and there is no heap to put a path in")]
pub(crate) enum Asked {
    Start(Option<&'static App>, Opens),
    /// Whether an app is in the way of another.
    Status,
    Error,
    /// There is no path where it is longer than any that the device opens.
    Load(Option<Line>),
    /// There is no button where none can have that name or that place.
    Press(Option<Button>),
    /// Pressed and let go at once.
    Tap(Option<Button>),
    Release,
    Data,
    Exit,
}

#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant, reason = "see `Asked`")]
pub(crate) enum Opens {
    Led,
    Itself,
    File(Option<Line>),
}

impl Step {
    /// None for what is about something else.
    pub fn of(heard: &Heard<'_>) -> Option<Self> {
        let button =
            || button(heard.text(AppButtonPressRequest::ARGS), heard.value(AppButtonPressRequest::INDEX).cast_signed());
        Some(Self(match heard.number() {
            say::APP_START => {
                let opens = match heard.text(StartRequest::ARGS) {
                    LED => Opens::Led,
                    "" => Opens::Itself,
                    path => Opens::File(Line::whole(path)),
                };
                Asked::Start(App::named(heard.text(StartRequest::NAME)), opens)
            }
            say::APP_STATUS => Asked::Status,
            say::APP_ERROR => Asked::Error,
            say::APP_LOAD => Asked::Load(Line::whole(heard.text(AppLoadFileRequest::PATH))),
            say::APP_PRESS => Asked::Press(button()),
            say::APP_TAP => Asked::Tap(button()),
            say::APP_RELEASE => Asked::Release,
            say::APP_DATA => Asked::Data,
            say::APP_EXIT => Asked::Exit,
            _ => return None,
        }))
    }
}

/// By its name, or else by its place from 0, which `signal.send` counts from 1.
fn button(name: &str, place: i32) -> Option<Button> {
    if name.is_empty() {
        let place = u32::try_from(place).ok()? + 1;
        return Some(Button::from_format(format_args!("#{place}")));
    }
    Button::whole(name)
}
