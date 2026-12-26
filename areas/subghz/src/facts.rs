// SPDX-License-Identifier: GPL-3.0-only

//! What a code says about its remote, in words.

use core::fmt::Write as _;

use oxiflipper_design::Text;
use oxiflipper_ports::codes::{
    Action, Alert, Channel, Code, Device, Event, Fact, Model, PinKey, State, Switch, Switches,
};
use oxiflipper_ui::{Both, Language};

use crate::words;

pub(crate) type Value = Text<48>;

const YES: Both = Both("Yes", "Sim");
const NO: Both = Both("No", "Não");

pub(crate) const fn yes(is_so: bool) -> Both {
    if is_so { YES } else { NO }
}

/// The name of the row, and what is in it. The code is the one that the fact is about.
pub(crate) fn row(fact: Fact, code: &Code, language: Language) -> (Both, Value) {
    let hex = |number: u64| Value::from_format(format_args!("{number:X}"));
    let number = |number: u32| Value::from_format(format_args!("{number}"));
    let say = |words: Both| Value::of(words.of(language));
    let known = |known: Option<Value>| known.unwrap_or_else(|| say(words::UNKNOWN));
    match fact {
        Fact::Model(model) => (Both("Model", "Modelo"), Value::of(self::model(model))),
        Fact::Serial(serial) => (Both("Serial", "Série"), hex(serial.get())),
        Fact::PrintedSerial(serial) => (Both("Printed", "Impresso"), number(serial)),
        Fact::Button(button, does) => {
            let value = match does {
                Some(action) => {
                    let words = self::action(action);
                    match action {
                        Action::Key(key) => {
                            Value::from_format(format_args!("{button:X}, {} {key}", words.of(language)))
                        }
                        _ => Value::from_format(format_args!("{button:X}, {}", words.of(language))),
                    }
                }
                None => hex(button.into()),
            };
            (Both("Button", "Botão"), value)
        }
        Fact::Buttons(buttons) => {
            let mut value = Value::default();
            for button in (0..8).filter(|button| buttons & 1 << button != 0) {
                let comma = if value.as_str().is_empty() { "" } else { ", " };
                let _ = write!(value, "{comma}{}", button + 1);
            }
            (Both("Buttons", "Botões"), value)
        }
        Fact::Counter(counter) => (words::COUNTER, Value::from_format(format_args!("{counter:04X}"))),
        Fact::Held(held) => (Both("Held for", "Segurado"), number(held)),
        Fact::Maker => (Both("Maker", "Fabricante"), known(code.known_maker().map(|name| Value::of(name.as_str())))),
        Fact::Seed(seed) => {
            let seed = seed.map(|seed| Value::from_format(format_args!("{seed:08X}")));
            (Both("Seed", "Semente"), known(seed))
        }
        Fact::Fixed(part) => (Both("Fixed part", "Parte fixa"), hex(part.into())),
        Fact::Hopping(part) => (Both("Moving part", "Parte móvel"), hex(part.into())),
        Fact::Switches(all) => (Both("Switches", "Chaves"), switches(all)),
        Fact::FactorySwitches(all) => (Both("Factory", "De fábrica"), switches(all)),
        Fact::Pulse(pulse) => (Both("Pulse", "Pulso"), Value::from_format(format_args!("{pulse} µs"))),
        Fact::Guard(guard) => (Both("Pause", "Pausa"), number(guard.into())),
        Fact::Checksum(sum, is_right) => {
            let value = match is_right {
                Some(is_right) => {
                    let words = if is_right { Both("right", "certa") } else { Both("wrong", "errada") };
                    Value::from_format(format_args!("{sum:X}, {}", words.of(language)))
                }
                None => hex(sum.into()),
            };
            (Both("Check", "Verificação"), value)
        }
        Fact::Channel(channel) => {
            let value = match channel {
                Channel::Number(channel) => number(channel.into()),
                Channel::Letter(letter) => {
                    Value::from_format(format_args!("{}", char::from(b'A'.saturating_add(letter))))
                }
                Channel::Single => say(Both("Only one", "Só um")),
                Channel::All => say(Both("All", "Todos")),
            };
            (Both("Channel", "Canal"), value)
        }
        Fact::Dim(percent) => (Both("Brightness", "Brilho"), Value::from_format(format_args!("{percent}%"))),
        Fact::Facility(facility) => (Both("Site", "Local"), number(facility.into())),
        Fact::Kind(kind) => (Both("Kind", "Classe"), hex(kind.into())),
        Fact::Command(command) => (Both("Command", "Comando"), hex(command.into())),
        Fact::Device(device) => {
            let value = match device {
                Device::Door => say(Both("Door", "Porta")),
                Device::Motion => say(Both("Motion", "Movimento")),
                Device::Smoke => say(Both("Smoke", "Fumaça")),
                Device::Doorbell => say(Both("Doorbell", "Campainha")),
                Device::Remote(remote) => {
                    Value::from_format(format_args!("{} {remote}", Both("Remote", "Controle").of(language)))
                }
            };
            (Both("Device", "Aparelho"), value)
        }
        Fact::Event(event) => (Both("Says", "Diz"), self::event(event, language)),
        Fact::State(state, is_so) => (self::state(state), say(yes(is_so))),
        Fact::Alert(alert) => {
            let words = match alert {
                Alert::Normal => Both("Normal", "Normal"),
                Alert::High => Both("High", "Alto"),
                Alert::Full => Both("Full", "Total"),
            };
            (Both("Alert", "Alerta"), say(words))
        }
        Fact::Pin(pin) => (Both("Number", "Senha"), Value::from_format(format_args!("{pin:04}"))),
        Fact::PinKey(key) => {
            let key = match key {
                PinKey::Enter => "Enter",
                PinKey::Hash => "#",
                PinKey::Star => "*",
            };
            (Both("Key", "Tecla"), Value::of(key))
        }
        Fact::Identity([one, other]) => {
            (Both("Identity", "Identidade"), Value::from_format(format_args!("{one}, {other}")))
        }
        Fact::Programming => (Both("It teaches", "Cadastra"), say(YES)),
    }
}

/// The first switch first: 1 is on, 0 is off, and a dash is in the middle.
fn switches(all: Switches) -> Value {
    let mut value = Value::default();
    for at in 0..all.count {
        value.push(match all.position(at) {
            Some(Switch::On) => '1',
            Some(Switch::Off) => '0',
            Some(Switch::Middle) => '-',
            None => '?',
        });
    }
    value
}

const fn model(model: Model) -> &'static str {
    match model {
        Model::Prastel => "Prastel",
        Model::Airforce => "Airforce",
        Model::NiceOne => "Nice One",
        Model::MagicCodeStatic => "Magic Code Static",
        Model::MagicCodeDynamic => "Magic Code Dynamic",
        Model::MagicCodePro => "Magic Code Pro",
        Model::MagicCodeResponse => "Magic Code Response",
        Model::MagicCodeProResponse => "Magic Code Pro Response",
        Model::MagicarResponse => "Magicar Response",
    }
}

const fn action(action: Action) -> Both {
    match action {
        Action::On => Both("On", "Ligar"),
        Action::Off => Both("Off", "Desligar"),
        Action::OnOff => Both("On/Off", "Liga/Desliga"),
        Action::Bright => Both("Brighter", "Mais luz"),
        Action::Dim => Both("Dimmer", "Menos luz"),
        Action::Up => Both("Up", "Subir"),
        Action::UpShort => Both("Up, short", "Subir, curto"),
        Action::UpLong => Both("Up, long", "Subir, longo"),
        Action::Down => Both("Down", "Descer"),
        Action::DownShort => Both("Down, short", "Descer, curto"),
        Action::DownLong => Both("Down, long", "Descer, longo"),
        Action::Stop => Both("Stop", "Parar"),
        Action::UpDown => Both("Up + Down", "Subir + Descer"),
        Action::UpStop => Both("Up + Stop", "Subir + Parar"),
        Action::DownStop => Both("Down + Stop", "Descer + Parar"),
        Action::My => Both("My place", "Posição minha"),
        Action::MyUp => Both("My + Up", "Minha + Subir"),
        Action::MyDown => Both("My + Down", "Minha + Descer"),
        Action::Sun => Both("Sun", "Sol"),
        Action::SunWind => Both("Sun + Wind", "Sol + Vento"),
        Action::Wind => Both("Wind", "Vento"),
        Action::Program => Both("Teach", "Cadastrar"),
        Action::Key(_) => Both("Key", "Tecla"),
        Action::Left => Both("Left", "Esquerda"),
        Action::Middle => Both("Middle", "Meio"),
        Action::Right => Both("Right", "Direita"),
        Action::Mode => Both("Mode", "Modo"),
        Action::Hold => Both("Hold", "Segurar"),
        Action::Arm => Both("Arm", "Armar"),
        Action::Disarm => Both("Disarm", "Desarmar"),
        Action::Alarm => Both("Alarm", "Alarme"),
        Action::Ring => Both("Ring", "Tocar"),
        Action::RingOrAlarm => Both("Ring or alarm", "Tocar ou alarme"),
        Action::Settings => Both("Settings", "Ajustes"),
        Action::LeaveSettings => Both("Leave settings", "Sair dos ajustes"),
        Action::SetRingtone => Both("Set ringtone", "Escolher toque"),
        Action::SetVolume => Both("Set volume", "Ajustar volume"),
        Action::SetVibration => Both("Set vibration", "Ajustar vibração"),
    }
}

fn event(event: Event, language: Language) -> Value {
    let words = match event {
        Event::Sealed => Both("Sealed", "Lacrado"),
        Event::Alarm => Both("Alarm", "Alarme"),
        Event::Tamper => Both("Tampered", "Violado"),
        Event::AlarmAndTamper => Both("Alarm, tampered", "Alarme, violado"),
        Event::Reset => Both("Reset", "Reiniciado"),
        Event::LowBattery => Both("Low battery", "Bateria fraca"),
        Event::BatteryGood => Both("Good battery", "Bateria boa"),
        Event::Learn => Both("Teaching", "Cadastrando"),
        Event::Arm => Both("Arm", "Armar"),
        Event::Off => Both("Off", "Desligado"),
        Event::Button(button) => {
            return Value::from_format(format_args!("{} {button}", Both("Button", "Botão").of(language)));
        }
    };
    Value::of(words.of(language))
}

const fn state(state: State) -> Both {
    match state {
        State::Open => Both("Open", "Aberto"),
        State::ReedOpen => Both("Reed open", "Reed aberto"),
        State::Alarm => Both("Alarm", "Alarme"),
        State::Tampered => Both("Tampered", "Violado"),
        State::LowBattery => Both("Low battery", "Bateria fraca"),
        State::Heartbeat => Both("Heartbeat", "Sinal de vida"),
        State::Relayed => Both("Relayed", "Repassado"),
        State::SecretKnock => Both("Secret knock", "Toque secreto"),
    }
}
