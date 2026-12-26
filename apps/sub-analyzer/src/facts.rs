// SPDX-License-Identifier: GPL-3.0-only

//! What a code says about its remote, in words.

use core::fmt::{self, Display};

use oxiflipper_kit::{Both, Language};
use oxiflipper_subghz::{Action, Alert, Channel, Code, Device, Event, Fact, Model, PinKey, State, Switch, Switches};

use crate::sheet::Sheet;

/// The code is the one that the fact is about.
pub fn add(sheet: &mut Sheet, language: Language, code: &Code, fact: Fact) {
    let say = |english, portuguese| *Both { english, portuguese }.of(language);
    let yes_or_no = |is_so| if is_so { say("Yes", "Sim") } else { say("No", "Não") };
    match fact {
        Fact::Model(of) => sheet.add(say("Model", "Modelo"), format_args!("{}", model(of).of(language))),
        Fact::Serial(serial) => {
            let serial = serial.get();
            sheet.add(say("Serial", "Serial"), format_args!("{serial:X} ({serial})"));
        }
        Fact::PrintedSerial(serial) => sheet.add(say("Printed", "Impresso"), format_args!("{serial}")),
        Fact::Button(button, does) => {
            let name = say("Button", "Botão");
            match does {
                Some(does) => sheet.add(name, format_args!("{button:X}: {}", Does(does, language))),
                None => sheet.add(name, format_args!("{button:X}")),
            }
        }
        Fact::Buttons(buttons) => sheet.add(say("Buttons", "Botões"), format_args!("{buttons:04b}")),
        Fact::Counter(count) => sheet.add(say("Counter", "Contador"), format_args!("{count:X} ({count})")),
        Fact::Held(count) => sheet.add(say("Held for", "Segurado"), format_args!("{count}")),
        Fact::Maker => {
            let unknown = say("Sub-GHz can find it with its keys", "O Sub-GHz pode achar com as chaves dele");
            let maker = code.known_maker();
            sheet.add(
                say("Maker", "Fabricante"),
                format_args!("{}", maker.as_ref().map_or(unknown, |name| name.as_str())),
            );
        }
        Fact::Seed(Some(seed)) => sheet.add(say("Seed", "Semente"), format_args!("{seed:08X}")),
        Fact::Seed(None) => sheet.add(say("Seed", "Semente"), format_args!("{}", say("Not known", "Não se sabe"))),
        Fact::Fixed(part) => sheet.add(say("Fixed part", "Parte fixa"), format_args!("{part:08X}")),
        Fact::Hopping(part) => sheet.add(say("Rolling part", "Parte móvel"), format_args!("{part:08X}")),
        Fact::Switches(row) => sheet.add(say("Switches", "Chaves DIP"), format_args!("{}", Positions(row))),
        Fact::FactorySwitches(row) => sheet.add(say("Factory set", "De fábrica"), format_args!("{}", Positions(row))),
        Fact::Pulse(time) => sheet.add(say("Pulse", "Pulso"), format_args!("{}", Time(time.into()))),
        Fact::Guard(count) => {
            sheet.add(say("Silence", "Silêncio"), format_args!("{count} {}", say("pulses", "pulsos")));
        }
        Fact::Checksum(sum, fits) => {
            let word = match fits {
                Some(true) => say(", right", ", certa"),
                Some(false) => say(", wrong", ", errada"),
                None => "",
            };
            sheet.add(say("Checksum", "Verificação"), format_args!("{sum:X}{word}"));
        }
        Fact::Channel(of) => {
            let name = say("Channel", "Canal");
            match of {
                Channel::Number(number) => sheet.add(name, format_args!("{number}")),
                Channel::Letter(at) => sheet.add(name, format_args!("{}", char::from(b'A'.saturating_add(at)))),
                Channel::Single => sheet.add(name, format_args!("{}", say("Only one", "Só um"))),
                Channel::All => sheet.add(name, format_args!("{}", say("All", "Todos"))),
            }
        }
        Fact::Dim(percent) => sheet.add(say("Brightness", "Brilho"), format_args!("{percent}%")),
        Fact::Facility(number) => sheet.add(say("Site", "Local"), format_args!("{number:X} ({number})")),
        Fact::Kind(kind) => sheet.add(say("Kind", "Tipo"), format_args!("{kind:X}")),
        Fact::Command(command) => sheet.add(say("Command", "Comando"), format_args!("{command:X} ({command})")),
        Fact::Device(of) => {
            let name = say("Device", "Aparelho");
            let word = match of {
                Device::Door => say("Door", "Porta"),
                Device::Motion => say("Motion", "Movimento"),
                Device::Smoke => say("Smoke", "Fumaça"),
                Device::Doorbell => say("Doorbell", "Campainha"),
                Device::Remote(number) => {
                    return sheet.add(name, format_args!("{} {number}", say("Remote", "Controle")));
                }
            };
            sheet.add(name, format_args!("{word}"));
        }
        Fact::Event(of) => {
            let name = say("Event", "Evento");
            let word = match of {
                Event::Sealed => say("Closed", "Fechado"),
                Event::Alarm => say("Alarm", "Alarme"),
                Event::Tamper => say("Opened by force", "Violado"),
                Event::AlarmAndTamper => say("Alarm, opened by force", "Alarme, violado"),
                Event::Reset => say("Started again", "Reiniciado"),
                Event::LowBattery => say("Low battery", "Bateria fraca"),
                Event::BatteryGood => say("Battery is good", "Bateria boa"),
                Event::Learn => say("Learning", "Aprendendo"),
                Event::Arm => say("Arm", "Armar"),
                Event::Off => say("Off", "Desligar"),
                Event::Button(button) => {
                    return sheet.add(name, format_args!("{} {button}", say("Button", "Botão")));
                }
            };
            sheet.add(name, format_args!("{word}"));
        }
        Fact::State(of, is_so) => {
            let name = match of {
                State::Open => say("Open", "Aberto"),
                State::ReedOpen => say("Reed open", "Reed aberto"),
                State::Alarm => say("Alarm", "Alarme"),
                State::Tampered => say("Forced", "Violado"),
                State::LowBattery => say("Low battery", "Bat. fraca"),
                State::Heartbeat => say("Still there", "Só presença"),
                State::Relayed => say("Relayed", "Repassado"),
                State::SecretKnock => say("Secret ring", "Toque amigo"),
            };
            sheet.add(name, format_args!("{}", yes_or_no(is_so)));
        }
        Fact::Alert(of) => {
            let word = match of {
                Alert::Normal => say("Normal", "Normal"),
                Alert::High => say("High", "Alto"),
                Alert::Full => say("Full", "Total"),
            };
            sheet.add(say("Alert", "Alerta"), format_args!("{word}"));
        }
        Fact::Pin(pin) => sheet.add(say("PIN", "Senha"), format_args!("{pin:04}")),
        Fact::PinKey(key) => {
            let key = match key {
                PinKey::Enter => "Enter",
                PinKey::Hash => "#",
                PinKey::Star => "*",
            };
            sheet.add(say("Last key", "Última tecla"), format_args!("{key}"));
        }
        Fact::Identity([first, second]) => {
            sheet.add(say("Identity", "Identidade"), format_args!("{first}, {second}"));
        }
        Fact::Programming => sheet.add(say("Teaching", "Ensinando"), format_args!("{}", yes_or_no(true))),
    }
}

const fn model(model: Model) -> Both<&'static str> {
    const fn name(name: &'static str) -> Both<&'static str> {
        Both { english: name, portuguese: name }
    }
    match model {
        Model::Prastel => name("Prastel"),
        Model::Airforce => name("Airforce"),
        Model::NiceOne => name("Nice One"),
        Model::MagicCodeStatic => Both { english: "MagicCode, fixed", portuguese: "MagicCode, fixo" },
        Model::MagicCodeDynamic => Both { english: "MagicCode, rolling", portuguese: "MagicCode, rolante" },
        Model::MagicCodePro => name("MagicCode Pro"),
        Model::MagicCodeResponse => Both { english: "MagicCode, answer", portuguese: "MagicCode, resposta" },
        Model::MagicCodeProResponse => Both { english: "MagicCode Pro, answer", portuguese: "MagicCode Pro, resposta" },
        Model::MagicarResponse => Both { english: "Magicar, answer", portuguese: "Magicar, resposta" },
    }
}

struct Does(Action, Language);

impl Display for Does {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let say = |english, portuguese| *Both { english, portuguese }.of(self.1);
        f.write_str(match self.0 {
            Action::On => say("On", "Ligar"),
            Action::Off => say("Off", "Desligar"),
            Action::OnOff => say("On or off", "Liga e desliga"),
            Action::Bright => say("Brighter", "Mais luz"),
            Action::Dim => say("Dimmer", "Menos luz"),
            Action::Up => say("Up", "Subir"),
            Action::UpShort => say("Up, short", "Subir, curto"),
            Action::UpLong => say("Up, long", "Subir, longo"),
            Action::Down => say("Down", "Descer"),
            Action::DownShort => say("Down, short", "Descer, curto"),
            Action::DownLong => say("Down, long", "Descer, longo"),
            Action::Stop => say("Stop", "Parar"),
            Action::UpDown => say("Up and down", "Subir e descer"),
            Action::UpStop => say("Up and stop", "Subir e parar"),
            Action::DownStop => say("Down and stop", "Descer e parar"),
            Action::My => say("My place", "Minha posição"),
            Action::MyUp => say("My place and up", "Minha posição e subir"),
            Action::MyDown => say("My place and down", "Minha posição e descer"),
            Action::Sun => say("Sun", "Sol"),
            Action::SunWind => say("Sun and wind", "Sol e vento"),
            Action::Wind => say("Wind", "Vento"),
            Action::Program => say("Program", "Programar"),
            Action::Key(key) => return write!(f, "{} {key}", say("key", "tecla")),
            Action::Left => say("Left", "Esquerda"),
            Action::Middle => say("Middle", "Meio"),
            Action::Right => say("Right", "Direita"),
            Action::Mode => say("Mode", "Modo"),
            Action::Hold => say("Hold", "Segurar"),
            Action::Arm => say("Arm", "Armar"),
            Action::Disarm => say("Disarm", "Desarmar"),
            Action::Alarm => say("Alarm", "Alarme"),
            Action::Ring => say("Ring", "Tocar"),
            Action::RingOrAlarm => say("Ring or alarm", "Tocar ou alarme"),
            Action::Settings => say("Settings", "Ajustes"),
            Action::LeaveSettings => say("Leave settings", "Sair dos ajustes"),
            Action::SetRingtone => say("Choose the sound", "Escolher o som"),
            Action::SetVolume => say("Choose the volume", "Escolher o volume"),
            Action::SetVibration => say("Choose the vibration", "Escolher a vibração"),
        })
    }
}

/// From the first switch on: 1 is on, 0 is off, - is the middle, and ? is where no switch can be.
struct Positions(Switches);

impl Display for Positions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        (0..self.0.count).try_for_each(|at| {
            f.write_str(match self.0.position(at) {
                Some(Switch::On) => "1",
                Some(Switch::Middle) => "-",
                Some(Switch::Off) => "0",
                None => "?",
            })
        })
    }
}

/// So many microseconds, in the unit that is easy to read.
pub struct Time(pub u64);

impl Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (whole, rest) = (self.0 / 1_000, self.0 % 1_000);
        if whole < 1_000 {
            write!(f, "{whole}.{rest:03} ms")
        } else {
            write!(f, "{}.{:03} s", whole / 1_000, whole % 1_000)
        }
    }
}
