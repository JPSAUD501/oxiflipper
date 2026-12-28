// SPDX-License-Identifier: GPL-3.0-only

//! How a receiver learns a new remote, as data: the ways that each maker has, and what is done in each of them, one thing
//! after the other.
//!
//! What is done and in which order is that of upstream (Read, `documentation/SubGHzRemoteProg.md`). Nobody here tried it
//! on a receiver.

use core::ops::Range;

use oxiflipper_design::Icon;
use oxiflipper_ports::codes::Protocol;
use oxiflipper_protocol::oxi::{SubghzStep, SubghzStepDoes, SubghzWay};
use oxiflipper_ui::{Both, Stays};

use crate::words;

/// The ways of one maker.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Course(u8);

/// One of the ways, for who has what it begins with.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub(crate) struct Lesson {
    course: Course,
    at: u8,
}

/// One thing to do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Task {
    /// One name is always the same thing.
    pub name: &'static str,
    pub heading: Both,
    pub body: Both,
    pub does: Does,
    /// How long it takes. Zero when the receiver shows it, or the person.
    seconds: u8,
    /// How often, when that is more than once.
    times: u8,
    /// So many seconds have to go by before it.
    pub pause: u8,
    /// On the display it is one step with the one before it: there is no time to read between them.
    pub follows: bool,
}

/// Who does it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Does {
    /// The person, with this.
    Person(Icon),
    /// Nobody. It is over after its seconds.
    Waits,
    /// The device sends, for as long as OK is down. The button is as [`button`](crate::work::button) takes it.
    Sends(Whose, &'static str),
    /// The device waits for the old remote.
    Hears(Ear),
    /// The person says which of the saved ones is the old remote.
    Chooses,
    /// The remote is the wrong one, and one of this maker is made in its place.
    Makes(&'static str),
}

/// What the device needs for a step.
#[derive(Clone, Copy)]
pub(crate) enum Needs {
    Nothing,
    ToSend,
    ToHear,
    TheSaved,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Whose {
    New,
    /// One that the receiver knows, of which there is a copy here.
    Old,
}

/// The button that was saved.
const OWN: &str = "";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Ear {
    /// The seed, which a remote only says when it teaches.
    Seed,
    /// Any button of the remote that said the seed. With both there is a copy of it.
    Remote,
}

struct Maker {
    protocol: Protocol,
    /// The name that its key has on the card, for a protocol that has many makers. Else nothing.
    key: &'static str,
    ways: &'static [Way],
}

struct Way {
    /// As a program says it, which is not told the words.
    name: &'static str,
    /// Nothing when there is no other one.
    words: Both,
    /// The remote that it begins with may not work any more after it.
    risks_the_old: bool,
    tasks: &'static [Task],
}

impl Task {
    const fn lasts(self, seconds: u8) -> Self {
        Self { seconds, ..self }
    }

    const fn times(self, times: u8) -> Self {
        Self { times, ..self }
    }

    const fn after(self, pause: u8) -> Self {
        Self { pause, ..self }
    }

    const fn follows(self) -> Self {
        Self { follows: true, ..self }
    }

    pub const fn seconds(&self) -> u8 {
        self.seconds
    }

    /// How often it is done, which is at least once.
    pub const fn count(&self) -> u8 {
        if self.times == 0 { 1 } else { self.times }
    }

    /// As a program gets it, which says it in words of its own.
    const fn told(&self) -> SubghzStep<'static> {
        let step = SubghzStep { name: self.name, seconds: self.seconds as u32, times: self.times as u32, ..NO_STEP };
        match self.does {
            Does::Person(_) | Does::Waits => step,
            Does::Sends(whose, button) => {
                SubghzStep { does: SubghzStepDoes::Sends, is_old: matches!(whose, Whose::Old), button, ..step }
            }
            Does::Hears(_) => SubghzStep { does: SubghzStepDoes::Hears, ..step },
            Does::Chooses => SubghzStep { does: SubghzStepDoes::Chooses, ..step },
            Does::Makes(maker) => SubghzStep { does: SubghzStepDoes::Makes, maker, ..step },
        }
    }
}

const fn task(name: &'static str, does: Does, heading: Both, body: Both) -> Task {
    Task { name, heading, body, does, seconds: 0, times: 0, pause: 0, follows: false }
}

const fn person(name: &'static str, icon: Icon, heading: Both, body: Both) -> Task {
    task(name, Does::Person(icon), heading, body)
}

const fn waits(name: &'static str, seconds: u8, body: Both) -> Task {
    task(name, Does::Waits, WAIT, body).lasts(seconds)
}

const fn sends(name: &'static str, whose: Whose, button: &'static str, heading: Both, body: Both) -> Task {
    task(name, Does::Sends(whose, button), heading, body)
}

/// The button that opens the gate later.
const fn own(name: &'static str, heading: Both, body: Both) -> Task {
    sends(name, Whose::New, OWN, heading, body)
}

/// What a receiver learns a remote by, which mostly is no button that a person would find.
const fn teaches(name: &'static str, button: &'static str, heading: Both, body: Both) -> Task {
    sends(name, Whose::New, button, heading, body)
}

const WAIT: Both = Both("Wait", "Espere");
const STAND_CLOSE: Both = Both("Stand close", "Chegue perto");
const ON_THE_OLD: Both = Both("On the old remote", "No controle antigo");
const HOLD_OK: Both = Both("Hold OK", "Segure OK");
/// Upright the time is on a line of its own.
const HOLD_FOR_ONE: Both = Both("Hold OK for\u{a0}1\u{a0}s", "Segure OK por\u{a0}1\u{a0}s");
const HOLD_FOR_TWO: Both = Both("Hold OK for\u{a0}2\u{a0}s", "Segure OK por\u{a0}2\u{a0}s");
const HOLD_FOR_FOUR: Both = Both("Hold OK for\u{a0}4\u{a0}s", "Segure OK por\u{a0}4\u{a0}s");
const HOLD_FOR_FIVE: Both = Both("Hold OK for\u{a0}5\u{a0}s", "Segure OK por\u{a0}5\u{a0}s");
const HOLD_F: Both = Both("Hold F for\u{a0}3\u{a0}s", "Segure F por\u{a0}3\u{a0}s");
const GOES_OFF: Both = Both("The light goes off", "A luz apaga");

const OPEN: Task = person(
    "open",
    Icon::Tools,
    Both("Open the box", "Abra a caixa"),
    Both("It is by the gate motor", "Fica junto do motor"),
);
const NEAR: Task =
    person("near", Icon::Gate, STAND_CLOSE, Both("Within 3\u{a0}m of the motor", "A até 3\u{a0}m do motor"));
const NEAR_DOOR: Task =
    person("near-door", Icon::Door, STAND_CLOSE, Both("1 to 2\u{a0}m from the motor", "A 1 ou 2\u{a0}m do motor"));
/// The last one of every way that ends at the gate, so that the person knows whether it worked.
pub(crate) const TRY: Task = own("try", HOLD_FOR_TWO, Both("To try it", "Para testar")).lasts(2).after(5);

const FIND_BUTTON: Task = person(
    "find-button",
    Icon::Eye,
    Both("Find its button", "Procure o botão"),
    Both("The one that adds remotes", "O que cadastra controles"),
);
const FAAC_BOTH: Task = teaches(
    "faac-both",
    "10",
    Both("Both together", "Os dois juntos"),
    Both("Hold the board's button and OK. It blinks twice", "Segure o botão da placa e OK. Pisca 2 vezes"),
);
const FAAC_RELEASE: Task = person(
    "faac-release",
    Icon::Light,
    Both("Let go of both", "Solte os dois"),
    Both("The light stays on", "A luz fica acesa"),
);
const SEND_SOME: Task = own("send-some", HOLD_FOR_TWO, Both("3 times", "3 vezes")).lasts(2).times(3);
const MASTER: Task =
    person("master", Icon::Remote, ON_THE_OLD, Both("Hold two buttons until it lights", "Segure 2 botões até acender"));
const MASTER_HEAR: Task = task(
    "master-hear",
    Does::Hears(Ear::Seed),
    ON_THE_OLD,
    Both("Press the one for this gate", "Aperte o botão deste portão"),
);

const MANUAL: Task = person(
    "manual",
    Icon::Info,
    Both("See its manual", "Veja o manual"),
    Both("How the gate adds a remote", "Como o portão cadastra"),
);
const HIDDEN: Task =
    teaches("hidden", "F", HOLD_OK, Both("It sends its hidden button", "Envia o botão escondido dele"));
const NORMAL: Task = own("normal", HOLD_OK, Both("Now the one of the gate", "Agora o botão do portão"));

const LEARN_ONCE: Task = person(
    "learn-once",
    Icon::Pins,
    Both("Press Learn once", "Aperte Learn"),
    Both("The light goes on", "A luz acende"),
);
const SEND_OFF: Task = own("send-off", words::PRESS_OK, GOES_OFF);
const SEND_BLINK: Task = own(
    "send-blink",
    Both("Press OK again", "Aperte OK de novo"),
    Both("The light blinks, then goes off", "A luz pisca e apaga"),
);
const ALUTECH: Task = task(
    "alutech",
    Does::Makes("Alutech"),
    Both("Alutech board", "Placa Alutech"),
    Both("It only takes an Alutech remote", "Ela só aceita controle Alutech"),
);

const F_HOLD: Task = person("f-hold", Icon::Pins, HOLD_F, Both("It shows Pr", "Aparece Pr")).lasts(3);
const F_LR: Task =
    person("f-lr", Icon::Pins, Both("Press F again", "Aperte F"), Both("Until it shows Lr", "Até aparecer Lr"));
const FREE: Task = person(
    "free",
    Icon::Pins,
    Both("Find a free one", "Procure um livre"),
    Both("With + and \u{2212}, to a number with no dot", "Com + e \u{2212}, até um número sem ponto"),
);
const SEND_DOT: Task = own("send-dot", words::PRESS_OK, Both("A red dot shows up", "Aparece um ponto"));
const F_END: Task = person("f-end", Icon::Pins, HOLD_F, Both("To save it", "Para salvar")).lasts(3);

const FOUR: Task = person(
    "four",
    Icon::Remote,
    ON_THE_OLD,
    Both("Hold all 4 buttons until the beep", "Segure os 4 botões até apitar"),
);
const SEND_TWO: Task = own("send-two", HOLD_FOR_TWO, Both("While it beeps", "Enquanto apita")).lasts(2);
const BEEP_END: Task = person("beep-end", Icon::Clock, WAIT, Both("Until the beep ends", "Até parar de apitar"));

const FREQUENCY: Task = own(
    "frequency",
    words::PRESS_OK,
    Both("No light on the gate? Make one for 315", "Sem luz no portão? Faça um de 315"),
);
const RADIO: Task = person(
    "radio",
    Icon::Pins,
    Both("Hold Radio or P", "Segure Radio ou\u{a0}P"),
    Both("Until the light is on", "Até a luz acender"),
);
const R_TR: Task = person(
    "r-tr",
    Icon::Pins,
    Both("Press R or TR", "Aperte R ou TR"),
    Both("The one that is there", "O que tiver na placa"),
);
const SEND_TWICE: Task = own("send-twice", HOLD_FOR_ONE, Both("Twice", "2 vezes")).lasts(1).times(2);
const WAIT_TEN: Task = waits("wait-ten", 10, GOES_OFF);
const TWO_ONE: Task = person(
    "two-one",
    Icon::Remote,
    ON_THE_OLD,
    Both("Hold button 2, then 1 too, for 1\u{a0}s", "Segure o 2 e o 1, por 1\u{a0}s"),
)
.lasts(1);
const ITS_OWN: Task = person(
    "its-own",
    Icon::Remote,
    ON_THE_OLD,
    Both("Hold the one for this gate 1\u{a0}s. It beeps", "Segure o deste portão 1\u{a0}s. Ele apita"),
)
.lasts(1);
/// Its body is for who has no such remote here.
const WHICH: Task = task(
    "which",
    Does::Chooses,
    Both("Which old one?", "Qual é o antigo?"),
    Both("Copy the old remote first", "Copie o antigo antes"),
);
const COPY_LEFT: Task = copies("copy-left", "8");
const COPY_RIGHT: Task = copies("copy-right", "A").follows();
const COPY_OWN: Task = copies("copy-own", OWN).follows();

/// The receiver waits five seconds for all three.
const fn copies(name: &'static str, button: &'static str) -> Task {
    let words = Both("3 times within 5\u{a0}s. The gate beeps", "3 vezes em 5\u{a0}s. O portão apita");
    sends(name, Whose::Old, button, HOLD_FOR_ONE, words).lasts(1)
}

const PROG_OLD: Task =
    person("prog-old", Icon::Remote, ON_THE_OLD, Both("Hold Prog until the blind moves", "Segure Prog até mexer"));
const PROG_NEW: Task = teaches("prog-new", "8", HOLD_OK, Both("Until the blind moves again", "Até mexer de novo"));

const CLIP: Task = person(
    "clip",
    Icon::Remote,
    ON_THE_OLD,
    Both("Hold 1 and 2, or the hidden one, until it lights", "Segure 1 e 2, ou o escondido, até acender"),
);
const OLD_ONCE: Task =
    person("old-once", Icon::Remote, ON_THE_OLD, Both("Press the one for this gate", "Aperte o botão deste portão"));
const SEND_LEARN: Task =
    teaches("send-learn", "F", HOLD_FOR_FOUR, Both("It asks to be added", "Ele pede para entrar")).lasts(4);
const SEND_PICK: Task = own("send-pick", words::PRESS_OK, Both("This opens the gate later", "Este vai abrir o portão"));
const SEND_LEARN_END: Task =
    teaches("send-learn-end", "F", Both("OK once more", "OK mais uma vez"), Both("To finish", "Para terminar"));
const BOARD_MENU: Task = person(
    "board-menu",
    Icon::Pins,
    Both("On the board's menu", "No menu da placa"),
    Both("Choose to add a remote", "Escolha cadastrar"),
);
const SEED_HEAR: Task =
    task("seed-hear", Does::Hears(Ear::Seed), ON_THE_OLD, Both("Hold all its buttons", "Segure todos os botões"));
const OLD_HEAR: Task =
    task("old-hear", Does::Hears(Ear::Remote), ON_THE_OLD, Both("Press the one to copy", "Aperte o botão a copiar"));

const OLD_TEN: Task =
    person("old-ten", Icon::Remote, ON_THE_OLD, Both("Hold its button for 10\u{a0}s", "Segure o botão por 10\u{a0}s"))
        .lasts(10);
const SEND_FOUR: Task = own("send-four", HOLD_FOR_FOUR, Both("Within 20\u{a0}s", "Em até 20\u{a0}s")).lasts(4);
const WAIT_TWENTY: Task = waits("wait-twenty", 20, Both("It ends by itself", "Termina sozinho"));
const CHANNEL: Task = person(
    "channel",
    Icon::Pins,
    Both("Press 1 or 2", "Aperte 1 ou\u{a0}2"),
    Both("The channel of the gate", "O canal do portão"),
);
const CLEAR: Task = person(
    "clear",
    Icon::Pins,
    Both("Press Clear once", "Aperte Clear"),
    Both("Or wait 20\u{a0}s", "Ou espere 20\u{a0}s"),
);

const SEND_FIVE: Task = own("send-five", HOLD_FOR_FIVE, Both("So the gate hears it", "Para o portão ouvir")).lasts(5);
const OLD_THREE: Task = person(
    "old-three",
    Icon::Remote,
    ON_THE_OLD,
    Both("Press its button 3 times, slowly", "O botão, 3 vezes, devagar"),
)
.times(3);
const SEND_SLOW: Task = own("send-slow", words::PRESS_OK, Both("Slowly", "Devagar"));
const LEARN_TWO: Task = person(
    "learn-two",
    Icon::Pins,
    Both("On the board", "Na placa"),
    Both("Hold its button for 2\u{a0}s. It lights for 5\u{a0}s", "Segure o botão 2\u{a0}s. Acende por 5\u{a0}s"),
)
.lasts(2);
const SEND_UNTIL_OFF: Task = own("send-until-off", HOLD_OK, Both("Until its light goes off", "Até a luz apagar"));
const WAIT_TWO: Task = waits("wait-two", 2, Both("Then go on", "Depois continue"));
const SEND_THREE: Task = own("send-three", words::PRESS_OK, Both("The light blinks 3 times", "A luz pisca 3 vezes"));

const THE_BOX: Both = Both("The motor", "O motor");
const A_REMOTE: Both = Both("An old remote", "Um controle");

const fn way(name: &'static str, words: Both, tasks: &'static [Task]) -> Way {
    Way { name, words, risks_the_old: false, tasks }
}

const fn only(tasks: &'static [Task]) -> Way {
    way("only", words::NOTHING, tasks)
}

/// The last one is for the makers whose way nobody wrote down.
const MAKERS: &[Maker] = &[
    Maker {
        protocol: Protocol::FaacSlh,
        key: "",
        ways: &[
            way("box", THE_BOX, &[OPEN, FIND_BUTTON, FAAC_BOTH, FAAC_RELEASE, SEND_SOME, TRY]),
            way("remote", A_REMOTE, &[MASTER, MASTER_HEAR, SEND_SOME, TRY]),
        ],
    },
    Maker { protocol: Protocol::KeeLoq, key: "Dea_Mio", ways: &[only(&[MANUAL, HIDDEN, NORMAL])] },
    Maker {
        protocol: Protocol::KeeLoq,
        key: "AN-Motors",
        ways: &[
            way("learn", Both("Learn button", "Botão Learn"), &[OPEN, LEARN_ONCE, SEND_OFF, SEND_BLINK, TRY]),
            way("f", Both("F button", "Botão F"), &[ALUTECH]),
        ],
    },
    Maker {
        protocol: Protocol::AlutechAt4n,
        key: "",
        ways: &[only(&[OPEN, F_HOLD, F_LR, FREE, SEND_DOT, F_END, TRY])],
    },
    Maker { protocol: Protocol::KeeLoq, key: "Aprimatic", ways: &[only(&[FOUR, SEND_TWO, BEEP_END, TRY])] },
    Maker {
        protocol: Protocol::KeeLoq,
        key: "DoorHan",
        ways: &[
            way("radio", Both("Radio button", "Botão Radio"), &[FREQUENCY, OPEN, RADIO, SEND_TWICE, WAIT_TEN, TRY]),
            way("r-tr", Both("R/TR button", "Botão R ou TR"), &[FREQUENCY, OPEN, R_TR, SEND_TWICE, WAIT_TEN, TRY]),
            way("remote", A_REMOTE, &[NEAR_DOOR, TWO_ONE, ITS_OWN, SEND_TWICE, TRY]),
            way(
                "copy",
                Both("A saved copy", "Cópia salva"),
                &[NEAR_DOOR, WHICH, COPY_LEFT, COPY_RIGHT, COPY_OWN, SEND_TWICE, TRY],
            ),
        ],
    },
    Maker { protocol: Protocol::SomfyTelis, key: "", ways: &[only(&[PROG_OLD, PROG_NEW, TRY])] },
    Maker {
        protocol: Protocol::KeeLoq,
        key: "BFT",
        ways: &[
            way("remote", A_REMOTE, &[NEAR, CLIP, OLD_ONCE, SEND_LEARN, SEND_PICK, SEND_LEARN_END, TRY]),
            way("box", THE_BOX, &[OPEN, BOARD_MENU, SEND_LEARN, TRY]),
            Way {
                name: "copy-old",
                words: Both("Copy old one", "Copiar antigo"),
                risks_the_old: true,
                tasks: &[SEED_HEAR, OLD_HEAR],
            },
        ],
    },
    Maker {
        protocol: Protocol::CameAtomo,
        key: "",
        ways: &[
            way("remote", A_REMOTE, &[NEAR, OLD_TEN, SEND_FOUR, WAIT_TWENTY, TRY]),
            way("box", THE_BOX, &[OPEN, CHANNEL, SEND_FOUR, CLEAR, TRY]),
        ],
    },
    Maker {
        protocol: Protocol::NiceFlorS,
        key: "",
        ways: &[
            way("remote", A_REMOTE, &[NEAR, SEND_FIVE, OLD_THREE, SEND_SLOW, TRY]),
            way("box", THE_BOX, &[OPEN, LEARN_TWO, SEND_UNTIL_OFF, WAIT_TWO, SEND_THREE, TRY]),
        ],
    },
    Maker { protocol: Protocol::KeeLoq, key: "", ways: &[only(&[MANUAL, NORMAL])] },
];

/// What says which course a remote has. It is apart from the words, which only the parts that teach a person have.
static COURSES: [(Protocol, &str); MAKERS.len()] = {
    let mut courses = [(Protocol::KeeLoq, ""); MAKERS.len()];
    let mut at = 0;
    while at < courses.len() {
        courses[at] = (MAKERS[at].protocol, MAKERS[at].key);
        at += 1;
    }
    courses
};

const NO_STEP: SubghzStep<'static> =
    SubghzStep { name: "", does: SubghzStepDoes::Person, is_old: false, button: "", seconds: 0, times: 0, maker: "" };

/// How many ways and steps there are before this way of this maker, in all of them.
const fn before(course: usize, way: usize) -> (usize, usize) {
    let (mut ways, mut steps, mut maker) = (0, 0, 0);
    while maker <= course && maker < MAKERS.len() {
        let of_it = MAKERS[maker].ways;
        let mut at = 0;
        while at < of_it.len() && (maker < course || at < way) {
            ways += 1;
            steps += of_it[at].tasks.len();
            at += 1;
        }
        maker += 1;
    }
    (ways, steps)
}

const ALL: (usize, usize) = before(MAKERS.len(), 0);

/// Where the ways of each maker begin, and after the last one where they end.
static FIRST_WAY: [u8; MAKERS.len() + 1] = {
    let mut from = [0; MAKERS.len() + 1];
    let mut at = 0;
    while at < from.len() {
        from[at] = before(at, 0).0 as u8;
        at += 1;
    }
    from
};

/// The same for the steps of each way.
static FIRST_STEP: [u8; ALL.0 + 1] = {
    let mut from = [ALL.1 as u8; ALL.0 + 1];
    let (mut maker, mut at) = (0, 0);
    while maker < MAKERS.len() {
        let mut way = 0;
        while way < MAKERS[maker].ways.len() {
            from[at] = before(maker, way).1 as u8;
            (way, at) = (way + 1, at + 1);
        }
        maker += 1;
    }
    from
};

/// The ways of all makers as a program gets them, one maker after the other. A list of them cannot be made in the area,
/// which stays when these words go.
static WAYS: [SubghzWay<'static>; ALL.0] = {
    let mut told = [SubghzWay { name: "", risks_the_old: false }; ALL.0];
    let (mut maker, mut at) = (0, 0);
    while maker < MAKERS.len() {
        let mut way = 0;
        while way < MAKERS[maker].ways.len() {
            let Way { name, risks_the_old, .. } = MAKERS[maker].ways[way];
            told[at] = SubghzWay { name, risks_the_old };
            (way, at) = (way + 1, at + 1);
        }
        maker += 1;
    }
    told
};

/// The steps of all ways, for the same reason.
static STEPS: [SubghzStep<'static>; ALL.1] = {
    let mut told = [NO_STEP; ALL.1];
    let (mut maker, mut at) = (0, 0);
    while maker < MAKERS.len() {
        let mut way = 0;
        while way < MAKERS[maker].ways.len() {
            let tasks = MAKERS[maker].ways[way].tasks;
            let mut task = 0;
            while task < tasks.len() {
                told[at] = tasks[task].told();
                (task, at) = (task + 1, at + 1);
            }
            way += 1;
        }
        maker += 1;
    }
    told
};

/// What each of them needs. Every part asks this, and with the tasks it would have all of their words.
static NEEDS: [Needs; ALL.1] = {
    let mut needs = [Needs::Nothing; ALL.1];
    let (mut maker, mut at) = (0, 0);
    while maker < MAKERS.len() {
        let mut way = 0;
        while way < MAKERS[maker].ways.len() {
            let tasks = MAKERS[maker].ways[way].tasks;
            let mut task = 0;
            while task < tasks.len() {
                needs[at] = match tasks[task].does {
                    Does::Sends(..) => Needs::ToSend,
                    Does::Hears(_) => Needs::ToHear,
                    Does::Chooses => Needs::TheSaved,
                    Does::Person(_) | Does::Waits | Does::Makes(_) => Needs::Nothing,
                };
                (task, at) = (task + 1, at + 1);
            }
            way += 1;
        }
        maker += 1;
    }
    needs
};

fn between(first: &[u8], at: usize) -> Range<usize> {
    first[at].into()..first[at + 1].into()
}

impl Course {
    /// The one for remotes of this kind. `key` is the name of the key of their maker.
    pub fn of(protocol: Protocol, key: &str) -> Self {
        let is_it = |(of, name): &(Protocol, &str)| *of == protocol && (name.is_empty() || *name == key);
        Self(COURSES.iter().position(is_it).unwrap_or(COURSES.len() - 1) as u8)
    }

    pub(crate) fn all() -> impl Iterator<Item = Self> {
        (0..MAKERS.len()).map(|at| Self(at as u8))
    }

    fn maker(self) -> &'static Maker {
        &MAKERS[usize::from(self.0)]
    }

    /// The way with this name, or the first one when nobody says which.
    pub(crate) fn lesson(self, name: &str) -> Option<Lesson> {
        self.lessons().zip(self.told()).find(|(_, way)| name.is_empty() || way.name == name).map(|(lesson, _)| lesson)
    }

    pub(crate) fn lessons(self) -> impl ExactSizeIterator<Item = Lesson> {
        (0..self.ways().len()).map(move |at: usize| Lesson { course: self, at: at as u8 })
    }

    /// The name of the key of the maker, for a protocol that has many.
    pub(crate) fn key(self) -> &'static str {
        COURSES[usize::from(self.0)].1
    }

    /// The ways, as a program gets them.
    pub(crate) fn told(self) -> &'static [SubghzWay<'static>] {
        WAYS.get(self.ways()).unwrap_or_default()
    }

    /// Where they are among those of all makers.
    fn ways(self) -> Range<usize> {
        between(&FIRST_WAY, self.0.into())
    }

    /// The name of a way, so that whoever asks for one can keep it as a number.
    pub(crate) fn way_named(name: &str) -> Option<u8> {
        WAYS.iter().position(|way| way.name == name).map(|at| at as u8)
    }

    pub(crate) fn name_of_way(at: u8) -> &'static str {
        WAYS.get(usize::from(at)).map_or("", |way| way.name)
    }
}

impl Lesson {
    fn way(self) -> &'static Way {
        &self.course.maker().ways[usize::from(self.at)]
    }

    pub fn protocol(self) -> Protocol {
        COURSES[usize::from(self.course.0)].0
    }

    pub fn course(self) -> Course {
        self.course
    }

    /// The name of the key of the maker, for a protocol that has many.
    pub fn key(self) -> &'static str {
        self.course.key()
    }

    /// What the person has that this begins with. Nothing when the maker has no other way.
    pub fn words(self) -> Both {
        self.way().words
    }

    /// Whether the person has to say yes to what it may do to the old remote.
    pub fn risks_the_old(self) -> bool {
        self.way().risks_the_old
    }

    /// The steps, as a program gets them.
    pub fn told(self) -> &'static [SubghzStep<'static>] {
        STEPS.get(self.steps()).unwrap_or_default()
    }

    /// What this step of it needs.
    pub fn needs(self, step: u8) -> Needs {
        NEEDS.get(self.steps().start + usize::from(step)).copied().unwrap_or(Needs::Nothing)
    }

    /// Where they are among those of all ways.
    fn steps(self) -> Range<usize> {
        between(&FIRST_STEP, self.course.ways().start + usize::from(self.at))
    }

    pub fn tasks(self) -> &'static [Task] {
        self.way().tasks
    }
}
