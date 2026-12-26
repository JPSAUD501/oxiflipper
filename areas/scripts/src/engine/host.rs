// SPDX-License-Identifier: GPL-3.0-only

//! What a script finds on the device: the names of its functions and modules. What they do is in
//! [`calls`](super::calls) and [`gui`](super::gui).

use oxiflipper_design::Icon;
use oxiflipper_script::{Choice, Class, Host, Member};

use crate::work::Refusal;

pub struct Device;

#[derive(Clone, Copy)]
pub enum Call {
    /// With this before each line, or nothing at all when only a computer reads it.
    Print(Option<&'static str>),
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
    SourceGone,

    SwitchTo,
    SendTo,
    SendCustom,
    Make,
    MakeWith,
    Set,
    AddChild,
    ResetChildren,
    SetChildren,
    ViewGone,
    GetBuiltin,
    LoadPicture,
    PictureGone,
    PickFile,

    Name,
    Model,
    Charge,

    Math(fn(f64) -> f64),
    MathOfTwo(fn(f64, f64) -> f64),
    IsEqual,
    Random,
}

/// The things that have members.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Thing {
    Global,
    Console,
    EventLoop,
    Subscription,
    /// Something that can happen, which a script subscribes to.
    Source,
    Queue,
    Gui,
    Dispatcher,
    /// A module that makes screens. Its number is their [`Sort`].
    Factory,
    View,
    Pictures,
    Picture,
    Picker,
    Math,
    Flipper,
}

type Members = &'static [(&'static str, Member<Call>)];

const fn class(name: Thing, members: Members) -> Class<Thing, Call> {
    Class { name, members, dropped: None }
}

/// One whose going the host has to hear of.
const fn owned(name: Thing, members: Members, gone: Call) -> Class<Thing, Call> {
    Class { name, members, dropped: Some(gone) }
}

const fn does(call: Call) -> Member<Call> {
    Member::Function(call)
}

impl Host for Device {
    type Function = Call;
    type Class = Thing;
    type Fault = Refusal;

    const CLASSES: &'static [Class<Thing, Call>] = &[
        class(
            Thing::Global,
            &[
                ("print", does(Call::Print(Some("")))),
                ("delay", does(Call::Delay)),
                ("load", does(Call::Load)),
                ("require", does(Call::Require)),
                ("checkSdkCompatibility", does(Call::CheckVersion)),
                ("isSdkCompatible", does(Call::DoesVersionFit)),
                ("sdkCompatibilityStatus", does(Call::HowVersionFits)),
                ("checkSdkFeatures", does(Call::CheckFeatures)),
                ("doesSdkSupport", does(Call::HasFeatures)),
            ],
        ),
        class(
            Thing::Console,
            &[
                ("log", does(Call::Print(None))),
                ("debug", does(Call::Print(None))),
                ("warn", does(Call::Print(Some("! ")))),
                ("error", does(Call::Print(Some("! ")))),
            ],
        ),
        class(
            Thing::EventLoop,
            &[
                ("subscribe", does(Call::Subscribe)),
                ("run", does(Call::Run)),
                ("stop", does(Call::Stop)),
                ("timer", does(Call::Timer)),
                ("queue", does(Call::Queue)),
            ],
        ),
        class(Thing::Subscription, &[("cancel", does(Call::Cancel))]),
        owned(Thing::Source, &[], Call::SourceGone),
        class(Thing::Queue, &[("send", does(Call::Send))]),
        class(Thing::Gui, &[]),
        class(
            Thing::Dispatcher,
            &[
                ("switchTo", does(Call::SwitchTo)),
                ("sendTo", does(Call::SendTo)),
                ("sendCustom", does(Call::SendCustom)),
            ],
        ),
        class(Thing::Factory, &[("make", does(Call::Make)), ("makeWith", does(Call::MakeWith))]),
        owned(
            Thing::View,
            &[
                ("set", does(Call::Set)),
                ("addChild", does(Call::AddChild)),
                ("resetChildren", does(Call::ResetChildren)),
                ("setChildren", does(Call::SetChildren)),
            ],
            Call::ViewGone,
        ),
        class(Thing::Pictures, &[("getBuiltin", does(Call::GetBuiltin)), ("loadFxbm", does(Call::LoadPicture))]),
        owned(Thing::Picture, &[], Call::PictureGone),
        class(Thing::Picker, &[("pickFile", does(Call::PickFile))]),
        class(
            Thing::Math,
            &[
                ("isEqual", does(Call::IsEqual)),
                ("abs", does(Call::Math(libm::fabs))),
                ("acos", does(Call::Math(libm::acos))),
                ("acosh", does(Call::Math(libm::acosh))),
                ("asin", does(Call::Math(libm::asin))),
                ("asinh", does(Call::Math(libm::asinh))),
                ("atan", does(Call::Math(libm::atan))),
                ("atan2", does(Call::MathOfTwo(libm::atan2))),
                ("atanh", does(Call::Math(libm::atanh))),
                ("cbrt", does(Call::Math(libm::cbrt))),
                ("ceil", does(Call::Math(libm::ceil))),
                ("clz32", does(Call::Math(|number| f64::from((number as i64 as u32).leading_zeros())))),
                ("cos", does(Call::Math(libm::cos))),
                ("exp", does(Call::Math(libm::exp))),
                ("floor", does(Call::Math(libm::floor))),
                ("log", does(Call::Math(libm::log))),
                ("max", does(Call::MathOfTwo(f64::max))),
                ("min", does(Call::MathOfTwo(f64::min))),
                ("pow", does(Call::MathOfTwo(libm::pow))),
                ("random", does(Call::Random)),
                (
                    "sign",
                    does(Call::Math(|number| if number == 0.0 || number.is_nan() { number } else { number.signum() })),
                ),
                ("sin", does(Call::Math(libm::sin))),
                ("sqrt", does(Call::Math(libm::sqrt))),
                ("trunc", does(Call::Math(libm::trunc))),
                ("PI", Member::Number(core::f64::consts::PI)),
                ("E", Member::Number(core::f64::consts::E)),
                ("EPSILON", Member::Number(f64::EPSILON)),
            ],
        ),
        class(
            Thing::Flipper,
            &[
                ("getModel", does(Call::Model)),
                ("getName", does(Call::Name)),
                ("getBatteryCharge", does(Call::Charge)),
                // Scripts ask for it to know what they can use, and that is what Momentum has.
                ("firmwareVendor", Member::Text("momentum")),
                ("firmwareName", Member::Text("Oxiflipper")),
            ],
        ),
    ];
}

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
    /// Momentum has it, and nothing here does what it needs yet.
    Later,
}

/// The name of a module as this firmware says it. The tools for scripts write it with the package that it is in.
pub fn plain(name: &str) -> &str {
    name.strip_prefix("@flipperdevices/fz-sdk/").unwrap_or(name)
}

impl Module {
    /// How many there are, with one for all of the views.
    pub const COUNT: usize = 6 + Sort::ALL.len();

    pub fn find(name: &str) -> Option<Self> {
        Some(match name {
            "event_loop" => Self::EventLoop,
            "gui" => Self::Gui,
            "gui/icon" => Self::Pictures,
            "gui/file_picker" => Self::Picker,
            "math" => Self::Math,
            "flipper" => Self::Flipper,
            "badusb" | "blebeacon" | "gpio" | "i2c" | "notification" | "serial" | "spi" | "storage" | "subghz"
            | "usbdisk" | "vgm" => Self::Later,
            _ => {
                let view = name.strip_prefix("gui/")?;
                Self::Views(Sort::ALL.into_iter().find(|sort| sort.traits().name == view)?)
            }
        })
    }

    pub const fn index(self) -> usize {
        match self {
            Self::EventLoop => 0,
            Self::Gui => 1,
            Self::Pictures => 2,
            Self::Picker => 3,
            Self::Math => 4,
            Self::Flipper | Self::Later => 5,
            Self::Views(sort) => 6 + sort as usize,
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

/// What of Momentum's own a script can count on. `ffi` is not here: a script reaches nothing but what it is given.
pub const FEATURES: &[&str] = &[
    "baseline",
    "gpio-pwm",
    "gui-widget",
    "serial-framing",
    "gui-widget-extras",
    "blebeacon",
    "i2c",
    "spi",
    "subghz",
    "usbdisk",
    "vgm",
    "gui-textinput-illegalsymbols",
    "storage-virtual",
    "usbdisk-createimage",
];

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
