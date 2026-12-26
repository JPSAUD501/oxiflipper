// SPDX-License-Identifier: GPL-3.0-only

//! What each screen looks like.

use oxiflipper_design::{
    Action, Bytes, Content, Detail, Details, Fact, Icon, Line, List, Message, Name, Page, Picture, Progress, Question,
    Reading as Shape, Row, Scroll, Text, Turn, View,
};
use oxiflipper_felica::LiteBlock;
use oxiflipper_ports::NearFault;
use oxiflipper_tags::{Doors, Hearing, Menu, Menus, Reader, Reading, Sort, Wanted, commands, show_saved, why};
use oxiflipper_ui::{Area, Both, Language, NoOptions, Shown, Sight, Target, words::common};
use oxiflipper_ultralight::{Model, Outcome};

use crate::{
    Home, InHand, Inside, Nfc, Opener,
    card::{Acts, Felica, Kind, Lacks, New, Second, Uid},
    facts::{Style, What},
    folder_of,
    screen::{Place, Purpose, Rows, SaveLog, Screen, Undoing},
    work::{Answers, Exchange, Paged, Talked, Unlocked, Wants, Window, Written},
    work::{As, Copied, Data, Entry, Level, Lines, LogWindow, Method, Note, Part, Place as Where, Risk, Secret, There},
};

const READ_CARD: Both = Both("Read a card", "Ler cartão");
const SAVED_ONES: Both = Both("Saved ones", "Os salvos");
const NEW: Both = Both("New", "Novo");
const UNLOCK: Both = Both("Unlock", "Destravar");
const UNSAVED: Both = Both("Unsaved", "Não salvo");
const SAVE_FIRST: Both = Both("Save it first?", "Salvar antes?");
const IS_NOT_SAVED: Both = Both("It is not saved", "Ele não está salvo");

const LOADING: Both = Both("Loading", "Carregando");
const TYPE: Both = Both("Type", "Tipo");
const CHOOSE: Both = Both("Choose", "Escolher");
const READ: Both = Both("Read", "Ler");
const DONE: Both = Both("Done", "Pronto");
const NEXT: Both = Both("Next", "Próximo");
const SAVE: Both = Both("Save", "Salvar");
const SAVED: Both = Both("Saved", "Salvo");
const MORE: Both = Both("More", "Mais");
const GO_ON: Both = Both("Go on", "Continuar");
const GET_THE_REST: Both = Both("Get the rest", "Ler o resto");
const CARD_READ: Both = Both("Card read", "Cartão lido");

const READING: Both = Both("Reading", "Lendo");
const DO_NOT_TAKE: Both = Both("Hold it still", "Não tire o cartão");
const HOLD_STILL: Both = Both("Hold it still", "Não tire");
const CARD_MOVED: Both = Both("The card moved", "O cartão saiu");
const TO_GO_ON: Both = Both("Put it back to go on", "Coloque de volta");
const ANOTHER_CARD: Both = Both("Another card", "É outro cartão");
const FIRST_ONE: Both = Both("Put the first one back", "Coloque o primeiro");
const DOES_NOT_READ: Both = Both("It does not read", "Não está lendo");
const TURN_IT: Both = Both("Turn it or move it a bit", "Vire ou mexa um pouco");
const NOT_YET: Both = Both("It cannot be read yet", "Ainda não dá para ler");

const PRESS_OK: Both = Both("Press OK", "Aperte OK");
const THEN_HOLD: Both = Both("Then hold it to the reader", "E encoste no leitor");
const ONLY_NUMBER: Both = Both("Only its number", "Só o número");
const NOT_SAVED_YET: Both = Both("Not saved yet", "Ainda não salvo");
const TO_READER: Both = Both("Hold it to the reader", "Encoste no leitor");
const READER_HERE: Both = Both("A reader is here", "Tem um leitor");
const READER_ASKED: Both = Both("A reader asked for it", "Um leitor pediu");
const READER_WROTE: Both = Both("The reader wrote", "O leitor escreveu");
const IS_KEPT: Both = Both("It is kept with the card", "Fica com o cartão");
const LOG: Both = Both("Log", "Log");
const SAVE_LOG: Both = Both("Save the log?", "Salvar o log?");
const NEXT_TO_CARDS: Both = Both("In the folder nfc", "Na pasta nfc");
const NOT_SAVED: Both = Both("Not saved", "Não salvou");

const CONTENTS: Both = Both("Contents", "Conteúdo");
const HISTORY: Both = Both("History", "Histórico");
const ALL_FACTS: Both = Both("All facts", "Informações");
const TICKETS: Both = Both("Tickets", "Bilhetes");
const KEYS: Both = Both("Keys", "Chaves");
const PASSWORDS: Both = Both("Passwords", "Senhas");
const TECHNICAL: Both = Both("Technical", "Ficha técnica");
const UNDO: Both = Both("Undo", "Desfazer");
const ANY_PASSWORD: Both = Both("Takes any", "Vale tudo");
const OTHER_TYPE: Both = Both("Other type", "Outro tipo");
const KEY: Both = Both("Key", "Chave");
const NOTHING_IN_IT: Both = Both("Nothing in it", "Não tem nada");
const CARD_EMPTY: Both = Both("The card is empty", "O cartão está vazio");
const ABOUT_IT: Both = Both("About it", "Sobre ele");
const SOME_STAYED: Both = Both("Some parts stayed", "Faltaram partes");
const AS_TEXT: Both = Both("As text", "Em texto");
const AS_HEX: Both = Both("As hex", "Em hex");

const UNDO_CHANGES: Both = Both("Undo the changes?", "Desfazer mudanças?");
const UNDONE: Both = Both("Undone", "Desfeito");
const NOT_UNDONE: Both = Both("Not undone", "Não desfez");

const LOSES_ALL: Both = Both("It loses what it has", "Ele perde o que tem");
const ANOTHER_KIND: Both = Both("Another kind", "É de outro tipo");
const REST_FIRST: Both = Both("Get the rest first", "Falta ler o resto");
const NEEDS_ALL: Both = Both("A copy needs all of it", "A cópia precisa de tudo");
const COPY: Both = Both("Copy", "Copiar");
const SEE_HOW: Both = Both("See how", "Ver como");
const COPYING: Both = Both("Copying", "Copiando");
const PUT_BACK: Both = Both("Put it back", "Coloque de volta");
const GOES_ON: Both = Both("It goes on from there", "Continua de onde parou");
const HAS_PASSWORD: Both = Both("It has a password", "Ele tem senha");
const TYPE_TO_GO_ON: Both = Both("Type it to go on", "Digite para continuar");
const PASSWORD: Both = Both("Password", "Senha");
const NO_PLACE: Both = Both("It has no place for it", "Ele não tem lugar");
const CAN_PREPARE: Both = Both("One can be made", "Dá para criar um");
const PREPARE: Both = Both("Prepare", "Preparar");
const PREPARE_IT: Both = Both("Prepare it?", "Preparar?");
const IT_STAYS: Both = Both("It stays on the tag", "Isso fica na tag");
const PART_OF_IT: Both = Both("Part of it", "Uma parte");
const NO_ROOM_FOR_ALL: Both = Both("No room for all of it", "Não coube tudo");
const NOT_ALL_READ: Both = Both("It was not all read", "Não foi todo lido");
const LOCKED_FOR_GOOD: Both = Both("Locked for good", "Travado para sempre");
const TRY_ANOTHER: Both = Both("Try another one", "Tente com outro");
const NOT_TAKEN: Both = Both("It did not take it", "Ele não aceitou");
const NO_TAG: Both = Both("No tag came", "Nenhuma tag veio");
const HOLD_AND_TRY: Both = Both("Hold it still and try again", "Encoste bem e repita");
const COPIED: Both = Both("Copied", "Copiado");
const READ_BACK: Both = Both("Read back, and it is equal", "Conferido, está igual");
const SAME: Both = Both("It is the same", "Já é igual");
const NOTHING_CHANGED: Both = Both("Nothing was changed", "Nada mudou");
const NOTHING_WRITTEN: Both = Both("Nothing was written", "Nada foi gravado");
const ANOTHER: Both = Both("Another", "Outro");

const OTHER_NTAG: Both = Both("Other NTAG", "Outro NTAG");
const OTHER_SLIX: Both = Both("Other SLIX-L", "Outro SLIX-L");
const ITS_READER: Both = Both("Its reader", "Leitor dele");
const AMIIBO: Both = Both("Amiibo", "Amiibo");
const XIAOMI: Both = Both("Xiaomi filter", "Filtro Xiaomi");
const TONIEBOX: Both = Both("Toniebox", "Toniebox");
const TYPE_KEY: Both = Both("Type a key", "Digitar chave");
const TYPE_IT: Both = Both("Type it", "Digitar");
const TO_ITS_READER: Both = Both("Hold it to its reader", "Encoste no leitor dele");
const READER_SAYS_IT: Both = Both("The reader says it", "O leitor diz a senha");
const DID_NOT_SAY: Both = Both("It did not say it", "Ele não disse");
const TAKE_IT_OFF: Both = Both("Take it off, then again", "Tire e encoste de novo");
const FROM: Both = Both("From", "De onde");
const IF_WRONG: Both = Both("If it is wrong", "Se errar");
const ITS_NUMBER: Both = Both("Its number", "Do número");
const YOU: Both = Both("You", "Você");
const NO_LIMIT: Both = Both("No limit", "Sem limite");
const UNKNOWN: Both = Both("Unknown", "Desconhecido");
const TO_BACK: Both = Both("Hold it to the back", "Encoste atrás");
const THEN_STILL: Both = Both("Then hold it still", "E não tire");
const UNLOCKING: Both = Both("Unlocking", "Destravando");
const ALL_OPEN: Both = Both("All of it is open", "Abriu tudo");
const PART_OPEN: Both = Both("Part of it is open", "Abriu uma parte");
const IS_OPEN: Both = Both("It is open", "Abriu");
const WAS_OPEN: Both = Both("It was open already", "Já estava aberto");
const WRONG_PASSWORD: Both = Both("Wrong password", "Senha errada");
const NOTHING_OPENED: Both = Both("Nothing was opened", "Nada foi aberto");
const NO_PASSWORD: Both = Both("It has no password", "Ele não tem senha");
const NOT_THIS_KIND: Both = Both("This kind cannot have one", "Esse tipo não usa");
const SEE_IT: Both = Both("See it", "Ver");
const NOT_RIGHT: Both = Both("Starts with E0", "Começa com E0");
const COULD_LOCK: Both = Both("It could lock itself", "Ele poderia travar");

const SPEAKS: Both = Both("It answers as", "Responde como");
const ANSWERED: Both = Both("It answered", "Ele respondeu");
const STOPPED: Both = Both("It stopped answering", "Parou de responder");
const BROKEN_ANSWER: Both = Both("The answer was broken", "Resposta com erro");
const TOO_LONG: Both = Both("The answer is too long", "Resposta longa demais");
const WRITTEN: Both = Both("Written", "Gravado");
const NO_SUCH_PAGE: Both = Both("It has no such page", "Ele não tem essa");
const IS_HIDDEN: Both = Both("It never shows this one", "Ele não mostra essa");
const WOULD_LOCK: Both = Both("It would be for good", "Seria para sempre");

const NFC: Both = Both("NFC", "NFC");
const NO_ANSWER: Both = Both("NFC does not answer", "NFC não responde");
const OFF_AND_ON: Both = Both("Turn it off and on", "Desligue e ligue");

/// Before a reader said anything.
pub(crate) fn no_log() -> LogWindow {
    LogWindow { frames: 0, before: 0, after: 0, text: Text::default() }
}

/// A way to read a card, as a person chooses it.
type Way = (KindName, As);

#[derive(Clone, Copy)]
pub(crate) struct KindName(Both, &'static str);

const fn way(words: Both, standard: &'static str, ways: As) -> Way {
    (KindName(words, standard), ways)
}

/// The kinds that a reading can be told to look for: all of them, or only those that this card also speaks.
pub(crate) const fn kinds(of: Option<Kind>) -> &'static [Way] {
    const BANK: Way = way(Both("Bank card", "De banco"), "", As::Bank);
    const DESFIRE: Way = way(Both("DESFire", "DESFire"), "", As::Desfire);
    const TYPE_4: Way = way(Both("Type 4", "Type 4"), "", As::Type4);
    const NTAG_4XX: Way = way(Both("NTAG 4xx", "NTAG 4xx"), "", As::Ntag4xx);
    const V: Way = way(Both("Any NFC-V", "NFC-V"), "", As::V);
    const A: Way = way(Both("Any NFC-A", "NFC-A"), "ISO 14443-3A", As::A);
    const BLOCKS_A: Way = way(Both("14443-4A", "14443-4A"), "ISO", As::BlocksA);
    const B: Way = way(Both("Any NFC-B", "NFC-B"), "ISO 14443-3B", As::B);
    const BLOCKS_B: Way = way(Both("14443-4B", "14443-4B"), "ISO", As::BlocksB);
    const SLIX: Way = way(Both("SLIX", "SLIX"), "", As::Slix);
    const NTAG: Way = way(Both("NTAG", "NTAG"), "Ultralight", As::Ultralight);
    const ALL: &[Way] = &[
        NTAG,
        BANK,
        DESFIRE,
        way(Both("Plus", "Plus"), "", As::Plus),
        way(Both("FeliCa", "FeliCa"), "", As::Felica),
        NTAG_4XX,
        TYPE_4,
        SLIX,
        way(Both("ST25TB", "ST25TB"), "", As::St25tb),
        V,
        A,
        BLOCKS_A,
        B,
        BLOCKS_B,
    ];
    match of {
        None => ALL,
        Some(Kind::Desfire { .. }) => &[DESFIRE, TYPE_4, A, BLOCKS_A],
        Some(Kind::Bank) => &[BANK, A, BLOCKS_A],
        Some(Kind::Type4 | Kind::Ntag4xx(_)) => &[NTAG_4XX, TYPE_4, A, BLOCKS_A],
        Some(Kind::Plus(_) | Kind::A { has_blocks: true }) => &[A, BLOCKS_A],
        Some(Kind::Ultralight { .. }) => &[NTAG, A],
        Some(Kind::Slix(_)) => &[SLIX, V],
        Some(Kind::B { has_blocks: true }) => &[B, BLOCKS_B],
        Some(_) => &[],
    }
}

/// Whether the log around this byte is here, with enough of it to fill the display.
pub(crate) fn is_in(window: Option<&LogWindow>, at: u32) -> bool {
    /// More than one page of the smallest letters.
    const PAGE: u32 = 200;
    window.is_some_and(|window| {
        let end = window.before + window.text.as_str().len() as u32;
        at >= window.before && (window.after == 0 || at + PAGE < end)
    })
}

fn message<'a>(picture: Picture<'a>, heading: &'a str, body: &'a str) -> Message<'a> {
    Message { picture, heading, body, progress: None }
}

type Showing<'a> = dyn Fn(usize, &mut dyn FnMut(Row<'_>)) + 'a;

fn list<'a>(count: usize, selected: usize, row: &'a Showing<'a>) -> List<'a> {
    List { count, selected, row, empty: None }
}

/// "11 of 16 parts".
fn parts(read: u32, total: u32, language: Language) -> Text<48> {
    match language {
        Language::English => Text::from_format(format_args!("{read} of {total} parts")),
        Language::Portuguese => Text::from_format(format_args!("{read} de {total} partes")),
    }
}

fn percent(done: u32, total: u32) -> Progress {
    match total {
        0 => Progress::Unknown,
        total => Progress::Known((u64::from(done) * 100 / u64::from(total)).min(100) as u8),
    }
}

pub(crate) fn show(area: &Nfc, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let language = sight.language();
    let style = Style::of(sight.settings);
    let name = area.hand.name(style);
    let name = name.as_str();
    match &area.screen {
        Screen::At(place) => show_place(area, *place, name, to, sight),
        Screen::Read { hearing } => show_read(*hearing, to, sight),
        Screen::Reading { place, done, total, .. } => {
            let count = if *total > 0 { parts(*done, *total, language) } else { Text::default() };
            let (heading, body) = match place {
                Where::Here => (DO_NOT_TAKE, count.as_str()),
                Where::Away => (CARD_MOVED, sight.say(TO_GO_ON)),
                Where::Another => (ANOTHER_CARD, sight.say(FIRST_ONE)),
                Where::Unclear => (DOES_NOT_READ, sight.say(TURN_IT)),
            };
            let message = Message {
                progress: Some(percent(*done, *total)),
                ..message(Picture::Receiving(Icon::Card), sight.say(heading), body)
            };
            stoppable("reading", View::new(sight.say(READING), Content::Message(message)), to, sight);
        }
        Screen::Naming { naming, .. } => naming.show(&Wanted { language, ..area.wanted() }, to),
        Screen::Saved { name, problem } => show_saved(name.as_str(), *problem, to, language),
        Screen::Opening | Screen::Editing { .. } | Screen::Finding { .. } => {
            to.view("opening", &View::new(Name(name), Content::Loading(sight.say(common::OPENING))));
        }
        Screen::Keeping => to.view("keeping", &View::new(Name(name), Content::Loading(sight.say(LOADING)))),
        Screen::Storing { new: None, .. } => {
            to.view("making", &View::new(Name(name), Content::Loading(sight.say(LOADING))));
        }
        Screen::Making(new) | Screen::Storing { new: Some((new, _)), .. } => {
            to.view("making", &View::new(new.label(), Content::Loading(sight.say(LOADING))));
        }
        Screen::NotYet => {
            let kind = area.hand.card().map(|hand| hand.kind.name(language)).unwrap_or_default();
            let content = Content::Message(message(Picture::Icon(Icon::Card), sight.say(NOT_YET), kind.as_str()));
            to.view("not.yet", &View::new(sight.say(NFC), content));
        }
        Screen::Use { log, shown: Some(scroll), .. } => {
            show_log(Some(log), scroll, Some(Action::press(sight.say(common::CLOSE))), "use.log", to, sight);
        }
        Screen::Use { reader, wrote, .. } => show_use(area, *reader, *wrote, name, to, sight),
        Screen::Details { scroll } => {
            if let Some(hand) = area.hand.card() {
                hand.details(style).show(name, folder_of(hand), scroll, to, language);
            }
        }
        Screen::Inside { selected, .. } => show_inside(area, *selected, name, to, sight),
        Screen::Part { part, lines, scroll } => show_part(*part, lines.as_ref(), scroll, name, to, sight),
        Screen::Contents(rows) => show_contents(rows, to, sight),
        Screen::Data { data, window, scroll, is_text } => {
            show_data(area, *data, window.as_ref(), scroll, *is_text, to, sight);
        }
        Screen::Log { window, scroll } => {
            let save = Action::press(sight.say(SAVE));
            show_log(window.as_ref(), scroll, Some(save), "log", to, sight);
        }
        Screen::SaveLog(saving) => {
            let save = Some(Action::press(sight.say(SAVE)).commits());
            let content = |icon, heading, body| Content::Message(message(Picture::Icon(icon), heading, body));
            let (action, content) = match saving {
                SaveLog::Asked => (save, content(Icon::Folder, sight.say(SAVE_LOG), sight.say(NEXT_TO_CARDS))),
                SaveLog::Going => (None, Content::Loading(sight.say(LOADING))),
                SaveLog::Done => (None, content(Icon::Check, sight.say(SAVED), "")),
                SaveLog::Failed(code) => (save, content(Icon::Warning, sight.say(NOT_SAVED), sight.say(why(*code)))),
            };
            to.view("log.save", &View { action, ..View::new(Name(name), content) });
        }
        Screen::Undoing(undoing) => {
            let (icon, heading, body) = match undoing {
                Undoing::Going(_) => {
                    let content = Content::Loading(sight.say(LOADING));
                    return to.view("undo.over", &View::new(Name(name), content));
                }
                Undoing::Done => (Icon::Check, UNDONE, ""),
                Undoing::Failed(code) => (Icon::Warning, NOT_UNDONE, sight.say(why(*code))),
            };
            let content = Content::Message(message(Picture::Icon(icon), sight.say(heading), body));
            let action =
                matches!(undoing, Undoing::Failed(_)).then(|| Action::press(sight.say(common::TRY_AGAIN)).commits());
            to.view("undo.over", &View { action, ..View::new(Name(name), content) });
        }
        Screen::Numbers { selected, .. } => show_numbers(area, *selected, name, to, sight),
        Screen::Bytes { keyboard, number } => {
            let words = commands(language, DONE, NOT_RIGHT);
            to.view("bytes", &View::new(sight.say(number.words()), Content::Keyboard { keyboard, words }));
        }
        Screen::CopyReady { there, is_looking } => show_copy_ready(area, *there, *is_looking, name, to, sight),
        Screen::Copying { to: There { uid, .. }, over: None, .. } if uid.bytes().is_empty() => {
            let message = message(Picture::Emitting(Icon::Card), sight.say(TO_BACK), sight.say(THEN_STILL));
            stoppable("copy", View::new(Name(name), Content::Message(message)), to, sight);
        }
        Screen::Copying { place, done, total, over: None, .. } => {
            let (heading, body) = match place {
                Where::Here | Where::Unclear => (COPYING, HOLD_STILL),
                Where::Away => (PUT_BACK, GOES_ON),
                Where::Another => (ANOTHER_CARD, FIRST_ONE),
            };
            let message = Message {
                progress: Some(percent(*done, *total)),
                ..message(Picture::Emitting(Icon::Card), sight.say(heading), sight.say(body))
            };
            stoppable("copy", View::new(Name(name), Content::Message(message)), to, sight);
        }
        Screen::Copying { over: Some(copied), .. } => show_copied(*copied, name, to, sight),
        Screen::Password { keyboard, purpose } => {
            let is_key = *purpose == Purpose::Open && area.hand.card().is_some_and(|hand| crate::has_key(hand.kind));
            let title = sight.say(if is_key { KEY } else { PASSWORD });
            let words = commands(language, NEXT, NOT_RIGHT);
            to.view("password.type", &View::new(title, Content::Keyboard { keyboard, words }));
        }
        Screen::Listening { says_nothing, .. } => {
            let (heading, body) =
                if *says_nothing { (DID_NOT_SAY, TAKE_IT_OFF) } else { (TO_ITS_READER, READER_SAYS_IT) };
            let message = message(Picture::Emitting(Icon::Badge), sight.say(heading), sight.say(body));
            stoppable("listen", View::new(Name(name), Content::Message(message)), to, sight);
        }
        Screen::OpenReady { prepared, .. } => show_open_ready(area, *prepared, name, to, sight),
        Screen::Unlocking { is_here, .. } => {
            let message = match is_here {
                true => Message {
                    progress: Some(Progress::Unknown),
                    ..message(Picture::Emitting(Icon::Key), sight.say(DO_NOT_TAKE), sight.say(UNLOCKING))
                },
                false => message(Picture::Emitting(Icon::Key), sight.say(TO_BACK), sight.say(THEN_STILL)),
            };
            stoppable("opening.tag", of_tag(name, Content::Message(message), sight), to, sight);
        }
        Screen::Unlocked(unlocked) => show_unlocked(*unlocked, name, to, sight),
        Screen::Speaks { lines, scroll } => {
            show_facts("speaks", View::new(sight.say(SPEAKS), Content::Loading("")), lines, scroll, to, sight);
        }
        Screen::NoTag => {
            let content = Content::Message(message(Picture::Icon(Icon::Card), sight.say(NO_TAG), ""));
            to.view("speaks.none", &View::new(sight.say(NFC), content));
        }
        Screen::Talking { over: None, .. } => {
            let message = message(Picture::Emitting(Icon::Card), sight.say(TO_BACK), sight.say(THEN_STILL));
            stoppable("talk", View::new(sight.say(NFC), Content::Message(message)), to, sight);
        }
        Screen::Talking { exchange, over: Some((_, answers, talked)) } => {
            show_talked(exchange, answers, *talked, to, sight);
        }
        Screen::Page { page, write, over } => show_page(*page, *write, over.as_ref(), to, sight),
        Screen::Failed { details: None, .. } => {
            let message = message(Picture::Icon(Icon::Warning), sight.say(NO_ANSWER), sight.say(OFF_AND_ON));
            let action = Some(Action::press(sight.say(common::TRY_AGAIN)));
            let more = Some(sight.say(common::DETAILS));
            to.view("failed", &View { action, more, ..View::new(sight.say(NFC), Content::Message(message)) });
        }
        Screen::Failed { fault, details: Some(scroll) } => {
            let text = match fault {
                Some(NearFault::Bus) => "ST25R3916: SPI",
                Some(NearFault::WrongChip) => "ST25R3916: IC identity (3F)",
                Some(NearFault::Oscillator) => "ST25R3916: oscillator (31)",
                Some(NearFault::Stuck) => "ST25R3916: interrupts (1A-1D)",
                None => "ST25R3916",
            };
            to.view("failed.details", &View::new(sight.say(NFC), Content::Page(Page::new(text, scroll))));
        }
        Screen::Broken { broken, details: None } => broken.show(Name(name).into(), to, language),
        Screen::Broken { broken, details: Some(scroll) } => {
            broken.show_details(Name(name).into(), scroll, to, language)
        }
    }
}

/// With the name of the tag, once it is known.
fn of_tag<'a>(name: &'a str, content: Content<'a>, sight: &Sight<'_, NoOptions>) -> View<'a> {
    match name {
        "" => View::new(sight.say(UNLOCK), content),
        name => View::new(Name(name), content),
    }
}

fn show_talked(
    exchange: &Exchange,
    answers: &Answers,
    talked: Talked,
    to: &mut Shown<'_>,
    sight: &Sight<'_, NoOptions>,
) {
    let (icon, heading) = match talked {
        Talked::All => (Icon::Check, ANSWERED),
        Talked::Nobody => (Icon::Card, NO_TAG),
        Talked::OtherKind => (Icon::Card, ANOTHER_KIND),
        Talked::Silence => (Icon::Warning, STOPPED),
        Talked::Damaged => (Icon::Warning, BROKEN_ANSWER),
        Talked::TooLong => (Icon::Warning, TOO_LONG),
    };
    let count = Text::<16>::from_format(format_args!("{} / {}", answers.count, exchange.commands.count));
    let content = Content::Message(message(Picture::Icon(icon), sight.say(heading), count.as_str()));
    to.view("talk.over", &View::new(sight.say(NFC), content));
}

fn show_page(
    page: u16,
    write: Option<Written>,
    over: Option<&(Uid, Paged)>,
    to: &mut Shown<'_>,
    sight: &Sight<'_, NoOptions>,
) {
    let title = match sight.language() {
        Language::English => Text::<16>::from_format(format_args!("Page {page}")),
        Language::Portuguese => Text::from_format(format_args!("Página {page}")),
    };
    let Some((_, paged)) = over else {
        let picture = if write.is_some() { Picture::Emitting(Icon::Card) } else { Picture::Receiving(Icon::Card) };
        let message = message(picture, sight.say(TO_BACK), sight.say(THEN_STILL));
        return stoppable("page", View::new(title.as_str(), Content::Message(message)), to, sight);
    };
    let bytes;
    let nothing = if write.is_some() { sight.say(NOTHING_WRITTEN) } else { "" };
    let (icon, heading, body) = match paged {
        Paged::Over(Outcome::Read(page)) => {
            bytes = Line::from_format(format_args!("{}", crate::card::Hex(page)));
            (Icon::Check, bytes.as_str(), "")
        }
        Paged::Over(Outcome::Written(page)) => {
            bytes = Line::from_format(format_args!("{}", crate::card::Hex(page.as_ref().map_or(&[], |page| page))));
            (Icon::Check, sight.say(WRITTEN), bytes.as_str())
        }
        Paged::Over(Outcome::Same) => (Icon::Check, sight.say(SAME), sight.say(NOTHING_CHANGED)),
        Paged::Over(Outcome::NotTaken(_)) => (Icon::Warning, sight.say(NOT_TAKEN), sight.say(HOLD_AND_TRY)),
        Paged::Over(Outcome::Password) => (Icon::Lock, sight.say(HAS_PASSWORD), nothing),
        Paged::Over(Outcome::Locked) => (Icon::Lock, sight.say(LOCKED_FOR_GOOD), nothing),
        Paged::Over(Outcome::NoSuchPage) => (Icon::Card, sight.say(NO_SUCH_PAGE), nothing),
        Paged::Over(Outcome::Hidden) => (Icon::Lock, sight.say(IS_HIDDEN), nothing),
        Paged::Over(Outcome::ForGood) => (Icon::Warning, sight.say(WOULD_LOCK), nothing),
        Paged::Another => (Icon::Card, sight.say(ANOTHER_CARD), nothing),
        Paged::OtherKind => (Icon::Card, sight.say(ANOTHER_KIND), nothing),
        Paged::Nobody => (Icon::Card, sight.say(NO_TAG), nothing),
        Paged::Unclear => (Icon::Warning, sight.say(DOES_NOT_READ), sight.say(HOLD_AND_TRY)),
    };
    let content = Content::Message(message(Picture::Icon(icon), heading, body));
    to.view("page.over", &View::new(title.as_str(), content));
}

/// Something that goes on, and that Back stops.
fn stoppable(name: &'static str, view: View<'_>, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    to.view(name, &View { back: Some(sight.say(common::STOP)), ..view });
}

fn show_read(hearing: Hearing, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    Reading { sort: Sort::Card, hearing, has_pins: false }.show(to, sight.language());
}

fn show_place(area: &Nfc, place: Place, name: &str, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let language = sight.language();
    let open = Action::press(sight.say(common::OPEN));
    let choose = Action::press(sight.say(CHOOSE));
    match place {
        Place::Home(selected) => {
            let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                let Some(row) = area.homes().get(at) else { return };
                let (words, icon) = match row {
                    Home::Read => (READ_CARD, Icon::Read),
                    Home::Saved => (SAVED_ONES, Icon::Folder),
                    Home::New => (NEW, Icon::Plus),
                    Home::Unlock => (UNLOCK, Icon::Lock),
                    Home::Waiting => (UNSAVED, Icon::Card),
                };
                // A card with a file only has to be written there.
                let writes = *row == Home::Waiting && area.hand.path().is_some();
                let action = if writes { Action::press(sight.say(SAVE)).commits() } else { open };
                show(Row::new(sight.say(words), action).icon(icon));
            };
            let content = Content::List(list(area.homes().len(), selected, &row));
            to.view("home", &View::new(sight.say(Nfc::CARD.title), content));
        }
        Place::Kinds { of_card, row: selected } => {
            let kinds = kinds(area.hand.card().filter(|_| of_card).map(|hand| hand.kind));
            let read = Action::press(sight.say(READ));
            let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                let Some((KindName(words, standard), ways)) = kinds.get(at) else { return };
                let row = Row::new(sight.say(*words), read);
                show(match *standard {
                    "" => row.detail(Detail::Chosen(*ways == area.ways)),
                    standard => row.detail(Detail::Text(standard.into())),
                });
            };
            to.view("kind", &View::new(sight.say(TYPE), Content::List(list(kinds.len(), selected, &row))));
        }
        Place::Found(selected) => {
            if let Some(hand) = area.hand.card() {
                show_found(hand, selected, name, to, sight);
            }
        }
        Place::Ready => {
            let is_number = area.hand.card().is_some_and(|hand| hand.kind.acts() == Acts::Number);
            let heading = if is_number { ONLY_NUMBER } else { PRESS_OK };
            let content = Content::Invite(message(Picture::Icon(Icon::Card), sight.say(heading), sight.say(THEN_HOLD)));
            let action = Some(Action::press(sight.say(common::USE)).sends());
            to.view(
                "ready",
                &View { more: Some(sight.say(common::DETAILS)), action, ..View::new(Name(name), content) },
            );
        }
        Place::More(selected) | Place::Edit(selected) => {
            let Some(hand) = area.hand.card() else { return };
            let is_favorite =
                area.thing().is_some_and(|thing| sight.favorites.row(&Target::Thing(thing.path)).is_some());
            let (view, menu) = match place {
                Place::More(_) => ("more", Menu::Found),
                _ => ("edit", Menu::Saved),
            };
            Menus::of(hand, menu).show(view, name, selected, is_favorite, to, language);
        }
        Place::Add(selected) => {
            let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                let Some(new) = New::ALL.get(at) else { return };
                let name = new.label();
                let row = Row::new(name, choose);
                show(match new {
                    New::A { is_long: true } => row.detail(Detail::Text("7 bytes".into())),
                    New::A { is_long: false } => row.detail(Detail::Text("4 bytes".into())),
                    // The size is what tells these two apart, and it would be cut off the end of the name.
                    New::Ultralight(Model::NtagI2cPlus1k, _) => {
                        Row::new("NTAG I2C+", choose).detail(Detail::Text("1K".into()))
                    }
                    New::Ultralight(Model::NtagI2cPlus2k, _) => {
                        Row::new("NTAG I2C+", choose).detail(Detail::Text("2K".into()))
                    }
                    New::Ultralight(..) => row,
                });
            };
            to.view("add", &View::new(sight.say(TYPE), Content::List(list(New::ALL.len(), selected, &row))));
        }
        Place::Undo(selected) => {
            let answers = [Action::press(sight.say(common::KEEP)), Action::press(sight.say(UNDO)).commits()];
            let question =
                Question { icon: Icon::Turn, thing: Name(name), words: "", by: "", answers: &answers, selected };
            to.view("undo", &View::new(sight.say(UNDO_CHANGES), Content::Question(question)));
        }
        Place::Prepare(uid, selected) => {
            let answers = [Action::press(sight.say(common::NO)), Action::press(sight.say(PREPARE)).commits()];
            let tag = Line::from_format(format_args!("DESFire {}", crate::card::Hex(uid.bytes())));
            let (icon, thing, words) = (Icon::Card, Name(tag.as_str()), sight.say(IT_STAYS));
            let question = Question { icon, thing, words, by: "", answers: &answers, selected };
            to.view("copy.prepare", &View::new(sight.say(PREPARE_IT), Content::Question(question)));
        }
        Place::Losing(_, selected) => {
            let answers = [Action::press(sight.say(SAVE)), Action::press(sight.say(GO_ON)).commits()];
            let words = sight.say(IS_NOT_SAVED);
            let question = Question { icon: Icon::Card, thing: Name(name), words, by: "", answers: &answers, selected };
            to.view("losing", &View::new(sight.say(SAVE_FIRST), Content::Question(question)));
        }
        Place::Unlocks(selected) => Doors::Unlock.show(sight.menu(), selected, to, language),
        Place::Open(selected) => {
            let openers = area.openers();
            let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                let Some(opener) = openers.get(at) else { return };
                let words = match opener {
                    Opener::ItsReader => ITS_READER,
                    Opener::Amiibo => AMIIBO,
                    Opener::Xiaomi => XIAOMI,
                    Opener::Toniebox => TONIEBOX,
                    Opener::TypeKey => TYPE_KEY,
                    Opener::TypeIt => TYPE_IT,
                };
                show(Row::new(sight.say(words), choose));
            };
            let title = match area.wants {
                Wants::Hand => GET_THE_REST,
                Wants::Ntag => OTHER_NTAG,
                Wants::SlixL => OTHER_SLIX,
            };
            to.view("open", &View::new(sight.say(title), Content::List(list(openers.len(), selected, &row))));
        }
        // Those that have more on them are screens of their own.
        Place::Read
        | Place::Naming
        | Place::Details
        | Place::Inside(_)
        | Place::Part(_)
        | Place::Contents(..)
        | Place::Data(_)
        | Place::Log
        | Place::Numbers(_)
        | Place::CopyReady
        | Place::OpenReady => {}
    }
}

fn show_found(hand: &InHand, selected: usize, name: &str, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let count = parts(hand.read.into(), hand.total.into(), sight.language());
    let title = match (hand.is_whole(), sight.settings.turn) {
        (true, _) => sight.say(CARD_READ),
        (false, _) if hand.total == 0 => sight.say(PART_OF_IT),
        (false, Turn::Portrait) => count.as_str().rsplit_once(' ').map_or("", |(numbers, _)| numbers),
        (false, _) => count.as_str(),
    };
    let second = match hand.second() {
        Second::Use => Action::press(sight.say(common::USE)).sends(),
        Second::Details => Action::press(sight.say(common::DETAILS)),
        Second::GoOn => Action::press(sight.say(GO_ON)),
        Second::Rest => Action::press(sight.say(UNLOCK)),
    };
    let actions = [Action::press(sight.say(SAVE)), second, Action::press(sight.say(MORE))];
    let found = oxiflipper_design::Found { icon: Icon::Card, thing: Name(name), actions: &actions, selected };
    to.view("found", &View::new(title, Content::Found(found)));
}

fn show_use(area: &Nfc, reader: Reader, wrote: bool, name: &str, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let hand = area.hand.card();
    let kind = hand.map(|hand| hand.kind.name(sight.language())).unwrap_or_default();
    let uid = Line::from_format(format_args!("{}", crate::card::Hex(hand.map_or(&[], |hand| hand.uid.bytes()))));
    let (heading, body) = match reader {
        _ if wrote => (sight.say(READER_WROTE), sight.say(IS_KEPT)),
        Reader::Near => (sight.say(READER_HERE), sight.say(HOLD_STILL)),
        Reader::Asked => (sight.say(READER_ASKED), sight.say(HOLD_STILL)),
        Reader::Unknown => match hand {
            Some(hand) if hand.kind.acts() == Acts::Number => (sight.say(ONLY_NUMBER), uid.as_str()),
            // Its kind and its number are the title already.
            Some(hand) if hand.path.is_none() => (sight.say(NOT_SAVED_YET), sight.say(TO_READER)),
            _ => (kind.as_str(), sight.say(TO_READER)),
        },
    };
    let content = Content::Message(message(Picture::Emitting(Icon::Badge), heading, body));
    let action = (reader == Reader::Asked).then(|| Action::press(sight.say(LOG)));
    let more = Some(sight.say(common::DETAILS));
    stoppable("use", View { action, more, ..View::new(Name(name), content) }, to, sight);
}

fn show_inside(area: &Nfc, selected: usize, name: &str, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let open = Action::press(sight.say(common::OPEN));
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
        let Some(row) = area.inside().nth(at) else { return };
        let words = match row {
            Inside::Known => ALL_FACTS,
            Inside::Tickets => TICKETS,
            Inside::History => HISTORY,
            Inside::Contents => CONTENTS,
            Inside::Keys => KEYS,
            Inside::Passwords => PASSWORDS,
            Inside::Technical => TECHNICAL,
            Inside::Log => LOG,
            Inside::Undo => UNDO,
            Inside::OtherType => OTHER_TYPE,
            Inside::AnyPassword => {
                let takes = area.hand.card().and_then(|hand| hand.has.takes_any).unwrap_or(false);
                let change = Action::press(sight.say(common::CHANGE));
                let change = if area.hand.path().is_some() { change.commits() } else { change };
                return show(Row::new(sight.say(ANY_PASSWORD), change).detail(Detail::Switch(takes)));
            }
        };
        show(Row::new(sight.say(words), open));
    };
    to.view("inside", &View::new(Name(name), Content::Menu(list(area.inside().count(), selected, &row))));
}

fn show_facts(
    name: &'static str,
    title: View<'_>,
    lines: &Lines,
    scroll: &Scroll,
    to: &mut Shown<'_>,
    sight: &Sight<'_, NoOptions>,
) {
    let mut facts = [const { Fact::new("", "") }; Lines::MOST];
    let mut count = 0;
    for (place, (name, value)) in facts.iter_mut().zip(lines.iter()) {
        *place = Fact::new(sight.say(name), value);
        count += 1;
    }
    let content = Content::Details(Details { facts: &facts[..count], scroll });
    let action = lines.opens.map(|_| Action::press(sight.say(CONTENTS)));
    to.view(name, &View { content, action, ..title });
}

fn show_part(
    part: Part,
    lines: Option<&Lines>,
    scroll: &Scroll,
    name: &str,
    to: &mut Shown<'_>,
    sight: &Sight<'_, NoOptions>,
) {
    let loading = || Content::Loading(sight.say(LOADING));
    let (view, title) = match part {
        Part::Known => ("known", View::new(Name(name), loading())),
        Part::Technical => ("technical", View::new(Name(name), loading())),
        Part::Secrets => ("card.keys", View::new(Name(name), loading())),
        Part::Stayed => ("part", View::new(sight.say(SOME_STAYED), loading())),
        Part::Ticket(_) => ("part", View::new(sight.say(What::Ticket.words()), loading())),
        Part::Use(_) => ("part", View::new(sight.say(HISTORY), loading())),
        Part::About | Part::Application(_) | Part::File(..) | Part::System(_) | Part::Service(..) | Part::Block(_) => {
            ("part", View::new(sight.say(ABOUT_IT), loading()))
        }
    };
    match lines {
        Some(lines) => show_facts(view, title, lines, scroll, to, sight),
        None => to.view(view, &title),
    }
}

fn show_contents(rows: &Rows, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let title = sight.say(match rows.level {
        Level::Tickets => TICKETS,
        Level::History => HISTORY,
        Level::Top | Level::Application(_) | Level::System(_) | Level::Area(..) | Level::Records(..) => CONTENTS,
    });
    let Some(count) = rows.count else {
        return to.view("contents", &View::new(title, Content::Loading(sight.say(LOADING))));
    };
    let open = Action::press(sight.say(common::OPEN));
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match rows.get(at) {
        Some(Entry { name, note, .. }) => {
            let row = Row::new(Name(name.as_str()), open);
            show(match note {
                Note::None => row,
                Note::Key => row.detail(Detail::Text(sight.say(KEY).into())),
                Note::Text(text) => row.detail(Detail::Text(Name(text.as_str()).into())),
            });
        }
        None => show(Row::fact("…", "")),
    };
    let empty = Some(message(Picture::Icon(Icon::Card), sight.say(NOTHING_IN_IT), sight.say(CARD_EMPTY)));
    let list = List { count, selected: rows.selected, row: &row, empty };
    to.view("contents", &View::new(title, Content::List(list)));
}

fn show_data(
    area: &Nfc,
    data: Data,
    window: Option<&Window>,
    scroll: &Scroll,
    is_text: bool,
    to: &mut Shown<'_>,
    sight: &Sight<'_, NoOptions>,
) {
    let title = sight.say(CONTENTS);
    let Some(window) = window else {
        return to.view("data", &View::new(title, Content::Loading(sight.say(LOADING))));
    };
    if window.total == 0 {
        let message = message(Picture::Icon(Icon::Card), sight.say(NOTHING_IN_IT), sight.say(CARD_EMPTY));
        return to.view("data", &View::new(title, Content::Message(message)));
    }
    let kind = area.hand.card().map(|hand| hand.kind);
    let action = Some(Action::press(sight.say(if is_text { AS_HEX } else { AS_TEXT })));
    if is_text {
        let mut text = Text::<{ Window::ROOM }>::default();
        let here = (window.total - window.from.min(window.total)).min(Window::ROOM as u32);
        for at in 0..here as usize {
            let byte = window.get(window.from as usize + at).filter(|byte| (0x20..0x7F).contains(byte));
            text.push(byte.map_or('.', char::from));
        }
        let after = window.total.saturating_sub(window.from + here) as usize;
        let page = Page { before: window.from as usize, after, ..Page::of(Shape::Columns(text.as_str()), scroll) };
        return to.view("data.text", &View { action, ..View::new(title, Content::Page(page)) });
    }
    let byte = |at: usize| window.get(at);
    let name = |at: usize| name_of(window, data, kind, at);
    let bytes = Bytes { count: window.total as usize, byte: &byte, name: Some(&name) };
    let page = Page::of(Shape::Bytes(bytes), scroll);
    to.view("data", &View { action, ..View::new(title, Content::Page(page)) });
}

/// What stands before a row of bytes: the number of its page or block, with an "L" when that is locked.
fn name_of(window: &Window, data: Data, kind: Option<Kind>, at: usize) -> Text<8> {
    let unit = usize::from(window.unit).max(1);
    if data == Data::Whole && matches!(kind, Some(Kind::Felica(Felica::Lite | Felica::LiteS))) {
        let block = LiteBlock::at(at / 16).filter(|_| at.is_multiple_of(16));
        // Its name is in the list of the blocks, and has no room here.
        return block.map_or(Text::default(), |block| Text::from_format(format_args!("{:02X}", block.number())));
    }
    if matches!(kind, Some(Kind::St25tb(_))) && at + unit >= window.total as usize {
        return Text::of("OTP");
    }
    if unit == 1 {
        return Text::from_format(format_args!("{at:03X}"));
    }
    if !at.is_multiple_of(unit) {
        return Text::default();
    }
    let place = at / unit;
    let bit = place.checked_sub(window.from as usize / unit).filter(|bit| *bit < 64);
    let is_locked = bit.is_some_and(|bit| window.locked >> bit & 1 != 0);
    Text::from_format(format_args!("{}{place}", if is_locked { "L" } else { "" }))
}

fn show_log(
    window: Option<&LogWindow>,
    scroll: &Scroll,
    save: Option<Action<'_>>,
    view: &'static str,
    to: &mut Shown<'_>,
    sight: &Sight<'_, NoOptions>,
) {
    let Some(LogWindow { frames, before, after, text }) = window else {
        return to.view(view, &View::new(sight.say(LOG), Content::Loading(sight.say(LOADING))));
    };
    let title = Text::<24>::from_format(format_args!("{} {frames}", sight.say(LOG)));
    let page =
        Page { before: *before as usize, after: *after as usize, ..Page::of(Shape::Columns(text.as_str()), scroll) };
    to.view(view, &View { action: save, ..View::new(title.as_str(), Content::Page(page)) });
}

fn show_numbers(area: &Nfc, selected: usize, name: &str, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let Some(draft) = area.draft else { return };
    let change = Action::press(sight.say(common::CHANGE));
    let done = Action::press(sight.say(DONE));
    let done = if area.hand.path().is_some() { done.commits() } else { done };
    let numbers = draft.rows();
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match numbers.get(at) {
        Some(number) => {
            let value = Line::from_format(format_args!("{}", crate::card::Hex(draft.get(*number).bytes())));
            show(Row::new(sight.say(number.words()), change).detail(Detail::Text(Name(value.as_str()).into())));
        }
        None => show(Row::of(done)),
    };
    let content = Content::Menu(list(numbers.len() + 1, selected, &row));
    to.view("numbers", &View::new(Name(name), content));
}

/// "Put an NTAG215". A kind that is made in many sizes is asked for empty.
fn put_a(kind: Kind, language: Language) -> Text<48> {
    let name = kind.name(language);
    let is_common = matches!(
        kind,
        Kind::Ultralight {
            model: Model::Ntag213
                | Model::Ntag215
                | Model::Ntag216
                | Model::Ultralight
                | Model::Ultralight11
                | Model::Ultralight21,
            ..
        }
    );
    match (language, is_common) {
        (Language::English, true) => Text::from_format(format_args!("Put an {}", name.as_str())),
        (Language::English, false) => Text::from_format(format_args!("Put an empty {}", name.as_str())),
        (Language::Portuguese, true) => Text::from_format(format_args!("Coloque um {}", name.as_str())),
        (Language::Portuguese, false) => Text::from_format(format_args!("Coloque um {} vazio", name.as_str())),
    }
}

fn show_copy_ready(
    area: &Nfc,
    there: Option<There>,
    is_looking: bool,
    name: &str,
    to: &mut Shown<'_>,
    sight: &Sight<'_, NoOptions>,
) {
    let Some(hand) = area.hand.card() else { return };
    let language = sight.language();
    let kind = hand.kind.name(language);
    let words: Text<48>;
    let (heading, body, action) = match there {
        _ if hand.lacks == Lacks::Room => (sight.say(NO_ROOM_FOR_ALL), sight.say(NEEDS_ALL), None),
        _ if hand.lacks == Lacks::Rest => (sight.say(NOT_ALL_READ), sight.say(NEEDS_ALL), None),
        _ if !hand.is_whole() => (sight.say(REST_FIRST), sight.say(NEEDS_ALL), Some(Action::press(sight.say(SEE_HOW)))),
        // The reader itself does not work, and another screen says so.
        _ if !is_looking => (sight.say(NOTHING_WRITTEN), "", None),
        None => {
            words = put_a(hand.kind, language);
            (words.as_str(), sight.say(LOSES_ALL), None)
        }
        Some(There { uid, fits: true }) => {
            let uid = uid.short();
            words = match language {
                Language::English => Text::from_format(format_args!("It is {}", uid.as_str())),
                Language::Portuguese => Text::from_format(format_args!("É o {}", uid.as_str())),
            };
            (words.as_str(), sight.say(LOSES_ALL), Some(Action::press(sight.say(COPY)).commits()))
        }
        Some(There { fits: false, .. }) => {
            words = match language {
                Language::English => Text::from_format(format_args!("It needs an {}", kind.as_str())),
                Language::Portuguese => Text::from_format(format_args!("Precisa ser {}", kind.as_str())),
            };
            (sight.say(ANOTHER_KIND), words.as_str(), None)
        }
    };
    let content = Content::Invite(message(Picture::Icon(Icon::Card), heading, body));
    to.view("copy.ready", &View { action, ..View::new(Name(name), content) });
}

fn show_copied(copied: Copied, name: &str, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let count: Text<48>;
    let (icon, heading, body) = match copied {
        Copied::Done => (Icon::Check, COPIED, sight.say(READ_BACK)),
        Copied::Same => (Icon::Check, SAME, sight.say(NOTHING_CHANGED)),
        Copied::Partly(parts) => {
            count = match sight.language() {
                Language::English => Text::from_format(format_args!("{parts} parts are as they were")),
                Language::Portuguese => Text::from_format(format_args!("{parts} partes não mudaram")),
            };
            (Icon::Warning, SOME_STAYED, count.as_str())
        }
        Copied::Password => (Icon::Lock, HAS_PASSWORD, sight.say(TYPE_TO_GO_ON)),
        Copied::Locked => (Icon::Lock, LOCKED_FOR_GOOD, sight.say(TRY_ANOTHER)),
        Copied::NotTaken => (Icon::Warning, NOT_TAKEN, sight.say(HOLD_AND_TRY)),
        Copied::NoPlace => (Icon::Card, NO_PLACE, sight.say(CAN_PREPARE)),
        Copied::Another => (Icon::Card, ANOTHER_CARD, sight.say(NOTHING_WRITTEN)),
        Copied::Nobody => (Icon::Card, NO_TAG, sight.say(NOTHING_WRITTEN)),
    };
    let action = match copied {
        Copied::Done | Copied::Partly(_) => Some(ANOTHER),
        Copied::Password | Copied::Locked | Copied::NotTaken | Copied::Another | Copied::Nobody => {
            Some(common::TRY_AGAIN)
        }
        Copied::NoPlace => Some(PREPARE),
        Copied::Same => None,
    };
    let action = action.map(|words| Action::press(sight.say(words)));
    let more = match copied {
        Copied::Password => Some(sight.say(PASSWORD)),
        Copied::Partly(_) => Some(sight.say(common::DETAILS)),
        _ => None,
    };
    let content = Content::Message(message(Picture::Icon(icon), sight.say(heading), body));
    to.view("copy.over", &View { action, more, ..View::new(Name(name), content) });
}

fn show_open_ready(
    area: &Nfc,
    prepared: Option<(Secret, Risk)>,
    name: &str,
    to: &mut Shown<'_>,
    sight: &Sight<'_, NoOptions>,
) {
    let (words, from) = match area.method {
        Method::Amiibo => (AMIIBO, ITS_NUMBER),
        Method::Xiaomi => (XIAOMI, ITS_NUMBER),
        Method::Toniebox => (TONIEBOX, TONIEBOX),
        Method::Reader(_) => (OTHER_NTAG, ITS_READER),
        Method::Typed(_) => (OTHER_NTAG, YOU),
    };
    let title = if name.is_empty() {
        View::new(sight.say(words), Content::Loading(""))
    } else {
        View::new(Name(name), Content::Loading(""))
    };
    let Some((secret, risk)) = prepared else {
        // The number of the tag makes the password, so nothing is known before it is there.
        let content =
            Content::Message(message(Picture::Receiving(Icon::Card), sight.say(TO_BACK), sight.say(HOLD_STILL)));
        return to.view("open.ready", &View { content, ..title });
    };
    let mut lines = Lines::default();
    let if_wrong = match (risk, sight.language()) {
        (Risk::Unknown, _) => Text::<24>::of(sight.say(UNKNOWN)),
        (Risk::NoLimit, _) => Text::of(sight.say(NO_LIMIT)),
        (Risk::LocksAfter(times), Language::English) => Text::from_format(format_args!("locks after {times}")),
        (Risk::LocksAfter(times), Language::Portuguese) => Text::from_format(format_args!("trava após {times}")),
    };
    // Only then could the tag be lost, so it is the first thing that a person reads.
    if risk == Risk::Unknown {
        lines.push(IF_WRONG, format_args!("{}", if_wrong.as_str()));
    }
    match secret {
        Secret::Password(password) => lines.push(PASSWORD, format_args!("{}", crate::card::Hex(&password))),
        Secret::Key(key) => lines.push(KEY, format_args!("{}", crate::card::Hex(&key))),
    }
    lines.push(FROM, format_args!("{}", sight.say(from)));
    if risk != Risk::Unknown {
        lines.push(IF_WRONG, format_args!("{}", if_wrong.as_str()));
    }
    let mut facts = [const { Fact::new("", "") }; 3];
    for (place, (name, value)) in facts.iter_mut().zip(lines.iter()) {
        *place = Fact::new(sight.say(name), value);
    }
    let scroll = Scroll::default();
    let content = Content::Details(Details { facts: &facts, scroll: &scroll });
    let action = Some(Action::press(sight.say(UNLOCK)).commits());
    to.view("open.ready", &View { content, action, ..title });
}

fn show_unlocked(unlocked: Unlocked, name: &str, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let count: Text<48>;
    let (icon, heading, body) = match unlocked {
        Unlocked::All { read, total } | Unlocked::Some { read, total } => {
            count = parts(read.into(), total.into(), sight.language());
            (Icon::Check, if read == total { ALL_OPEN } else { PART_OPEN }, count.as_str())
        }
        Unlocked::Shown(uid) => {
            // All of it is in the details, and has no room beside the picture.
            count = Text::of(uid.short().as_str());
            (Icon::Check, IS_OPEN, count.as_str())
        }
        Unlocked::Already => (Icon::Check, WAS_OPEN, sight.say(NOTHING_CHANGED)),
        Unlocked::Wrong => (Icon::Lock, WRONG_PASSWORD, sight.say(NOTHING_OPENED)),
        Unlocked::NoPassword => (Icon::Card, NO_PASSWORD, sight.say(NOT_THIS_KIND)),
        Unlocked::Another => (Icon::Card, ANOTHER_CARD, sight.say(NOTHING_OPENED)),
        Unlocked::Nobody => (Icon::Card, NO_TAG, sight.say(NOTHING_OPENED)),
        Unlocked::Risky => (Icon::Warning, COULD_LOCK, sight.say(NOTHING_OPENED)),
    };
    let is_open = matches!(unlocked, Unlocked::All { .. } | Unlocked::Some { .. } | Unlocked::Shown(_));
    let action = match unlocked {
        Unlocked::Wrong => Some(TYPE_IT),
        Unlocked::NoPassword | Unlocked::Another | Unlocked::Nobody | Unlocked::Risky => None,
        _ => Some(SEE_IT),
    };
    let action = action.map(|words| Action::press(sight.say(words)));
    let more = is_open.then(|| sight.say(ANOTHER));
    let content = Content::Message(message(Picture::Icon(icon), sight.say(heading), body));
    to.view("open.over", &View { action, more, ..of_tag(name, content, sight) });
}
