// SPDX-License-Identifier: GPL-3.0-only

//! What a script finds on the device: the names of its functions and modules. What they do is in [`life`](super::life) and
//! [`gui`](super::gui).

use oxiflipper_design::Icon;
use oxiflipper_script::{Choice, ClassId, Classes, Member};

use super::checks::Check;
use super::devices::Which;
use super::things::things;

#[derive(Clone, Copy)]
pub enum Call {
    Print,
    /// The same with a mark before each line.
    Warn,
    /// Only a computer reads it.
    Log,
    Delay,
    Load,
    Require,
    /// Stops the script when it does not fit.
    CheckVersion,
    DoesVersionFit,
    HowVersionFits,
    CheckFeatures,
    HasFeatures,

    Subscribe,
    Run,
    Stop,
    Timer,
    Queue,
    Send,
    Cancel,

    SwitchTo,
    SendTo,
    SendCustom,
    Make,
    MakeWith,
    Set,
    AddChild,
    ResetChildren,
    SetChildren,
    GetBuiltin,
    LoadPicture,
    PickFile,

    Name,
    Language,
    Model,
    Charge,

    Math(fn(f64) -> f64),
    MathOfTwo(fn(f64, f64) -> f64),
    IsEqual,
    Random,

    /// This function of this class of it.
    Device(Which, u8, u8),
    Check(Check),

    /// The next line that the person types, and what came of it: see [`CONSOLE`].
    NextLine,
    SaidLine,
    WrongLine,
}

things! {
    Call, Classes::FIRST;
    /// What is there without a module.
    #[expect(dead_code, reason = "a script has the first class without anybody giving it")]
    Global {
        "print": Call::Print,
        "delay": Call::Delay,
        "load": Call::Load,
        "require": Call::Require,
        "checkSdkCompatibility": Call::CheckVersion,
        "isSdkCompatible": Call::DoesVersionFit,
        "sdkCompatibilityStatus": Call::HowVersionFits,
        "checkSdkFeatures": Call::CheckFeatures,
        "doesSdkSupport": Call::HasFeatures,
    }
    Console {
        "log": Call::Log,
        "info": Call::Log,
        "debug": Call::Log,
        "warn": Call::Warn,
        "error": Call::Warn,
    }
    EventLoop {
        "subscribe": Call::Subscribe,
        "run": Call::Run,
        "stop": Call::Stop,
        "timer": Call::Timer,
        "queue": Call::Queue,
    }
    Subscription { "cancel": Call::Cancel, }
    /// Something that can happen, which a script subscribes to.
    Source true {}
    Queue { "send": Call::Send, }
    Gui {}
    Dispatcher { "switchTo": Call::SwitchTo, "sendTo": Call::SendTo, "sendCustom": Call::SendCustom, }
    /// A module that makes screens. Its number is their [`Sort`].
    Factory { "make": Call::Make, "makeWith": Call::MakeWith, }
    View true {
        "set": Call::Set,
        "addChild": Call::AddChild,
        "resetChildren": Call::ResetChildren,
        "setChildren": Call::SetChildren,
    }
    Pictures { "getBuiltin": Call::GetBuiltin, "loadFxbm": Call::LoadPicture, }
    Picture true {}
    Picker { "pickFile": Call::PickFile, }
    Math {
        "isEqual": Call::IsEqual,
        "abs": Call::Math(libm::fabs),
        "acos": Call::Math(libm::acos),
        "acosh": Call::Math(libm::acosh),
        "asin": Call::Math(libm::asin),
        "asinh": Call::Math(libm::asinh),
        "atan": Call::Math(libm::atan),
        "atan2": Call::MathOfTwo(libm::atan2),
        "atanh": Call::Math(libm::atanh),
        "cbrt": Call::Math(libm::cbrt),
        "ceil": Call::Math(libm::ceil),
        "clz32": Call::Math(|number| f64::from((number as i64 as u32).leading_zeros())),
        "cos": Call::Math(libm::cos),
        "exp": Call::Math(libm::exp),
        "floor": Call::Math(libm::floor),
        "log": Call::Math(libm::log),
        "max": Call::MathOfTwo(f64::max),
        "min": Call::MathOfTwo(f64::min),
        "pow": Call::MathOfTwo(libm::pow),
        "random": Call::Random,
        "sign": Call::Math(|number| if number == 0.0 || number.is_nan() { number } else { number.signum() }),
        "sin": Call::Math(libm::sin),
        "sqrt": Call::Math(libm::sqrt),
        "trunc": Call::Math(libm::trunc),
        ;
        "PI" = Member::Number(core::f64::consts::PI),
        "E" = Member::Number(core::f64::consts::E),
        "EPSILON" = Member::Number(f64::EPSILON),
    }
    Flipper {
        "getModel": Call::Model,
        "getName": Call::Name,
        "getLanguage": Call::Language,
        "getBatteryCharge": Call::Charge,
        ;
        // Scripts ask for it to know what they can use, and that is what Momentum has.
        "firmwareVendor" = Member::Text("momentum"),
        "firmwareName" = Member::Text("Oxiflipper"),
    }
    Tests {
        "fail": Call::Check(Check::Fail),
        "assert_eq": Call::Check(Check::IsEqual),
        "assert_float_close": Call::Check(Check::IsClose),
    }
    /// Who types the lines of "Try code".
    Prompt { "next": Call::NextLine, "said": Call::SaidLine, "wrong": Call::WrongLine, }
}

/// The function of a class that the engine says was called.
pub fn call(class: ClassId, item: u8) -> Option<Call> {
    if let Some((which, class)) = Which::of(class) {
        return Some(Call::Device(which, class, item));
    }
    find(Classes::FIRST.places_to(class)?, item)
}

/// What runs the lines that a person types, one after the other. Each of them is a file of its own, whose value is what
/// `next` gives. What goes wrong in one is caught here, so the names of the ones before stay.
pub const CONSOLE: &str = "\
(function (lines) {
    for (;;) {
        try {
            lines.said(lines.next());
        } catch (error) {
            lines.wrong(error);
        }
    }
});";

/// What a script gets with `require`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Module {
    EventLoop,
    Gui,
    Views(Sort),
    Pictures,
    Picker,
    Math,
    Flipper,
    Tests,
    Device(Which),
}

/// The name of a module as this firmware says it. The tools for scripts write it with the package that it is in.
pub fn plain(name: &str) -> &str {
    let packages = ["oxiflipper/", "@flipperdevices/fz-sdk/", "@next-flip/fz-sdk-mntm/"];
    packages.into_iter().find_map(|package| name.strip_prefix(package)).unwrap_or(name)
}

impl Module {
    /// How many there are, with one for all of the views.
    pub const COUNT: usize = 7 + Sort::ALL.len() + Which::ALL.len();

    pub fn find(name: &str) -> Option<Self> {
        Some(match name {
            "event_loop" => Self::EventLoop,
            "gui" => Self::Gui,
            "gui/icon" => Self::Pictures,
            "gui/file_picker" => Self::Picker,
            "math" => Self::Math,
            "flipper" => Self::Flipper,
            "tests" => Self::Tests,
            _ => match name.strip_prefix("gui/") {
                Some(view) => Self::Views(Sort::ALL.into_iter().find(|sort| sort.traits().name == view)?),
                None => Self::Device(Which::find(name)?),
            },
        })
    }

    pub const fn index(self) -> usize {
        match self {
            Self::EventLoop => 0,
            Self::Gui => 1,
            Self::Pictures => 2,
            Self::Picker => 3,
            Self::Math => 4,
            Self::Flipper => 5,
            Self::Tests => 6,
            Self::Views(sort) => 7 + sort as usize,
            Self::Device(which) => 7 + Sort::ALL.len() + which as usize,
        }
    }
}

/// A kind of screen that a script can make.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Loading,
    Empty,
    Submenu,
    Menu,
    Buttons,
    Values,
    Text,
    Bytes,
    Number,
    Page,
    Question,
    Popup,
    Widget,
    Panel,
}

/// What a kind of screen has.
pub struct Traits {
    pub name: &'static str,
    /// The member that says what the person did on it.
    pub hears: Option<&'static str>,
    pub properties: &'static [(&'static str, Is)],
    /// The names that a thing on it can have, or none when it is only a text. Without this it has no things.
    pub children: Option<&'static [&'static str]>,
}

/// What a property has to be.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Is {
    Text,
    Number,
    Flag,
    /// "text" or "hex".
    Font,
    /// "start" or "end".
    Focus,
    Length,
    Data,
}

impl Sort {
    pub const ALL: [Self; 14] = [
        Self::Loading,
        Self::Empty,
        Self::Submenu,
        Self::Menu,
        Self::Buttons,
        Self::Values,
        Self::Text,
        Self::Bytes,
        Self::Number,
        Self::Page,
        Self::Question,
        Self::Popup,
        Self::Widget,
        Self::Panel,
    ];

    pub const fn traits(self) -> &'static Traits {
        const fn of(name: &'static str) -> Traits {
            Traits { name, hears: None, properties: &[], children: None }
        }
        const HEADER: (&str, Is) = ("header", Is::Text);
        match self {
            Self::Loading => &const { of("loading") },
            Self::Empty => &const { of("empty_screen") },
            Self::Submenu => {
                &const { Traits { hears: Some("chosen"), properties: &[HEADER], children: Some(&[]), ..of("submenu") } }
            }
            Self::Menu => &const { Traits { hears: Some("chosen"), children: Some(&["icon", "label"]), ..of("menu") } },
            Self::Buttons => {
                &const {
                    let children = Some(["type", "label"].as_slice());
                    Traits { hears: Some("input"), properties: &[HEADER], children, ..of("button_menu") }
                }
            }
            Self::Values => {
                &const {
                    let children = Some(["label", "variants", "defaultSelected"].as_slice());
                    Traits { hears: Some("valueUpdate"), children, ..of("vi_list") }
                }
            }
            Self::Text => {
                &const {
                    Traits {
                        hears: Some("input"),
                        properties: &[
                            HEADER,
                            ("minLength", Is::Number),
                            ("maxLength", Is::Number),
                            ("defaultText", Is::Text),
                            ("defaultTextClear", Is::Flag),
                            ("illegalSymbols", Is::Flag),
                        ],
                        ..of("text_input")
                    }
                }
            }
            Self::Bytes => {
                &const {
                    let properties = &[HEADER, ("length", Is::Length), ("defaultData", Is::Data)];
                    Traits { hears: Some("input"), properties, ..of("byte_input") }
                }
            }
            Self::Number => {
                &const {
                    Traits {
                        hears: Some("input"),
                        properties: &[
                            HEADER,
                            ("minValue", Is::Number),
                            ("maxValue", Is::Number),
                            ("defaultValue", Is::Number),
                        ],
                        ..of("number_input")
                    }
                }
            }
            Self::Page => {
                &const {
                    let properties = &[("text", Is::Text), ("font", Is::Font), ("focus", Is::Focus)];
                    Traits { properties, ..of("text_box") }
                }
            }
            Self::Question => {
                &const {
                    Traits {
                        hears: Some("input"),
                        properties: &[
                            HEADER,
                            ("text", Is::Text),
                            ("left", Is::Text),
                            ("center", Is::Text),
                            ("right", Is::Text),
                        ],
                        ..of("dialog")
                    }
                }
            }
            Self::Popup => {
                &const {
                    let properties = &[HEADER, ("text", Is::Text), ("timeout", Is::Number)];
                    Traits { hears: Some("timeout"), properties, ..of("popup") }
                }
            }
            Self::Widget => {
                &const {
                    let children = Some(
                        [
                            "element",
                            "x",
                            "y",
                            "w",
                            "h",
                            "x1",
                            "y1",
                            "x2",
                            "y2",
                            "align",
                            "font",
                            "text",
                            "button",
                            "iconData",
                            "radius",
                            "fill",
                            "stripToDots",
                        ]
                        .as_slice(),
                    );
                    Traits { hears: Some("button"), children, ..of("widget") }
                }
            }
            Self::Panel => {
                &const {
                    let children = Some(
                        ["type", "x", "y", "matrixX", "matrixY", "icon", "iconSelected", "font", "text"].as_slice(),
                    );
                    let properties = &[("matrixSizeX", Is::Number), ("matrixSizeY", Is::Number)];
                    Traits { hears: Some("input"), properties, children, ..of("button_panel") }
                }
            }
        }
    }
}

/// How often a timer fires.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Often {
    Once,
    Again,
}

impl Choice for Often {
    const CHOICES: &'static [(&'static str, Self)] = &[("oneshot", Self::Once), ("periodic", Self::Again)];
}

/// Where the screens of a script are: over the page with what it printed, or under it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Front,
    Back,
}

impl Choice for Side {
    const CHOICES: &'static [(&'static str, Self)] = &[("front", Self::Front), ("back", Self::Back)];
}

/// What a script can ask for by a name of its own, and the module that has it. Whoever brings one of the modules brings all
/// that is told of it here, or takes the line away. `ffi` is not here: a script reaches nothing but what it is given.
const FEATURES: &[(&str, &str)] = &[
    ("baseline", "gui"),
    ("gpio-pwm", "gpio"),
    ("gui-widget", "gui/widget"),
    ("serial-framing", "serial"),
    ("gui-widget-extras", "gui/widget"),
    ("blebeacon", "blebeacon"),
    ("i2c", "i2c"),
    ("spi", "spi"),
    ("subghz", "subghz"),
    ("usbdisk", "usbdisk"),
    ("vgm", "vgm"),
    ("gui-textinput-illegalsymbols", "gui/text_input"),
    ("storage-virtual", "storage"),
    ("usbdisk-createimage", "usbdisk"),
    ("badusb-mouse", "badusb"),
    ("notification-custom", "notification"),
];

/// Whether a script can use this. It can when `require` gives the module that has it, and at no other time.
pub fn has_feature(name: &[u8]) -> bool {
    let module = FEATURES.iter().find(|one| one.0.as_bytes() == name).and_then(|one| Module::find(one.1));
    module.is_some_and(|module| !matches!(module, Module::Device(which) if !which.is_here()))
}

/// Ours in the place of Momentum's pictures: the one that means the same, in the size that the script expects.
pub const PICTURES: &[(&str, Icon, u8, u8)] = &[
    ("125_10px", Icon::Fob, 10, 10),
    ("Apps_10px", Icon::All, 10, 10),
    ("badusb_10px", Icon::Keyboard, 10, 10),
    ("ble_10px", Icon::Bluetooth, 10, 10),
    ("Ble_connected_15x15", Icon::Bluetooth, 15, 15),
    ("blue_19x20", Icon::Light, 19, 20),
    ("blue_hover_19x20", Icon::Light, 19, 20),
    ("check_big_20x17", Icon::Check, 20, 17),
    ("Clock_18x18", Icon::Clock, 18, 18),
    ("Connected_62x31", Icon::Usb, 62, 31),
    ("cool_30x51", Icon::Air, 30, 51),
    ("dir_10px", Icon::Folder, 10, 10),
    ("dolph_cry_49x54", Icon::Dolphin, 49, 54),
    ("DolphinDone_80x58", Icon::Dolphin, 80, 58),
    ("DolphinMafia_119x62", Icon::Dolphin, 119, 62),
    ("DolphinReadingSuccess_59x63", Icon::Dolphin, 59, 63),
    ("DolphinSaved_92x58", Icon::Dolphin, 92, 58),
    ("DolphinSuccess_91x55", Icon::Dolphin, 91, 55),
    ("DolphinWait_59x54", Icon::Dolphin, 59, 54),
    ("Error_18x18", Icon::Cross, 18, 18),
    ("Error_62x31", Icon::Cross, 62, 31),
    ("exit_19x20", Icon::Cross, 19, 20),
    ("exit_hover_19x20", Icon::Cross, 19, 20),
    ("file_10px", Icon::File, 10, 10),
    ("floppydisk_10px", Icon::Disk, 10, 10),
    ("green_19x20", Icon::Light, 19, 20),
    ("green_hover_19x20", Icon::Light, 19, 20),
    ("ibutt_10px", Icon::Contact, 10, 10),
    ("ir_10px", Icon::Remote, 10, 10),
    ("js_script_10px", Icon::Program, 10, 10),
    ("keyboard_10px", Icon::Keyboard, 10, 10),
    ("Left_mouse_icon_9x9", Icon::Mouse, 9, 9),
    ("loading_10px", Icon::Clock, 10, 10),
    ("LoadingHourglass_24x24", Icon::Clock, 24, 24),
    ("Lock_7x8", Icon::Lock, 9, 9),
    ("mode_19x20", Icon::Settings, 19, 20),
    ("mode_hover_19x20", Icon::Settings, 19, 20),
    ("music_10px", Icon::Sound, 10, 10),
    ("Muted_8x8", Icon::Mute, 9, 9),
    ("mute_19x20", Icon::Mute, 19, 20),
    ("mute_hover_19x20", Icon::Mute, 19, 20),
    ("Nfc_10px", Icon::Card, 10, 10),
    ("off_19x20", Icon::Dark, 19, 20),
    ("off_hover_19x20", Icon::Dark, 19, 20),
    ("ok_19x20", Icon::Check, 19, 20),
    ("ok_hover_19x20", Icon::Check, 19, 20),
    ("play_19x20", Icon::Play, 19, 20),
    ("play_hover_19x20", Icon::Play, 19, 20),
    ("plus_19x20", Icon::Plus, 19, 20),
    ("plus_hover_19x20", Icon::Plus, 19, 20),
    ("power_19x20", Icon::Power, 19, 20),
    ("power_hover_19x20", Icon::Power, 19, 20),
    ("red_19x20", Icon::Light, 19, 20),
    ("red_hover_19x20", Icon::Light, 19, 20),
    ("RFIDSmallChip_14x14", Icon::Fob, 14, 14),
    ("Right_mouse_icon_9x9", Icon::Mouse, 9, 9),
    ("rotate_19x20", Icon::Turn, 19, 20),
    ("rotate_hover_19x20", Icon::Turn, 19, 20),
    ("SDcardFail_11x8", Icon::SdCard, 11, 9),
    ("SDcardMounted_11x8", Icon::SdCard, 11, 9),
    ("search_10px", Icon::Read, 10, 10),
    ("settings_10px", Icon::Settings, 10, 10),
    ("Settings_14", Icon::Settings, 14, 14),
    ("Smile_18x18", Icon::Dolphin, 18, 18),
    ("stop_19x20", Icon::Stop, 19, 20),
    ("stop_hover_19x20", Icon::Stop, 19, 20),
    ("sub1_10px", Icon::Radio, 10, 10),
    ("subrem_10px", Icon::Radio, 10, 10),
    ("Temperature_16x16", Icon::Air, 16, 16),
    ("timer_19x20", Icon::Clock, 19, 20),
    ("timer_hover_19x20", Icon::Clock, 19, 20),
    ("u2f_10px", Icon::Key, 10, 10),
    ("unknown_10px", Icon::File, 10, 10),
    ("Unlock_7x8", Icon::Lock, 9, 9),
    ("update_10px", Icon::Update, 10, 10),
    ("Volup_8x6", Icon::Sound, 9, 9),
    ("volup_24x21", Icon::Sound, 24, 21),
    ("volup_hover_24x21", Icon::Sound, 24, 21),
    ("Warning_30x23", Icon::Warning, 30, 23),
    ("WarningDolphin_45x42", Icon::Warning, 45, 42),
    ("white_19x20", Icon::Light, 19, 20),
    ("white_hover_19x20", Icon::Light, 19, 20),
    ("xremote_10px", Icon::Remote, 10, 10),
];
