// SPDX-License-Identifier: GPL-3.0-only

//! Each thing that goes on, and each way that it ends, step by step.

use oxiflipper_design::{
    Canvas, Content, Ending, Frame, Icon, Message, Moment, Motion, Picture, Progress, Scene, Turn, View,
};
use oxiflipper_ui::Language;

use crate::say;

/// One of them, with its words in both languages.
pub struct Played {
    pub name: &'static str,
    /// What went on before it, when it comes out of that.
    after: Option<Scene>,
    picture: Picture<'static>,
    words: (&'static str, &'static str),
    progress: Option<Progress>,
    /// How many milliseconds there are between two pictures on the sheet.
    pub apart: u32,
}

const fn goes(name: &'static str, scene: Scene, words: (&'static str, &'static str), apart: u32) -> Played {
    Played { name, after: None, picture: Picture::Goes(scene), words, progress: None, apart }
}

/// The end of something that went on.
const fn ends(name: &'static str, ending: Icon, after: Scene, words: (&'static str, &'static str)) -> Played {
    Played { name, after: Some(after), picture: Picture::Icon(ending), words, progress: None, apart: 60 }
}

const fn deed(name: &'static str, ending: Ending, scene: Scene, words: (&'static str, &'static str)) -> Played {
    Played { name, after: None, picture: Picture::Ended(ending, scene), words, progress: None, apart: 99 }
}

/// Half of the work is done.
const fn halfway(played: Played) -> Played {
    Played { progress: Some(Progress::Known(55)), ..played }
}

pub const SCENES: &[Played] = &[
    goes("sends-light", Scene::SendsLight, ("Sending", "Enviando"), 66),
    goes("sees-light", Scene::SeesLight, ("Press a key", "Aperte uma tecla"), 165),
    goes("sends", Scene::Sends(Icon::Gate), ("Sending", "Enviando"), 66),
    goes("listens-to-nothing", Scene::Listens(Icon::Radio, 0), ("Listening", "Ouvindo"), 66),
    goes("listens", Scene::Listens(Icon::Radio, 2), ("Listening", "Ouvindo"), 66),
    goes("listens-to-much", Scene::Listens(Icon::Radio, 4), ("Listening", "Ouvindo"), 66),
    goes("searches", Scene::Searches, ("Looking", "Procurando"), 198),
    goes("nears", Scene::Nears(Icon::Card), ("Hold it here", "Encoste aqui"), 198),
    halfway(goes("reads", Scene::Reads(Icon::Card), ("Hold it still", "Não tire o cartão"), 165)),
    goes("shows", Scene::Shows(Icon::Badge), ("Hold it to the reader", "Encoste no leitor"), 66),
    goes("touches", Scene::Touches, ("Touch it here", "Encoste aqui"), 165),
    goes("opens", Scene::Opens, ("Touch the lock", "Encoste na fechadura"), 66),
    halfway(goes("types", Scene::Types, ("Typing", "Digitando"), 99)),
    goes("points", Scene::Points, ("Using the mouse", "Usando o mouse"), 198),
    goes("plugs", Scene::Plugs, ("Plug in the cable", "Ligue o cabo"), 165),
    goes("computer", Scene::Computer, ("Waiting for the computer", "Esperando o computador"), 99),
    goes("looks", Scene::Looks, ("Looking", "Procurando"), 99),
    goes("links", Scene::Links(Icon::Phone), ("Connecting", "Conectando"), 99),
    halfway(goes("copies", Scene::Copies, ("Copying", "Copiando"), 99)),
    goes("saves", Scene::Saves, ("Saving", "Salvando"), 66),
    goes("deletes", Scene::Deletes, ("Deleting", "Apagando"), 66),
    halfway(goes("unpacks", Scene::Unpacks, ("Unpacking", "Extraindo"), 99)),
    goes("card-in", Scene::CardIn, ("Put a card in", "Coloque um cartão"), 66),
    goes("card-out", Scene::CardOut, ("You can take it out", "Pode tirar"), 66),
    goes("charges", Scene::Charges(40), ("Charging", "Carregando"), 165),
    goes("rings", Scene::Rings, ("It is time", "Está na hora"), 66),
    Played {
        name: "rings-the-time",
        after: None,
        picture: Picture::Rings("07:30"),
        words: ("Alarm", "Alarme"),
        progress: None,
        apart: 66,
    },
    ends("done", Icon::Check, Scene::Reads(Icon::Card), ("Read", "Lido")),
    ends("failed", Icon::Warning, Scene::Reads(Icon::Card), ("The card moved", "O cartão saiu")),
    ends("stopped", Icon::Stop, Scene::Copies, ("Stopped", "Parado")),
    deed("half", Ending::Half, Scene::Reads(Icon::Card), ("Read in part", "Lido em parte")),
    deed("done-alone", Ending::Done, Scene::Sends(Icon::Gate), ("Sent", "Enviado")),
    deed("saved", Ending::Done, Scene::Saves, ("Saved", "Salvo")),
    deed("deleted", Ending::Done, Scene::Deletes, ("In the trash", "Na lixeira")),
    deed("paired", Ending::Done, Scene::Links(Icon::Phone), ("Paired", "Pareado")),
    deed("plugged-in", Ending::Done, Scene::Plugs, ("Connected", "Conectado")),
    deed("card-is-in", Ending::Done, Scene::CardIn, ("Card ready", "Cartão pronto")),
];

impl Played {
    /// Its pictures at these ages. Each comes out of the one before it, as on the device.
    pub fn draw(&self, turn: Turn, language: Language, motion: Motion, ages: impl Iterator<Item = u32>) -> Vec<Frame> {
        let show = |picture, progress, moment| {
            let heading = say(language, self.words.0, self.words.1);
            let content = Content::Message(Message { picture, heading, body: "", progress });
            let mut frame = Frame::new();
            let title = say(language, "Badge", "Crachá");
            let view = View { back: Some(say(language, "Stop", "Parar")), ..View::new(title, content) };
            view.draw(&mut Canvas::new(&mut frame, turn, moment));
            frame
        };
        let before = self.after.map(|scene| show(Picture::Goes(scene), None, Moment { motion, ..Moment::default() }));
        let mut past = before.map(|frame| frame.past()).unwrap_or_default();
        let draw = |age| {
            let frame = show(self.picture, self.progress, Moment { now: age, age, motion, past, ..Moment::default() });
            past = frame.past();
            frame
        };
        ages.map(draw).collect()
    }
}
