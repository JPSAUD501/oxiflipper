// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Line;
use oxiflipper_ui::{Both, Language, words::common};

pub use common::{ALLOW, DETAILS, GOT_IT, KEEP, NO, OPENING, TRY_AGAIN};

pub const LOGIN_KEY: Both = Both("Login key", "Chave de login");
/// Its row in the menu, which has room for one long word.
pub const IN_MENU: Both = Both("Login key", "Login");

pub const PLUG_IN: Both = Both("Plug in the cable", "Ligue o cabo");
pub const TO_THE_COMPUTER: Both = Both("To the computer with the site", "No computador do site");
pub const READY: Both = Both("Ready", "Pronto");
pub const LOG_IN_THERE: Both = Both("Log in on the site", "Entre no site");
pub const IT_IS_THIS_ONE: Both = Both("This is the key", "É esta chave");
pub const CALLED: Both = Both("The computer is looking for it", "O computador está procurando");
pub const SIGNED_ALONE: Both = Both("Used your key without asking for your OK", "Usou sua chave sem pedir seu OK");

pub const UNKNOWN_SITE: Both = Both("Unknown site", "Site desconhecido");
pub const BY_SSH: Both = Both("A computer by SSH", "Um computador por SSH");
pub const COMPUTER: Both = Both("The computer", "O computador");
pub const WANTS_LOGIN: Both = Both("wants you to log in", "pede para entrar");
pub const WANTS_TO_ADD: Both = Both("wants to add this key", "quer cadastrar esta chave");
pub const WANTS_A_TOUCH: Both = Both("wants a press of OK", "pede um toque no OK");
pub const LOG_IN: Both = Both("Log in", "Entrar");
pub const ADD: Both = Both("Add", "Cadastrar");

pub const ANSWERING: Both = Both("Answering", "Respondendo");
pub const GO_ON_THERE: Both = Both("Go on at the computer", "Continue no computador");
pub const ADDED: Both = Both("Added", "Cadastrada");
pub const ANOTHER_WAY: Both = Both("Keep a second way to log in", "Tenha outra forma de entrar");
pub const CLOSE: Both = Both("Close", "Fechar");
pub const DID_NOT_WAIT: Both = Both("The computer did not wait", "O computador não esperou");
pub const LOST: Both = Both("Connection lost", "Conexão perdida");
pub const PLUG_AGAIN: Both = Both("Plug it in and try again", "Ligue de novo e repita");

pub const LOST_WITH_IT: Both = Both("Lost with it", "Se perder");
pub const NO_COPY: Both = Both(
    "The logins of this key are lost with this Flipper. No copy of the SD card brings them back",
    "Os logins desta chave se perdem com este Flipper. Nenhuma cópia do cartão SD traz de volta",
);
pub const LOGINS: Both = Both("Logins", "Logins");
pub const WORKS_WITH: Both = Both("Works with", "Funciona em");
pub const U2F: Both = Both("Sites with U2F, by the cable. No passkeys", "Sites com U2F, pelo cabo. Sem passkeys");
pub const CERTIFICATE: Both = Both("Certificate", "Certificado");
pub const OWN: Both =
    Both("Made by this Flipper, a new one for each site", "Feito por este Flipper, um novo para cada site");
pub const NOT_THE_ONE: Both = Both(
    "The one on the card does not open, so this Flipper makes its own",
    "O do cartão não abre, então este Flipper faz o seu",
);

pub const MAKE_YOUR_KEY: Both = Both("Make your key", "Crie sua chave");
pub const ONLY_HERE: Both = Both("It works only in this Flipper", "Só funciona neste Flipper");
pub const MAKE_IT: Both = Both("Make it", "Criar");
pub const MAKING: Both = Both("Making the key", "Criando a chave");

pub const DOES_NOT_OPEN: Both = Both("The key does not open", "A chave não abre");
pub const USED_UP: Both = Both("This key is used up", "A chave se esgotou");
pub const OF_ANOTHER: Both = Both("Key of another Flipper", "Chave de outro Flipper");
pub const LOGINS_IN_IT: Both = Both("Your logins are in it", "Seus logins estão nela");
pub const ITS_CARD_OR_NEW: Both = Both("Use its card, or make another key", "Use o cartão dele ou crie outra");
/// It only leads to the question. The key is made there.
pub const NEW_KEY: Both = Both("New key", "Outra chave");
pub const MAKE_ANOTHER: Both = Both("Make a new key?", "Criar outra chave?");
pub const LOGINS_STOP: Both = Both("Your logins stop working", "Seus logins param de valer");
pub const MAKE: Both = Both("Make", "Criar");
pub const NO_ANSWER: Both = Both("The key did not answer", "A chave não respondeu");
pub const TURN_OFF_AND_ON: Both = Both("Turn it off and on", "Desligue e ligue de novo");
pub const REASON: Both = Both("Reason", "Motivo");
pub const DAMAGED: Both = Both("The file is damaged", "O arquivo está com defeito");
pub const COUNT_DOES_NOT_OPEN: Both = Both("The count does not open", "A contagem não abre");
pub const LOGINS_STAY: Both = Both("Your logins go on", "Seus logins continuam");
pub const COUNT_ANEW: Both = Both("Count anew", "Recontar");
pub const COUNT_FROM_TODAY: Both = Both(
    "The file with the count is damaged, or of a newer firmware. A new count starts from today, and the file stays as cnt.u2f.old",
    "O arquivo da contagem está com defeito, ou é de um firmware mais novo. A nova contagem parte de hoje, e o arquivo fica como cnt.u2f.old",
);
/// A counter with a wrong letter in it looks the same, and nothing tells the two apart.
pub const OTHER_DEVICE: Both = Both(
    "Another Flipper made it, and it only opens there. If it was this one, its count is damaged: delete u2f/cnt.u2f from the card, and the logins go on",
    "Outro Flipper a criou, e ela só abre nele. Se foi este, a contagem está com defeito: apague u2f/cnt.u2f do cartão, e os logins continuam",
);

pub const KEY_IS_ON_IT: Both = Both("The key is on it", "A chave fica nele");

/// Whose certificate it is, and the last day that it is good for.
pub fn until(name: &str, (year, month, day): (u16, u8, u8), language: Language) -> Line {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let named = MONTHS.get(usize::from(month).wrapping_sub(1)).copied().unwrap_or_default();
    match language {
        Language::English => Line::from_format(format_args!("{name}, until {day} {named} {year}")),
        Language::Portuguese => Line::from_format(format_args!("{name}, até {day:02}/{month:02}/{year}")),
    }
}
