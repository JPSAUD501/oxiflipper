// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Icon, Message, Picture};

use crate::{Both, Language, Part, Right, files, nfc::Trouble};

/// Why the hardware does not do it, or stopped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    InUse(By),
    Missing(Missing),
    NotAllowed(Ban),
    /// No hardware of the device can do this: a frequency that the radio does not have, or a pin that cannot measure.
    NotPossible,
    /// Something answered, and not in a way that makes sense.
    Damaged,
    /// Too much hangs on the 5 V, so the device turned them off.
    Overloaded,
    /// A part of the device itself does not answer, or not as it should.
    Broken,
    /// A card of 13.56 MHz is there, or was, and this is what it did wrong.
    Card(Trouble),
    /// The file that this part was to write or to read has this.
    File(files::Trouble),
}

/// Who has it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum By {
    /// The app itself, for this. Two buses can share a pin.
    App(Part),
    /// A module on the pins.
    Module,
    /// Something else on the device, such as a program on the computer.
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Missing {
    /// The radio that is plugged in on top.
    Radio,
    /// A card or a key, held to the device.
    Card,
    /// The computer or the phone.
    Computer,
    /// The chip on the pins does not answer.
    Chip,
    /// The file is not there, or holds nothing that this part knows.
    File,
    /// What the app and all that is open take leaves too little for the driver.
    Memory,
    /// The driver, which is on the SD card, is not there or is of another version.
    Driver,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ban {
    /// The person did not give the app this right, or the app does not name it.
    Right(Right),
    /// No key whose action `sends` on the picture began it.
    Key,
    /// The person was asked, and said no.
    Person,
    /// Nobody may send there, in the region that the device is set to.
    Region,
    Locked,
    /// The region allows only so much of an hour there, and that is used up. In so many minutes there is some again.
    Airtime {
        minutes: u8,
    },
}

const fn message(icon: Icon, heading: &'static str, body: &'static str) -> Message<'static> {
    Message { picture: Picture::Icon(icon), heading, body, progress: None }
}

impl Refusal {
    /// What to tell the person, so that it is said in the same way in every app.
    pub fn message(self, language: Language) -> Message<'static> {
        let words = match self {
            Self::File(trouble) => return trouble.message(language),
            Self::InUse(By::App(_)) => Both {
                english: message(Icon::Warning, "Already in use", "Stop the other part first"),
                portuguese: message(Icon::Warning, "Já está em uso", "Pare a outra parte antes"),
            },
            Self::InUse(By::Module) => Both {
                english: message(Icon::Pins, "In use by the module", "Take it off and try again"),
                portuguese: message(Icon::Pins, "Em uso pelo módulo", "Tire e tente de novo"),
            },
            Self::InUse(By::Other) => Both {
                english: message(Icon::Warning, "In use", "Something else has it right now"),
                portuguese: message(Icon::Warning, "Em uso", "Outra coisa está usando agora"),
            },
            Self::Missing(Missing::Radio) => Both {
                english: message(Icon::Radio, "No external radio", "Plug it in and try again"),
                portuguese: message(Icon::Radio, "Sem rádio externo", "Encaixe e tente de novo"),
            },
            Self::Missing(Missing::Card) => Both {
                english: message(Icon::Card, "Nothing there", "Hold it to the Flipper"),
                portuguese: message(Icon::Card, "Nada ali", "Encoste no Flipper"),
            },
            Self::Missing(Missing::Computer) => Both {
                english: message(Icon::Computer, "Not connected", "Connect it and try again"),
                portuguese: message(Icon::Computer, "Não conectado", "Conecte e tente de novo"),
            },
            Self::Missing(Missing::Chip) => Both {
                english: message(Icon::Pins, "No answer", "Check the wires and the power"),
                portuguese: message(Icon::Pins, "Sem resposta", "Confira os fios e a energia"),
            },
            Self::Missing(Missing::File) => Both {
                english: message(Icon::File, "This file does not work", "Nothing in it can be used here"),
                portuguese: message(Icon::File, "Este arquivo não serve", "Nada nele pode ser usado aqui"),
            },
            Self::Missing(Missing::Memory) => Both {
                english: message(Icon::Warning, "Too much is open", "Close something and try again"),
                portuguese: message(Icon::Warning, "Muita coisa aberta", "Feche algo e tente de novo"),
            },
            Self::Missing(Missing::Driver) => Both {
                english: message(Icon::SdCard, "Part missing", "It is not on the SD card"),
                portuguese: message(Icon::SdCard, "Falta uma parte", "Não está no cartão SD"),
            },
            Self::NotAllowed(Ban::Right(_)) => Both {
                english: message(Icon::Lock, "Not allowed", "You can allow it in Mods"),
                portuguese: message(Icon::Lock, "Não permitido", "Você pode permitir em Mods"),
            },
            Self::NotAllowed(Ban::Key) => Both {
                english: message(Icon::Lock, "Not started", "It only starts with a key"),
                portuguese: message(Icon::Lock, "Não começou", "Só começa com uma tecla"),
            },
            Self::NotAllowed(Ban::Person) => Both {
                english: message(Icon::Cross, "Not done", "You did not allow it"),
                portuguese: message(Icon::Cross, "Não foi feito", "Você não permitiu"),
            },
            Self::NotAllowed(Ban::Region) => Both {
                english: message(Icon::Globe, "Not sent", "Not allowed in your region"),
                portuguese: message(Icon::Globe, "Não foi enviado", "Não é permitido na sua região"),
            },
            Self::NotAllowed(Ban::Locked) => Both {
                english: message(Icon::Lock, "Locked", "Unlock the Flipper first"),
                portuguese: message(Icon::Lock, "Bloqueado", "Desbloqueie o Flipper antes"),
            },
            Self::NotAllowed(Ban::Airtime { .. }) => Both {
                english: message(Icon::Globe, "Not sent", "Limit of your region: wait a few minutes"),
                portuguese: message(Icon::Globe, "Não foi enviado", "Limite da região: espere alguns minutos"),
            },
            Self::NotPossible => Both {
                english: message(Icon::Warning, "Not possible", "The Flipper cannot do this"),
                portuguese: message(Icon::Warning, "Não é possível", "O Flipper não consegue fazer isto"),
            },
            Self::Damaged | Self::Card(Trouble::Damaged) => Both {
                english: message(Icon::Warning, "The answer is damaged", "Hold it still and try again"),
                portuguese: message(Icon::Warning, "Resposta com defeito", "Segure firme e tente de novo"),
            },
            Self::Overloaded => Both {
                english: message(Icon::Power, "5 V turned off", "What is on them takes too much"),
                portuguese: message(Icon::Power, "5 V desligado", "O que está ligado puxa demais"),
            },
            Self::Card(Trouble::Gone) => Both {
                english: message(Icon::Card, "The card left", "Hold it still and try again"),
                portuguese: message(Icon::Card, "O cartão saiu", "Segure firme e tente de novo"),
            },
            Self::Card(Trouble::Silent) => Both {
                english: message(Icon::Card, "No answer", "The card does not take this"),
                portuguese: message(Icon::Card, "Sem resposta", "O cartão não aceita isto"),
            },
            Self::Card(Trouble::Unexpected) => Both {
                english: message(Icon::Card, "Odd answer", "This card works in another way"),
                portuguese: message(Icon::Card, "Resposta estranha", "Este cartão funciona diferente"),
            },
            Self::Card(Trouble::TooLong) => Both {
                english: message(Icon::Card, "Too much data", "It does not fit here"),
                portuguese: message(Icon::Card, "Dados demais", "Não cabem aqui"),
            },
            Self::Card(Trouble::OtherCard) => Both {
                english: message(Icon::Card, "Another card", "Use the one from before"),
                portuguese: message(Icon::Card, "Outro cartão", "Use o de antes"),
            },
            Self::Card(Trouble::OtherKind) => Both {
                english: message(Icon::Card, "Another kind of card", "This one does not work here"),
                portuguese: message(Icon::Card, "Outro tipo de cartão", "Este não serve aqui"),
            },
            Self::Broken => Both {
                english: message(Icon::Warning, "Not working", "Restart the Flipper"),
                portuguese: message(Icon::Warning, "Não funciona", "Reinicie o Flipper"),
            },
        };
        *words.of(language)
    }
}
