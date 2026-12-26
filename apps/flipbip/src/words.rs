// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

/// A heading, and what it means.
pub type Told = (&'static str, &'static str);

pub struct Words {
    pub title: &'static str,
    pub words: &'static str,
    pub passphrase: &'static str,
    pub on: &'static str,
    pub off: &'static str,
    pub new: &'static str,
    pub with_die: &'static str,
    pub enter: &'static str,
    pub delete: &'static str,
    pub safety: &'static str,
    pub saved_wallet: &'static str,
    pub damaged: &'static str,
    pub no_card: &'static str,

    pub open: &'static str,
    pub see: &'static str,
    pub begin: &'static str,
    pub choose: &'static str,
    pub change: &'static str,
    pub add: &'static str,
    pub go_on: &'static str,

    pub how_many: &'static str,
    /// After a number.
    pub count: &'static str,
    /// After a number.
    pub rolls: &'static str,

    pub die: &'static str,
    /// Around how many times.
    pub die_body: [&'static str; 2],
    pub roll: &'static str,
    pub rolled: &'static str,
    pub last: &'static str,
    pub unfair: Told,

    /// Before a number.
    pub word: &'static str,
    pub write_down: &'static str,
    pub check: &'static str,
    pub mismatch: Told,
    pub save: &'static str,
    pub do_not_save: &'static str,
    pub saved: Told,

    pub lose_rolls: &'static str,
    pub lose_words: &'static str,
    pub forget: &'static str,
    pub replace: &'static str,
    pub delete_it: &'static str,
    pub leave: &'static str,
    pub keep: &'static str,
    pub do_replace: &'static str,

    pub working: &'static str,
    pub with_passphrase: &'static str,
    pub without_passphrase: &'static str,

    pub save_codes: &'static str,
    pub codes_saved: Told,
    pub codes_saved_with_passphrase: Told,
    pub keys: &'static str,
    pub path: &'static str,
    pub seed: &'static str,
    pub root: &'static str,
    pub account: &'static str,
    pub branch: &'static str,
    pub private_key: &'static str,
    pub public_key: &'static str,

    pub show_it: &'static str,
    pub add_to_it: &'static str,
    pub remove_it: &'static str,
    pub other_letter: Told,
    pub too_long: Told,

    pub broken: Told,
    pub safety_text: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        title: "FlipBIP",
        words: "The words",
        passphrase: "Passphrase",
        on: "On",
        off: "Off",
        new: "New wallet",
        with_die: "New, with a die",
        enter: "Enter words",
        delete: "Delete",
        safety: "Is it safe?",
        saved_wallet: "Saved wallet",
        damaged: "Damaged files",
        no_card: "No SD card",

        open: "Open",
        see: "See",
        begin: "Begin",
        choose: "Choose",
        change: "Change",
        add: "Add",
        go_on: "Go on",

        how_many: "How many words?",
        count: "words",
        rolls: "rolls",

        die: "Roll a real die",
        die_body: ["", " times. Nobody can guess that"],
        roll: "Die",
        rolled: "Rolls",
        last: "Last",
        unfair: ("Loaded die?", "One face came too often. Start again"),

        word: "Word",
        write_down: "Write them down",
        check: "Check the words",
        mismatch: ("No match", "A word is wrong or in another place"),
        save: "Save",
        do_not_save: "Do not save",
        saved: ("Saved", "Anyone with the card can read it"),

        lose_rolls: "Lose the rolls?",
        lose_words: "Lose the words?",
        forget: "Leave unsaved?",
        replace: "Replace wallet?",
        delete_it: "Delete for good?",
        leave: "Leave",
        keep: "Keep",
        do_replace: "Replace",

        working: "Making addresses",
        with_passphrase: "With the passphrase",
        without_passphrase: "Without a passphrase",

        save_codes: "Save codes",
        codes_saved: ("Codes saved", "The files are in apps_data/flipbip"),
        codes_saved_with_passphrase: ("Codes saved", "With the passphrase, in apps_data/flipbip"),
        keys: "Keys",
        path: "Path",
        seed: "Seed",
        root: "Root",
        account: "Account",
        branch: "Branch",
        private_key: "Private key",
        public_key: "Public key",

        show_it: "Show",
        add_to_it: "Add to its end",
        remove_it: "Remove",
        other_letter: ("Another alphabet", "Use the letters of the keyboard"),
        too_long: ("It is too long", "Nothing was added"),

        broken: ("It does not open", "Its files are damaged. Enter the words to have it back"),
        safety_text: "Whoever has the words has the money.\n\
            On the SD card they are hidden, but the key is beside them. Whoever reads the card can read them. A file \
            that was deleted can often be brought back.\n\
            A passphrase is never saved. You type it each time. Without it, or with one letter changed, the same words \
            open another wallet. If you forget it, nobody can help.\n\
            This device is not made to keep secrets. Use it for small amounts.",
    },
    portuguese: Words {
        title: "FlipBIP",
        words: "As palavras",
        passphrase: "Senha extra",
        on: "Sim",
        off: "Não",
        new: "Nova carteira",
        with_die: "Nova, com dado",
        enter: "Restaurar",
        delete: "Apagar",
        safety: "É seguro?",
        saved_wallet: "Carteira salva",
        damaged: "Falha ao abrir",
        no_card: "Sem cartão SD",

        open: "Abrir",
        see: "Ver",
        begin: "Começar",
        choose: "Escolher",
        change: "Mudar",
        add: "Anotar",
        go_on: "Continuar",

        how_many: "Quantas palavras?",
        count: "palavras",
        rolls: "vezes",

        die: "Jogue um dado",
        die_body: ["", " vezes. Ninguém adivinha isso"],
        roll: "Dado",
        rolled: "Vezes",
        last: "Últimos",
        unfair: ("Dado viciado?", "Uma face saiu demais. Recomece"),

        word: "Palavra",
        write_down: "Anote todas",
        check: "Confira",
        mismatch: ("Elas não combinam", "Há uma palavra errada ou fora do lugar"),
        save: "Salvar",
        do_not_save: "Não salvar",
        saved: ("Salva", "Quem tem o cartão pode ler"),

        lose_rolls: "Perder os dados?",
        lose_words: "Perder palavras?",
        forget: "Sair sem salvar?",
        replace: "Trocar carteira?",
        delete_it: "Apagar de vez?",
        leave: "Sair",
        keep: "Manter",
        do_replace: "Trocar",

        working: "Criando endereços",
        with_passphrase: "Com a senha extra",
        without_passphrase: "Sem senha extra",

        save_codes: "Salvar QR",
        codes_saved: ("Códigos salvos", "Os arquivos estão em apps_data/flipbip"),
        codes_saved_with_passphrase: ("Códigos salvos", "Com a senha extra, em apps_data/flipbip"),
        keys: "Chaves",
        path: "Caminho",
        seed: "Semente",
        root: "Raiz",
        account: "Conta",
        branch: "Ramo",
        private_key: "Privada",
        public_key: "Pública",

        show_it: "Mostrar",
        add_to_it: "Pôr no fim",
        remove_it: "Tirar",
        other_letter: ("Outro alfabeto", "Use as letras do teclado"),
        too_long: ("Ficou longa demais", "Nada foi posto"),

        broken: ("Ela não abre", "Os arquivos estão danificados. Restaure com as palavras"),
        safety_text: "Quem tem as palavras tem o dinheiro.\n\
            No cartão SD elas ficam escondidas, mas a chave fica ao lado. Quem lê o cartão pode ler as palavras. Um \
            arquivo apagado muitas vezes pode ser recuperado.\n\
            A senha extra nunca é salva. Você digita toda vez. Sem ela, ou com uma letra trocada, as mesmas palavras \
            abrem outra carteira. Se você esquecer, ninguém pode ajudar.\n\
            Este aparelho não foi feito para guardar segredos. Use para valores pequenos.",
    },
};
