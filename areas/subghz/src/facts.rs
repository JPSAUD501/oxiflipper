// SPDX-License-Identifier: GPL-3.0-only

//! What a code says about its remote, in words.

use core::array::from_fn;

use oxiflipper_design::{Fact as Shows, Text};
use oxiflipper_ports::codes::{
    Action, Alert, Channel, Code, Device, Event, Fact, Model, PinKey, State, Switch, Switches,
};
use oxiflipper_ui::{Both, Language};

use crate::pieces::{Piece, hex, pieces, text, together};
use crate::words;

pub type Value = Text<48>;

const YES: Both = Both("Yes", "Sim");
const NO: Both = Both("No", "Não");

pub(crate) const fn yes(is_so: bool) -> Both {
    if is_so { YES } else { NO }
}

/// Who is told the name of each row, and what its value is put together from.
pub(crate) type Tell<'t> = &'t mut dyn FnMut(&'static Both, &[Piece<'_>]);

/// Shows all that `each` tells as the rows of one page, after the `first` one.
pub(crate) fn show_all(
    language: Language,
    first: Option<Shows<'_>>,
    each: &mut dyn FnMut(Tell<'_>),
    show: &mut dyn FnMut(&[Shows<'_>]),
) {
    const MOST: usize = 24;
    let mut all: [(&'static str, Value); MOST] = from_fn(|_| ("", Value::default()));
    let mut count = 0;
    each(&mut |name, value| {
        if let Some(place) = all.get_mut(count) {
            *place = (name.of(language), together(value));
            count += 1;
        }
    });
    let mut shown = [Shows::new("", ""); MOST + 1];
    shown[0] = first.unwrap_or(shown[0]);
    shown[1..].iter_mut().zip(&all).for_each(|(shown, (name, value))| *shown = Shows::new(name, value.as_str()));
    show(&shown[usize::from(first.is_none())..=count]);
}

/// The name of the row, and what is in it. The code is the one that the fact is about.
pub fn row(fact: Fact, code: &Code, language: Language) -> (Both, Value) {
    let mut row = (words::UNKNOWN, Value::default());
    each(fact, code, language, &mut |name, value| row = (*name, together(value)));
    row
}

pub(crate) fn each(fact: Fact, code: &Code, language: Language, tell: Tell<'_>) {
    let say = |words: Both| words.of(language);
    let unknown = say(words::UNKNOWN);
    match fact {
        Fact::Model(model) => tell(&Both("Model", "Modelo"), pieces![self::model(model)]),
        Fact::Serial(serial) => tell(&Both("Serial", "Série"), pieces![hex(serial.get(), 1)]),
        Fact::PrintedSerial(serial) => tell(&Both("Printed", "Impresso"), pieces![serial]),
        Fact::Button(button, does) => {
            let (comma, words, key) = match does {
                Some(Action::Key(key)) => (", ", say(action(Action::Key(key))), Some(key)),
                Some(does) => (", ", say(action(does)), None),
                None => ("", "", None),
            };
            let (space, key) = key.map_or(("", Piece::Text("")), |key| (" ", key.into()));
            tell(&words::BUTTON, pieces![hex(button, 1), comma, words, space, key]);
        }
        Fact::Buttons(buttons) => {
            let mut value = Value::default();
            for button in (0..8_u32).filter(|button| buttons & 1 << button != 0) {
                let comma = if value.as_str().is_empty() { "" } else { ", " };
                value = text![&value, comma, button + 1];
            }
            tell(&Both("Buttons", "Botões"), pieces![&value]);
        }
        Fact::Counter(counter) => tell(&words::COUNTER, pieces![hex(counter, 4)]),
        Fact::Held(held) => tell(&Both("Held for", "Segurado"), pieces![held]),
        Fact::Maker => {
            let maker = code.known_maker();
            tell(&Both("Maker", "Fabricante"), pieces![maker.as_ref().map_or(unknown, |name| name.as_str())]);
        }
        Fact::Seed(seed) => {
            tell(&Both("Seed", "Semente"), pieces![seed.map_or(Piece::Text(unknown), |seed| hex(seed, 8))]);
        }
        Fact::Fixed(part) => tell(&Both("Fixed part", "Parte fixa"), pieces![hex(part, 1)]),
        Fact::Hopping(part) => tell(&Both("Moving part", "Parte móvel"), pieces![hex(part, 1)]),
        Fact::Switches(all) => tell(&Both("Switches", "Chaves"), pieces![&switches(all)]),
        Fact::FactorySwitches(all) => tell(&Both("Factory", "De fábrica"), pieces![&switches(all)]),
        Fact::Pulse(pulse) => tell(&Both("Pulse", "Pulso"), pieces![pulse, " µs"]),
        Fact::Guard(guard) => tell(&Both("Pause", "Pausa"), pieces![guard]),
        Fact::Checksum(sum, is_right) => {
            let (comma, words) = match is_right {
                Some(true) => (", ", say(Both("right", "certa"))),
                Some(false) => (", ", say(Both("wrong", "errada"))),
                None => ("", ""),
            };
            tell(&Both("Check", "Verificação"), pieces![hex(sum, 1), comma, words]);
        }
        Fact::Channel(channel) => {
            let value = match channel {
                Channel::Number(channel) => channel.into(),
                Channel::Letter(letter) => Piece::Letter(char::from(b'A'.saturating_add(letter))),
                Channel::Single => say(Both("Only one", "Só um")).into(),
                Channel::All => say(Both("All", "Todos")).into(),
            };
            tell(&Both("Channel", "Canal"), &[value]);
        }
        Fact::Dim(percent) => tell(&Both("Brightness", "Brilho"), pieces![percent, "%"]),
        Fact::Facility(facility) => tell(&Both("Site", "Local"), pieces![facility]),
        Fact::Kind(kind) => tell(&Both("Kind", "Classe"), pieces![hex(kind, 1)]),
        Fact::Command(command) => tell(&Both("Command", "Comando"), pieces![hex(command, 1)]),
        Fact::Device(device) => {
            const NAME: Both = Both("Device", "Aparelho");
            let words = match device {
                Device::Door => Both("Door", "Porta"),
                Device::Motion => Both("Motion", "Movimento"),
                Device::Smoke => Both("Smoke", "Fumaça"),
                Device::Doorbell => Both("Doorbell", "Campainha"),
                Device::Remote(remote) => {
                    return tell(&NAME, pieces![say(Both("Remote", "Controle")), " ", remote]);
                }
            };
            tell(&NAME, pieces![say(words)]);
        }
        Fact::Event(event) => {
            const NAME: Both = Both("Says", "Diz");
            match event {
                Event::Button(button) => tell(&NAME, pieces![say(words::BUTTON), " ", button]),
                event => tell(&NAME, pieces![say(self::event(event))]),
            }
        }
        Fact::State(state, is_so) => tell(self::state(state), pieces![say(yes(is_so))]),
        Fact::Alert(alert) => {
            let words = match alert {
                Alert::Normal => Both("Normal", "Normal"),
                Alert::High => Both("High", "Alto"),
                Alert::Full => Both("Full", "Total"),
            };
            tell(&Both("Alert", "Alerta"), pieces![say(words)]);
        }
        Fact::Pin(pin) => tell(&Both("Number", "Senha"), &[Piece::Decimal(pin.into(), 4)]),
        Fact::PinKey(key) => {
            let key = match key {
                PinKey::Enter => "Enter",
                PinKey::Hash => "#",
                PinKey::Star => "*",
            };
            tell(&Both("Key", "Tecla"), pieces![key]);
        }
        Fact::Identity([one, other]) => tell(&Both("Identity", "Identidade"), pieces![one, ", ", other]),
        Fact::Programming => tell(&Both("It teaches", "Cadastra"), pieces![say(YES)]),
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

const fn event(event: Event) -> Both {
    match event {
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
        Event::Button(_) => words::BUTTON,
    }
}

const fn state(state: State) -> &'static Both {
    match state {
        State::Open => &Both("Open", "Aberto"),
        State::ReedOpen => &Both("Reed open", "Reed aberto"),
        State::Alarm => &Both("Alarm", "Alarme"),
        State::Tampered => &Both("Tampered", "Violado"),
        State::LowBattery => &Both("Low battery", "Bateria fraca"),
        State::Heartbeat => &Both("Heartbeat", "Sinal de vida"),
        State::Relayed => &Both("Relayed", "Repassado"),
        State::SecretKnock => &Both("Secret knock", "Toque secreto"),
    }
}
