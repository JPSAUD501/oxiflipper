// SPDX-License-Identifier: GPL-3.0-only

//! What each screen looks like.

use oxiflipper_design::{
    Action, Bytes, Content, Detail, Details, Fact, Icon, Line, List, Message, Name, Page, Picture, Progress, Question,
    Reading as Shape, Row, Scroll, Text, Turn, View,
};
use oxiflipper_felica::LiteBlock;
use oxiflipper_ports::NearFault;
use oxiflipper_tags::{Doors, Hearing, Menu, Menus, Reader, Reading, Sort, Wanted, commands, show_saved, why};
use oxiflipper_ui::{Area, Both, Language, NewNames, NoOptions, Shown, Sight, Target, words::common};
use oxiflipper_ultralight::{Model, Outcome};

use crate::{
    Hand, Home, InHand, Inside, Nfc, Opener,
    card::{Acts, Felica, Find, Hex, Kind, Lacks, New, Second, Uid},
    facts::{Style, What},
    folder_of,
    part::{Cut, Group, any, has},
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
const DISCARD: Both = Both("Discard", "Descartar");

const LOADING: Both = Both("Loading", "Carregando");
const READ_AS: Both = Both("Read as", "Ler como");
const CHOOSE: Both = Both("Choose", "Escolher");
const READ: Both = Both("Read", "Ler");
const DONE: Both = Both("Done", "Pronto");
const NEXT: Both = Both("Next", "Próximo");
const SAVE: Both = Both("Save", "Salvar");
const SAVED: Both = Both("Saved", "Salvo");
const MORE: Both = Both("More", "Mais");
const GO_ON: Both = Both("Go on", "Continuar");
const READ_THE_REST: Both = Both("Read all", "Ler o resto");
const CARD_READ: Both = Both("Card read", "Cartão lido");
const PARTLY_READ: Both = Both("Partly read", "Lido em parte");

const READING: Both = Both("Reading", "Lendo");
const DO_NOT_TAKE: Both = Both("Hold it still", "Não tire o cartão");
const HOLD_STILL: Both = Both("Hold it still", "Não tire");
const CARD_MOVED: Both = Both("The card moved", "O cartão saiu");
const TO_GO_ON: Both = Both("Put it back to go on", "Coloque de volta");
const ANOTHER_CARD: Both = Both("Another card", "É outro cartão");
const TAKE_OFF: Both = Both("Take this card off", "Tire este cartão");
const FIRST_ONE: Both = Both("Put the first one back", "Coloque o primeiro");
const NO_CARD_THERE: Both = Both("No card there", "Nenhum cartão");
const HOLD_AGAIN: Both = Both("Hold it to the back and try again", "Encoste atrás e repita");
const DOES_NOT_READ: Both = Both("It does not read", "Não está lendo");
const TURN_IT: Both = Both("Turn it or move it a bit", "Vire ou mexa um pouco");
const NOT_YET: Both = Both("It cannot be read yet", "Ainda não dá para ler");

const PRESS_OK: Both = Both("Press OK", "Aperte OK");
const THEN_HOLD: Both = Both("Then hold its back to the reader", "E encoste as costas no leitor");
const ON: Both = Both("On", "Ativo");
const ITS_BACK: Both = Both("Its back to the reader", "Costas no leitor");
const ONLY_NUMBER: Both = Both("Only its number", "Só o número");
const MAY_NOT_OPEN: Both = Both("It may not open", "Pode não abrir");
const READER_HERE: Both = Both("A reader is here", "Tem um leitor");
const READER_READ: Both = Both("The reader read it", "O leitor leu");
const WHEN_OPEN: Both = Both("Take it off once it opens", "Tire quando abrir");
const READER_WROTE: Both = Both("The reader wrote", "O leitor escreveu");
const IS_KEPT: Both = Both("It is kept with the card", "Fica com o cartão");
const LOG: Both = Both("Log", "Log");
const SAVE_LOG: Both = Both("Save the log?", "Salvar o log?");
const NEXT_TO_CARDS: Both = Both("In the folder nfc", "Na pasta nfc");
const NOT_SAVED: Both = Both("Not saved", "Não salvou");

const CONTENTS: Both = Both("Contents", "Conteúdo");
const HISTORY: Both = Both("History", "Histórico");
const ALL_FACTS: Both = Both("More facts", "Mais dados");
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

const NEW_CARD: Both = Both("Put the new card", "Coloque o cartão novo");
const LOSES_ALL: Both = Both("It loses what it has", "Ele perde o que tem");
const ANOTHER_KIND: Both = Both("Another kind", "É de outro tipo");
const REST_FIRST: Both = Both("Get the rest first", "Falta ler o resto");
const NEEDS_ALL: Both = Both("A copy needs all of it", "A cópia precisa de tudo");
const COPY: Both = Both("Copy", "Copiar");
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
const NO_ROOM_FOR_ALL: Both = Both("No room for all of it", "Não coube tudo");
const NOT_ALL_READ: Both = Both("It was not all read", "Não foi todo lido");
const LOCKED_FOR_GOOD: Both = Both("Locked for good", "Travado para sempre");
const TRY_ANOTHER: Both = Both("Try another one", "Tente com outro");
const NOT_TAKEN: Both = Both("It did not take it", "Ele não aceitou");
const HOLD_AND_TRY: Both = Both("Hold it still and try again", "Encoste bem e repita");
const COPIED: Both = Both("Copied", "Copiado");
const IS_CUT: Both = Both("Not all of it", "Não foi tudo");
const GOES_EMPTY: Both = Both("The tag is empty now", "A tag ficou vazia");
const READ_BACK: Both = Both("Read back, and it is equal", "Conferido, está igual");
const SAME: Both = Both("It is the same", "Já é igual");
const NOTHING_CHANGED: Both = Both("Nothing was changed", "Nada mudou");
const NOTHING_COPIED: Both = Both("Nothing was copied", "Nada foi copiado");
const ANOTHER_COPY: Both = Both("Copy again", "Outra cópia");
const ANOTHER_TAG: Both = Both("Another tag", "Outra tag");

const OTHER_NTAG: Both = Both("Other NTAG", "Outro NTAG");
const OTHER_SLIX: Both = Both("Other SLIX-L", "Outro SLIX-L");
const HEAR_READER: Both = Both("Hear reader", "Ouvir leitor");
const AMIIBO: Both = Both("Amiibo", "Amiibo");
const XIAOMI: Both = Both("Xiaomi filter", "Filtro Xiaomi");
const TONIEBOX: Both = Both("Toniebox", "Toniebox");
const TYPE_KEY: Both = Both("Type a key", "Digitar chave");
const TYPE_PASSWORD: Both = Both("Type it", "Digitar senha");
const TYPE_IT: Both = Both("Type it", "Digitar");
const TO_ITS_READER: Both = Both("Hold it to its reader", "Encoste no leitor dele");
const READER_SAYS_IT: Both = Both("The reader says it", "O leitor diz a senha");
const DID_NOT_SAY: Both = Both("It did not say it", "Ele não disse");
const TAKE_IT_OFF: Both = Both("Take it off, then again", "Tire e encoste de novo");
const FROM: Both = Both("From", "Vem");
const IF_WRONG: Both = Both("If wrong", "Se errar");
const FROM_UID: Both = Both("its UID", "do UID");
const FROM_TONIEBOX: Both = Both("Toniebox", "da Toniebox");
const FROM_READER: Both = Both("its reader", "do leitor");
const NOT_KNOWN: Both = Both("not known", "não se sabe");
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
const NOT_TRIED: Both = Both("Not tried", "Não tentei");

const SPEAKS: Both = Both("It answers as", "Responde como");
const ANSWERED: Both = Both("It answered", "Ele respondeu");
const STOPPED: Both = Both("It stopped answering", "Parou de responder");
const BROKEN_ANSWER: Both = Both("The answer was broken", "Resposta com erro");
const TOO_LONG: Both = Both("The answer is too long", "Resposta longa demais");
const WRITTEN: Both = Both("Written", "Escrito");
const NOTHING_WRITTEN: Both = Both("Nothing was written", "Nada foi escrito");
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
type Way = (Both, As);

/// The kinds that a reading can be told to look for: all of them, or only those that this card also speaks.
pub(crate) const fn kinds(of: Option<Kind>) -> &'static [Way] {
    // The number is the part of ISO 14443 that such a reading stops at.
    const BANK: Way = (Both("Bank card", "De banco"), As::Bank);
    const DESFIRE: Way = (Both("DESFire", "DESFire"), As::Desfire);
    const TYPE_4: Way = (Both("Type 4", "Type 4"), As::Type4);
    const NTAG_4XX: Way = (Both("NTAG 4xx", "NTAG 4xx"), As::Ntag4xx);
    const V: Way = (Both("NFC-V", "NFC-V"), As::V);
    const A: Way = (Both("NFC-A (3A)", "NFC-A (3A)"), As::A);
    const BLOCKS_A: Way = (Both("NFC-A (4A)", "NFC-A (4A)"), As::BlocksA);
    const B: Way = (Both("NFC-B (3B)", "NFC-B (3B)"), As::B);
    const BLOCKS_B: Way = (Both("NFC-B (4B)", "NFC-B (4B)"), As::BlocksB);
    const SLIX: Way = (Both("SLIX", "SLIX"), As::Slix);
    const NTAG: Way = (Both("NTAG", "NTAG"), As::Ultralight);
    const ALL: &[Way] = &[
        NTAG,
        BANK,
        DESFIRE,
        (Both("Plus", "Plus"), As::Plus),
        (Both("FeliCa", "FeliCa"), As::Felica),
        NTAG_4XX,
        TYPE_4,
        SLIX,
        (Both("ST25TB", "ST25TB"), As::St25tb),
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

pub(crate) fn show<C: Cut>(area: &Nfc, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let language = sight.language();
    let style = Style::of(sight.settings);
    let name = area.hand.name(style);
    let name = match (&area.hand, name.as_str()) {
        // The one in the draft has no name.
        (Hand::File(_), "") => sight.say(NFC),
        (_, name) => name,
    };
    // This part only finds out what is needed next, and the screen of that comes with another one.
    if !has::<C>(area.screen.group()) && !(has::<C>(Group::Reads) && matches!(area.screen, Screen::Unlocking { .. })) {
        return to.view("opening", &View::new(Name(name), Content::Loading(sight.say(common::OPENING))));
    }
    match &area.screen {
        Screen::At(place) => show_place::<C>(area, *place, name, to, sight),
        Screen::Read { hearing, .. } if const { has::<C>(Group::Read) } => show_read(*hearing, to, sight),
        Screen::Reading { place, done, total, .. } if const { has::<C>(Group::Read) } => {
            let count = if *total > 0 { parts(*done, *total, language) } else { Text::default() };
            let (heading, body) = match place {
                Where::Here => (DO_NOT_TAKE, count.as_str()),
                Where::Away => (CARD_MOVED, sight.say(TO_GO_ON)),
                Where::Another => (TAKE_OFF, sight.say(FIRST_ONE)),
                Where::Unclear => (DOES_NOT_READ, sight.say(TURN_IT)),
            };
            let message = Message {
                progress: Some(percent(*done, *total)),
                ..message(Picture::Receiving(Icon::Card), sight.say(heading), body)
            };
            stoppable("reading", View::new(sight.say(READING), Content::Message(message)), to, sight);
        }
        Screen::Naming { naming, .. } if const { has::<C>(Group::Names) } => {
            naming.show(&Wanted { names: NewNames::of(sight.settings), ..area.wanted() }, to);
        }
        Screen::Saved { name, problem } if const { has::<C>(Group::Names) } => {
            show_saved(name.as_str(), *problem, to, language)
        }
        Screen::Opening | Screen::Editing { .. } | Screen::Finding { .. } => {
            to.view("opening", &View::new(Name(name), Content::Loading(sight.say(common::OPENING))));
        }
        Screen::Keeping if const { has::<C>(Group::Names) } => {
            to.view("keeping", &View::new(Name(name), Content::Loading(sight.say(LOADING))))
        }
        Screen::Storing { new: None, .. } if const { has::<C>(Group::Names) } => {
            to.view("making", &View::new(Name(name), Content::Loading(sight.say(LOADING))));
        }
        Screen::Making(new) | Screen::Storing { new: Some((new, _)), .. }
            if const { any::<C>(&[Group::New, Group::Names]) } =>
        {
            to.view("making", &View::new(new.label(), Content::Loading(sight.say(LOADING))));
        }
        Screen::NotYet => {
            let kind = area.hand.card().map(|hand| hand.kind.name(language)).unwrap_or_default();
            let content = Content::Message(message(Picture::Icon(Icon::Card), sight.say(NOT_YET), kind.as_str()));
            to.view("not.yet", &View::new(sight.say(NFC), content));
        }
        Screen::Use { log, shown: Some(scroll), .. } if const { has::<C>(Group::Use) } => {
            let close = Action::press(sight.say(common::CLOSE));
            // Back is not the way out of the log alone: it ends what sends, here as on the screen under it.
            show_log(Some(log), scroll, Some(sight.say(common::STOP)), close, "use.log", to, sight);
        }
        Screen::Use { reader, wrote, .. } if const { has::<C>(Group::Use) } => {
            show_use(area, *reader, *wrote, name, to, sight)
        }
        Screen::Details { scroll } if const { has::<C>(Group::Details) } => {
            if let Some(hand) = area.hand.card() {
                hand.details(style).show(name, folder_of(hand), scroll, to, language);
            }
        }
        Screen::Inside { selected, .. } if const { has::<C>(Group::Inside) } => {
            show_inside(area, *selected, name, to, sight)
        }
        Screen::Part { part, lines, is_asking, scroll } if const { has::<C>(Group::Inside) } => {
            show_part(*part, (!*is_asking).then_some(lines), scroll, name, to, sight)
        }
        Screen::Contents(rows) if const { has::<C>(Group::Inside) } => show_contents(rows, to, sight),
        Screen::Data { data, window, scroll, is_text } if const { has::<C>(Group::Inside) } => {
            show_data(area, *data, window.as_ref(), scroll, *is_text, to, sight);
        }
        Screen::Log { window, scroll } if const { has::<C>(Group::Log) } => {
            show_log(window.as_ref(), scroll, None, Action::press(sight.say(SAVE)), "log", to, sight);
        }
        Screen::SaveLog(saving) if const { has::<C>(Group::Log) } => {
            let save = Some(Action::press(sight.say(SAVE)).commits());
            let again = Some(Action::press(sight.say(common::TRY_AGAIN)).commits());
            let content = |icon, heading, body| Content::Message(message(Picture::Icon(icon), heading, body));
            let (action, content) = match saving {
                SaveLog::Asked => (save, content(Icon::Folder, sight.say(SAVE_LOG), sight.say(NEXT_TO_CARDS))),
                SaveLog::Going => (None, Content::Loading(sight.say(LOADING))),
                SaveLog::Done => (None, content(Icon::Check, sight.say(SAVED), sight.say(NEXT_TO_CARDS))),
                SaveLog::Failed(code) => (again, content(Icon::Warning, sight.say(NOT_SAVED), sight.say(why(*code)))),
            };
            to.view("log.save", &View { action, ..View::new(Name(name), content) });
        }
        Screen::Undoing(undoing) if const { has::<C>(Group::Numbers) } => {
            let (icon, heading, body) = match undoing {
                Undoing::Going(_) | Undoing::Opening => {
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
        Screen::Numbers { selected, .. } if const { has::<C>(Group::Numbers) } => {
            show_numbers(area, *selected, name, to, sight)
        }
        Screen::Bytes { keyboard, number } if const { has::<C>(Group::Numbers) } => {
            let words = commands(language, DONE, NOT_RIGHT);
            to.view("bytes", &View::new(sight.say(number.words()), Content::Keyboard { keyboard, words }));
        }
        Screen::CopyReady { there, is_looking } if const { has::<C>(Group::Copy) } => {
            show_copy_ready(area, *there, *is_looking, name, to, sight)
        }
        Screen::Copying { to: There { uid, .. }, over: None, .. }
            if const { has::<C>(Group::Copy) } && uid.bytes().is_empty() =>
        {
            let message = message(Picture::Emitting(Icon::Card), sight.say(TO_BACK), sight.say(THEN_STILL));
            stoppable("copy", View::new(Name(name), Content::Message(message)), to, sight);
        }
        Screen::Copying { place, done, total, over: None, .. } if const { has::<C>(Group::Copy) } => {
            let (picture, heading, body) = match place {
                Where::Here | Where::Unclear => (Picture::Emitting(Icon::Card), COPYING, HOLD_STILL),
                Where::Away => (Picture::Receiving(Icon::Card), PUT_BACK, GOES_ON),
                Where::Another => (Picture::Receiving(Icon::Card), TAKE_OFF, FIRST_ONE),
            };
            let message = Message {
                progress: Some(percent(*done, *total)),
                ..message(picture, sight.say(heading), sight.say(body))
            };
            stoppable("copy", View::new(Name(name), Content::Message(message)), to, sight);
        }
        Screen::Copying { over: Some(copied), .. } if const { has::<C>(Group::Copy) } => {
            show_copied(*copied, name, to, sight)
        }
        Screen::Password { keyboard, purpose } if const { has::<C>(Group::Password) } => {
            let is_key = *purpose == Purpose::Open && area.hand.card().is_some_and(|hand| crate::has_key(hand.kind));
            let title = sight.say(if is_key { KEY } else { PASSWORD });
            let words = commands(language, NEXT, NOT_RIGHT);
            to.view("password.type", &View::new(title, Content::Keyboard { keyboard, words }));
        }
        Screen::Listening { says_nothing, .. } if const { has::<C>(Group::Listen) } => {
            let (heading, body) =
                if *says_nothing { (DID_NOT_SAY, TAKE_IT_OFF) } else { (TO_ITS_READER, READER_SAYS_IT) };
            let message = message(Picture::Emitting(Icon::Badge), sight.say(heading), sight.say(body));
            stoppable("listen", View::new(Name(name), Content::Message(message)), to, sight);
        }
        Screen::OpenReady { prepared, .. } if const { has::<C>(Group::Unlock) } => {
            show_open_ready(area, *prepared, name, to, sight)
        }
        Screen::Unlocking { is_here, .. } if const { any::<C>(&[Group::Unlock, Group::Reads]) } => {
            let message = match is_here {
                true => Message {
                    progress: Some(Progress::Unknown),
                    ..message(Picture::Emitting(Icon::Key), sight.say(DO_NOT_TAKE), sight.say(UNLOCKING))
                },
                false => message(Picture::Emitting(Icon::Key), sight.say(TO_BACK), sight.say(THEN_STILL)),
            };
            stoppable("opening.tag", of_tag(name, Content::Message(message), sight), to, sight);
        }
        Screen::Unlocked(unlocked) if const { has::<C>(Group::Unlock) } => {
            show_unlocked(area, *unlocked, name, to, sight)
        }
        Screen::Speaks { lines, scroll } if const { has::<C>(Group::Program) } => {
            show_facts("speaks", View::new(sight.say(SPEAKS), Content::Loading("")), lines, scroll, to, sight);
        }
        Screen::NoTag if const { has::<C>(Group::Program) } => {
            let content = Content::Message(message(Picture::Icon(Icon::Card), sight.say(NO_CARD_THERE), ""));
            to.view("speaks.none", &View::new(sight.say(NFC), content));
        }
        Screen::Talking { over: None, .. } if const { has::<C>(Group::Program) } => {
            let message = message(Picture::Emitting(Icon::Card), sight.say(TO_BACK), sight.say(THEN_STILL));
            stoppable("talk", View::new(sight.say(NFC), Content::Message(message)), to, sight);
        }
        Screen::Talking { exchange, over: Some((_, answers, talked)) } if const { has::<C>(Group::Program) } => {
            show_talked(exchange, answers, *talked, to, sight);
        }
        Screen::Page { page, write, over } if const { has::<C>(Group::Program) } => {
            show_page(*page, *write, over.as_ref(), to, sight)
        }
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
        // The screen of another part, which is seen to above.
        _ => {}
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
        Talked::Nobody => (Icon::Eye, NO_CARD_THERE),
        Talked::OtherKind => (Icon::Card, ANOTHER_KIND),
        Talked::Silence => (Icon::Warning, STOPPED),
        Talked::Damaged => (Icon::Warning, BROKEN_ANSWER),
        Talked::TooLong => (Icon::Warning, TOO_LONG),
    };
    let (count, all) = (answers.count, exchange.commands.count);
    let count = match sight.language() {
        Language::English => Text::<48>::from_format(format_args!("Answers: {count} of {all}")),
        Language::Portuguese => Text::from_format(format_args!("Respostas: {count} de {all}")),
    };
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
        Paged::Nobody => (Icon::Eye, sight.say(NO_CARD_THERE), nothing),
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

fn show_place<C: Cut>(area: &Nfc, place: Place, name: &str, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let language = sight.language();
    let open = Action::press(sight.say(common::OPEN));
    let choose = Action::press(sight.say(CHOOSE));
    match place {
        Place::Home(selected) if const { has::<C>(Group::Home) } => {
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
                let row = Row::new(sight.say(words), action).icon(icon);
                let kind = area.hand.card().filter(|_| icon == Icon::Card).map(|hand| hand.kind.name(language));
                show(match &kind {
                    Some(kind) if sight.settings.turn != Turn::Portrait => {
                        row.detail(Detail::Text(kind.as_str().into()))
                    }
                    _ => row,
                });
            };
            let selected = area.homes().iter().position(|home| *home == selected).unwrap_or(0);
            let content = Content::List(list(area.homes().len(), selected, &row));
            to.view("home", &View::new(sight.say(Nfc::CARD.title), content));
        }
        Place::Kinds { of_card, row: selected } if const { has::<C>(Group::Home) } => {
            let kinds = kinds(area.hand.card().filter(|_| of_card).map(|hand| hand.kind));
            let read = Action::press(sight.say(READ));
            let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                let Some((words, ways)) = kinds.get(at) else { return };
                let row = Row::new(sight.say(*words), read);
                // Both names are printed on such tags. Upright the second one has room only where the person is.
                let has_room = sight.settings.turn != Turn::Portrait || at == selected;
                show(match ways {
                    As::Ultralight if has_room => row.detail(Detail::Text("Ultralight".into())),
                    _ => row.detail(Detail::Chosen(*ways == area.ways)),
                });
            };
            to.view("kind", &View::new(sight.say(READ_AS), Content::List(list(kinds.len(), selected, &row))));
        }
        Place::Found(selected) if const { has::<C>(Group::Card) } => {
            if let Some(hand) = area.hand.card() {
                show_found(hand, selected, to, sight);
            }
        }
        Place::Ready if const { has::<C>(Group::Card) } => {
            let is_number = area.hand.card().is_some_and(|hand| hand.kind.acts() == Acts::Number);
            let (heading, body) = if is_number { (ONLY_NUMBER, ITS_BACK) } else { (PRESS_OK, THEN_HOLD) };
            let content = Content::Invite(message(Picture::Icon(Icon::Card), sight.say(heading), sight.say(body)));
            let action = Some(Action::press(sight.say(common::USE)).sends());
            to.view(
                "ready",
                &View { more: Some(sight.say(common::DETAILS)), action, ..View::new(Name(name), content) },
            );
        }
        Place::More(selected) | Place::Edit(selected) if const { has::<C>(Group::Card) } => {
            let Some(hand) = area.hand.card() else { return };
            let is_favorite =
                area.thing().is_some_and(|thing| sight.favorites.row(&Target::Thing(thing.path)).is_some());
            let (view, menu) = match place {
                Place::More(_) => ("more", Menu::Found),
                _ => ("edit", Menu::Saved),
            };
            Menus::of(hand, menu).show(view, name, selected, is_favorite, to, language);
        }
        Place::Add(selected) if const { has::<C>(Group::New) } => {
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
            to.view("add", &View::new(sight.say(NEW), Content::List(list(New::ALL.len(), selected, &row))));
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
            let answers = [Action::press(sight.say(SAVE)), Action::press(sight.say(DISCARD)).commits()];
            let words = sight.say(IS_NOT_SAVED);
            let question = Question { icon: Icon::Card, thing: Name(name), words, by: "", answers: &answers, selected };
            to.view("losing", &View::new(sight.say(SAVE_FIRST), Content::Question(question)));
        }
        Place::Unlocks(selected) if const { has::<C>(Group::Unlock) } => {
            Doors::Unlock.show(sight.menu(), selected, to, language)
        }
        Place::Open(selected) if const { has::<C>(Group::Unlock) } => {
            let openers = area.openers();
            let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                let Some(opener) = openers.get(at) else { return };
                let words = match opener {
                    Opener::ItsReader => HEAR_READER,
                    Opener::Amiibo => AMIIBO,
                    Opener::Xiaomi => XIAOMI,
                    Opener::Toniebox => TONIEBOX,
                    Opener::TypeKey => TYPE_KEY,
                    Opener::TypeIt => TYPE_PASSWORD,
                };
                show(Row::new(sight.say(words), choose));
            };
            let title = match area.wants {
                Wants::Hand => READ_THE_REST,
                Wants::Ntag => OTHER_NTAG,
                Wants::SlixL => OTHER_SLIX,
            };
            to.view("open", &View::new(sight.say(title), Content::List(list(openers.len(), selected, &row))));
        }
        // Those that have more on them are screens of their own, and another part has the rest.
        _ => {}
    }
}

fn show_found(hand: &InHand, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let style = Style::of(sight.settings);
    let name = hand.whole_name(style);
    let left = hand.known.left(style);
    let percent = u32::from(hand.read) * 100 / u32::from(hand.total.max(1));
    let stopped = match sight.language() {
        Language::English => Text::<24>::from_format(format_args!("Stopped at {percent}%")),
        Language::Portuguese => Text::from_format(format_args!("Parou em {percent}%")),
    };
    let (title, thing) = match (&hand.known.name, &left) {
        _ if !hand.is_whole() && hand.was_stopped && hand.total > 0 => (stopped.as_str(), name.as_str()),
        _ if !hand.is_whole() => (sight.say(PARTLY_READ), name.as_str()),
        (Some(known), Some(left)) => (known.of(sight.language()), left.as_str()),
        _ => (sight.say(CARD_READ), name.as_str()),
    };
    let actions = hand.finds().map(|find| match find {
        Find::Save => Action::press(sight.say(SAVE)),
        Find::Second(Second::Use) => Action::press(sight.say(common::USE)).sends(),
        Find::Second(Second::Details) => Action::press(sight.say(common::DETAILS)),
        Find::Second(Second::GoOn) => Action::press(sight.say(GO_ON)),
        Find::Second(Second::Rest) => Action::press(sight.say(READ_THE_REST)),
        Find::More => Action::press(sight.say(MORE)),
    });
    let found = oxiflipper_design::Found { icon: Icon::Card, thing: Name(thing), actions: &actions, selected };
    to.view("found", &View::new(title, Content::Found(found)));
}

fn show_use(area: &Nfc, reader: Reader, wrote: bool, name: &str, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let is_number = area.hand.card().is_some_and(|hand| hand.kind.acts() == Acts::Number);
    let (icon, heading, body) = match reader {
        _ if wrote => (Icon::Check, READER_WROTE, IS_KEPT),
        Reader::Unknown if is_number => (Icon::Badge, ONLY_NUMBER, MAY_NOT_OPEN),
        Reader::Unknown => (Icon::Badge, ON, ITS_BACK),
        Reader::Near => (Icon::Badge, READER_HERE, HOLD_STILL),
        // Whether the door opened, only the person sees.
        Reader::Asked => (Icon::Check, READER_READ, WHEN_OPEN),
    };
    let content = Content::Message(message(Picture::Emitting(icon), sight.say(heading), sight.say(body)));
    // It is on Down, because a second OK at the door is one press away from the first.
    let more = (reader == Reader::Asked).then(|| sight.say(LOG));
    stoppable("use", View { more, ..View::new(Name(name), content) }, to, sight);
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
        *place = Fact::new(sight.say(name.words()), value);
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
    back: Option<&str>,
    action: Action<'_>,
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
    to.view(view, &View { back, action: Some(action), ..View::new(title.as_str(), Content::Page(page)) });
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

/// "Another NTAG215". A kind that is made in many sizes is asked for empty.
fn another(kind: Kind, language: Language) -> Text<48> {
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
    let (before, after) = match (language, is_common) {
        (Language::English, true) => ("Another ", ""),
        (Language::English, false) => ("An empty ", ""),
        (Language::Portuguese, true) => ("Outro ", ""),
        (Language::Portuguese, false) => ("Um ", " vazio"),
    };
    Text::from_format(format_args!("{before}{}{after}", name.as_str()))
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
    // While it looks for a tag, it looks like that.
    let listens = is_looking && hand.is_whole() && !there.is_some_and(|there| there.fits);
    let (heading, body, action) = match there {
        _ if hand.lacks == Lacks::Room => (sight.say(NO_ROOM_FOR_ALL), sight.say(NEEDS_ALL), None),
        _ if hand.lacks == Lacks::Rest => (sight.say(NOT_ALL_READ), sight.say(NEEDS_ALL), None),
        _ if !hand.is_whole() => {
            (sight.say(REST_FIRST), sight.say(NEEDS_ALL), Some(Action::press(sight.say(READ_THE_REST))))
        }
        // The reader itself does not work, and another screen says so.
        _ if !is_looking => (sight.say(NOTHING_COPIED), "", None),
        // What the new one loses is said once it is there, before OK writes.
        None => {
            words = another(hand.kind, language);
            (sight.say(NEW_CARD), words.as_str(), None)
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
    let picture = if listens { Picture::Receiving(Icon::Card) } else { Picture::Icon(Icon::Card) };
    let content = Content::Invite(message(picture, heading, body));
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
        Copied::Cut(Some(last)) => {
            count = match sight.language() {
                Language::English => Text::from_format(format_args!("Pages 4 to {last} are new")),
                Language::Portuguese => Text::from_format(format_args!("Páginas 4 a {last} são novas")),
            };
            (Icon::Warning, IS_CUT, count.as_str())
        }
        Copied::Cut(None) => (Icon::Warning, IS_CUT, sight.say(GOES_EMPTY)),
        Copied::Another => (Icon::Card, ANOTHER_CARD, sight.say(NOTHING_COPIED)),
        Copied::Nobody => (Icon::Eye, NO_CARD_THERE, sight.say(HOLD_AGAIN)),
    };
    let action = match copied {
        Copied::Done | Copied::Partly(_) => Some(ANOTHER_COPY),
        Copied::Password | Copied::Locked | Copied::NotTaken | Copied::Cut(_) | Copied::Another | Copied::Nobody => {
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
    let other = if area.wants == Wants::SlixL { OTHER_SLIX } else { OTHER_NTAG };
    let (words, from) = match area.method {
        Method::Amiibo => (AMIIBO, Some(FROM_UID)),
        Method::Xiaomi => (XIAOMI, Some(FROM_UID)),
        Method::Toniebox => (TONIEBOX, Some(FROM_TONIEBOX)),
        Method::Reader(_) => (other, Some(FROM_READER)),
        // Whoever typed it knows.
        Method::Typed(_) => (other, None),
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
    let if_wrong = match (risk, sight.language()) {
        (Risk::NoLimit, _) => None,
        (Risk::Unknown, _) => Some(Text::<24>::of(sight.say(NOT_KNOWN))),
        (Risk::LocksAfter(times), Language::English) => Some(Text::from_format(format_args!("locks after {times}"))),
        (Risk::LocksAfter(times), Language::Portuguese) => Some(Text::from_format(format_args!("trava após {times}"))),
    };
    let words = if matches!(secret, Secret::Password(_)) { PASSWORD } else { KEY };
    let digits = Text::<48>::from_format(format_args!("{}", Hex(secret.bytes())));
    // A tag that could be lost says so before anything else. The others have no news.
    let rows = [
        if_wrong.as_ref().map(|text| Fact::new(sight.say(IF_WRONG), text.as_str())),
        Some(Fact::new(sight.say(words), digits.as_str())),
        from.map(|from| Fact::new(sight.say(FROM), sight.say(from))),
    ];
    let mut facts = [const { Fact::new("", "") }; 3];
    let mut count = 0;
    for (place, row) in facts.iter_mut().zip(rows.into_iter().flatten()) {
        *place = row;
        count += 1;
    }
    let scroll = Scroll::default();
    let content = Content::Details(Details { facts: &facts[..count], scroll: &scroll });
    let action = Some(Action::press(sight.say(UNLOCK)).commits());
    to.view("open.ready", &View { content, action, ..title });
}

fn show_unlocked(area: &Nfc, unlocked: Unlocked, name: &str, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let count: Text<48>;
    let again = area.opens_again();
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
        Unlocked::Another => (Icon::Card, ANOTHER_CARD, sight.say(if again { FIRST_ONE } else { NOTHING_OPENED })),
        // Only a program stops waiting.
        Unlocked::Nobody => (Icon::Eye, NO_CARD_THERE, sight.say(NOTHING_OPENED)),
        Unlocked::Risky => (Icon::Warning, COULD_LOCK, sight.say(NOT_TRIED)),
    };
    let is_open = matches!(unlocked, Unlocked::All { .. } | Unlocked::Some { .. } | Unlocked::Shown(_));
    let action = match unlocked {
        Unlocked::Wrong => Some(TYPE_IT),
        Unlocked::Another => again.then_some(common::TRY_AGAIN),
        Unlocked::NoPassword => (again && area.hand.card().is_some()).then_some(common::DETAILS),
        Unlocked::Nobody | Unlocked::Risky => None,
        _ => Some(SEE_IT),
    };
    let action = action.map(|words| Action::press(sight.say(words)));
    let more = is_open.then(|| sight.say(ANOTHER_TAG));
    let content = Content::Message(message(Picture::Icon(icon), sight.say(heading), body));
    to.view("open.over", &View { action, more, ..of_tag(name, content, sight) });
}
