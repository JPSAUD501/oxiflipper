// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{Both, Language};

use crate::{
    codes::Code,
    method::{Group, Key, Method, Number, Phrase, Way},
};

pub struct Words {
    pub title: &'static str,
    /// In the order of `Group::ALL`.
    pub groups: [&'static str; 3],
    pub about: &'static str,
    pub all_about: &'static str,
    pub open: &'static str,
    pub read: &'static str,
    pub learn: &'static str,
    /// What is done, there and back, in the order of `Group::ALL`.
    pub ways: [[&'static str; 2]; 3],
    /// In the order of `Number`.
    pub numbers: [&'static str; 5],
    pub key: &'static str,
    pub key_16: &'static str,
    /// Of a key, for one and for more of them.
    pub letters: [&'static str; 2],
    pub change: &'static str,
    pub text: &'static str,
    pub write: &'static str,
    pub write_more: &'static str,
    pub write_new: &'static str,
    pub from_file: &'static str,
    pub no_file: &'static str,
    pub bytes: &'static str,
    pub options: &'static str,
    pub save: &'static str,
    pub name: &'static str,
    pub show_code: &'static str,
    pub show: &'static str,
    pub tag: &'static str,
    pub start: &'static str,
    /// While the device is a tag.
    pub hold: &'static str,
    pub hold_body: &'static str,
    pub use_it: &'static str,
    pub use_action: &'static str,
    pub saved: &'static str,
    pub saved_body: &'static str,
    pub go_on: &'static str,
    pub lose_it: &'static str,
    pub keep: &'static str,
    pub lose: &'static str,
    pub key_letters: &'static str,
    pub key_letters_body: &'static str,
    pub key_length: &'static str,
    /// Before and after how long it is.
    pub key_length_body: [&'static str; 2],
    /// In the order of `Code`.
    pub not_code: [&'static str; 4],
    pub not_code_body: [&'static str; 4],
    pub alone: &'static str,
    /// Before and after how many there are.
    pub alone_body: [&'static str; 2],
    pub nothing: &'static str,
    pub nothing_body: &'static str,
    pub too_long: &'static str,
    /// Before and after how many there is room for.
    pub too_long_body: [&'static str; 2],
    pub result_too_long: &'static str,
    pub result_too_long_body: &'static str,
    pub no_text: &'static str,
    pub no_text_body: &'static str,
    pub empty: &'static str,
    pub empty_body: &'static str,
    pub code_too_long: &'static str,
    pub code_too_long_body: &'static str,
    pub tag_too_long: &'static str,
}

impl Words {
    pub const fn group(&self, group: Group) -> &'static str {
        self.groups[group as usize]
    }

    pub const fn way(&self, group: Group, way: Way) -> &'static str {
        self.ways[group as usize][way as usize]
    }

    pub const fn key(&self, key: Key) -> &'static str {
        match key {
            Key::Number(number) => self.number(number),
            Key::Phrase(_) => self.key,
        }
    }

    pub const fn number(&self, number: Number) -> &'static str {
        self.numbers[number as usize]
    }

    /// Over the keyboard, where there is room to say how long it is.
    pub const fn phrase(&self, phrase: Phrase) -> &'static str {
        match phrase {
            Phrase::Sixteen => self.key_16,
            Phrase::Word | Phrase::Secret => self.key,
        }
    }

    pub const fn not_code(&self, code: Code) -> (&'static str, &'static str) {
        (self.not_code[code as usize], self.not_code_body[code as usize])
    }
}

impl Method {
    pub fn name(self, language: Language) -> &'static str {
        const fn both(name: &'static str) -> Both<&'static str> {
            Both { english: name, portuguese: name }
        }
        let name = match self {
            Self::Aes128 => both("AES-128"),
            Self::Affine => Both { english: "Affine", portuguese: "Afim" },
            Self::Atbash => both("Atbash"),
            Self::Baconian => Both { english: "Baconian", portuguese: "Bacon" },
            Self::Beaufort => both("Beaufort"),
            Self::Caesar => Both { english: "Caesar", portuguese: "César" },
            Self::Playfair => both("Playfair"),
            Self::Polybius => Both { english: "Polybius", portuguese: "Políbio" },
            Self::Porta => both("Porta"),
            Self::RailFence => Both { english: "Rail fence", portuguese: "Cerca" },
            Self::Rc4 => both("RC4"),
            Self::Rot13 => both("ROT13"),
            Self::Scytale => Both { english: "Scytale", portuguese: "Cítala" },
            Self::Vigenere => both("Vigenère"),
            Self::Blake2s => both("BLAKE2s"),
            Self::Fnv1a => both("FNV-1a"),
            Self::Md2 => both("MD2"),
            Self::Md5 => both("MD5"),
            Self::Murmur3 => both("Murmur3"),
            Self::Sha1 => both("SHA-1"),
            Self::Sha224 => both("SHA-224"),
            Self::Sha256 => both("SHA-256"),
            Self::Sha384 => both("SHA-384"),
            Self::Sha512 => both("SHA-512"),
            Self::SipHash => both("SipHash"),
            Self::XxHash64 => both("xxHash64"),
            Self::Base32 => both("Base32"),
            Self::Base58 => both("Base58"),
            Self::Base64 => both("Base64"),
        };
        name.of(language)
    }
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        title: "FlipCrypt",
        groups: ["Ciphers", "Hashes", "Encodings"],
        about: "About",
        all_about: "A cipher hides a text, and its key brings it back.\n\
            A hash gives any text a number as long as all others. There is no way back, but the same text always has the \
            same one.\n\
            An encoding writes a text with other signs. It has no key, so it hides nothing.\n\
            Learn tells the story of each one. This app is for that: do not trust it with a real secret.\n\
            The text and the keys stay when you go from one to another, until you leave the app. A result is only on the \
            SD card when you save it, and From a file opens it again.\n\
            It follows FlipCrypt by Tyl3rA.",
        open: "Open",
        read: "Read",
        learn: "Learn",
        ways: [["Encrypt", "Decrypt"], ["Hash", "Hash"], ["Encode", "Decode"]],
        numbers: ["Shift", "Times a", "Plus b", "Rows", "Around"],
        key: "Key",
        key_16: "Key, 16 letters",
        letters: ["letter", "letters"],
        change: "Change",
        text: "Text",
        write: "Write",
        write_more: "Write more",
        write_new: "New text",
        from_file: "From a file",
        no_file: "Files that end in .txt show up here",
        bytes: "Bytes, in hex",
        options: "Options",
        save: "Save",
        name: "Name",
        show_code: "QR code",
        show: "Show",
        tag: "NFC tag",
        start: "Start",
        hold: "Hold a phone to it",
        hold_body: "The phone reads the result as a tag",
        use_it: "Go on with it",
        use_action: "Use",
        saved: "Saved",
        saved_body: "From a file opens it again",
        go_on: "Go on",
        lose_it: "Lose this text?",
        keep: "Keep it",
        lose: "Lose it",
        key_letters: "The key has no letters",
        key_letters_body: "Only A to Z count in it",
        key_length: "The key needs 16 letters",
        key_length_body: ["It has ", ". One with an accent counts as two"],
        not_code: ["This is not hex", "This is not Base32", "This is not Base58", "This is not Base64"],
        not_code_body: [
            "It is pairs of 0 to 9 and A to F",
            "It is A to Z and 2 to 7",
            "It is letters and digits, but no 0, O, I or l",
            "It is letters, digits, + and /",
        ],
        alone: "One letter is alone",
        alone_body: ["Playfair reads pairs, and here are ", " letters"],
        nothing: "Nothing comes out",
        nothing_body: "The text has nothing that this one reads",
        too_long: "The text is too long",
        too_long_body: ["There is room for ", " letters. One with an accent counts as two"],
        result_too_long: "The result is too long",
        result_too_long_body: "Try it with a shorter text",
        no_text: "This is no text",
        no_text_body: "The file has something else in it",
        empty: "The file is empty",
        empty_body: "Choose another one",
        code_too_long: "Too long for a QR code",
        code_too_long_body: "The display has no room for it",
        tag_too_long: "Too long for a tag",
    },
    portuguese: Words {
        title: "FlipCrypt",
        groups: ["Cifras", "Hashes", "Códigos"],
        about: "Sobre",
        all_about: "Uma cifra esconde um texto, e a chave dela o traz de volta.\n\
            Um hash dá a qualquer texto um número do mesmo tamanho que os outros. Não há volta, mas o mesmo texto sempre \
            tem o mesmo.\n\
            Um código escreve um texto com outros sinais. Não tem chave, então não esconde nada.\n\
            Aprender conta a história de cada um. Este app é para isso: não confie a ele um segredo de verdade.\n\
            O texto e as chaves ficam quando você vai de um para outro, até sair do app. Um resultado só vai para o \
            cartão SD quando você salva, e Do cartão o abre de novo.\n\
            Segue o FlipCrypt de Tyl3rA.",
        open: "Abrir",
        read: "Ler",
        learn: "Aprender",
        ways: [["Cifrar", "Decifrar"], ["Calcular", "Calcular"], ["Codificar", "Decodificar"]],
        numbers: ["Passo", "Vezes a", "Mais b", "Linhas", "Volta"],
        key: "Chave",
        key_16: "Chave, 16 letras",
        letters: ["letra", "letras"],
        change: "Mudar",
        text: "Texto",
        write: "Digitar",
        write_more: "Digitar mais",
        write_new: "Novo texto",
        from_file: "Do cartão",
        no_file: "Arquivos que terminam em .txt aparecem aqui",
        bytes: "Bytes, em hex",
        options: "Opções",
        save: "Salvar",
        name: "Nome",
        show_code: "QR code",
        show: "Mostrar",
        tag: "Tag NFC",
        start: "Iniciar",
        hold: "Encoste um celular",
        hold_body: "Ele lê o resultado como uma tag",
        use_it: "Seguir com ele",
        use_action: "Usar",
        saved: "Salvo",
        saved_body: "Do cartão o abre de novo",
        go_on: "Continuar",
        lose_it: "Perder este texto?",
        keep: "Manter",
        lose: "Perder",
        key_letters: "A chave não tem letras",
        key_letters_body: "Só A a Z contam nela",
        key_length: "A chave precisa de 16 letras",
        key_length_body: ["Ela tem ", ". Uma com acento conta como duas"],
        not_code: ["Isto não é hex", "Isto não é Base32", "Isto não é Base58", "Isto não é Base64"],
        not_code_body: [
            "São pares de 0 a 9 e A a F",
            "São A a Z e 2 a 7",
            "São letras e dígitos, mas sem 0, O, I ou l",
            "São letras, dígitos, + e /",
        ],
        alone: "Uma letra ficou só",
        alone_body: ["Playfair lê pares, e aqui há ", " letras"],
        nothing: "Não sai nada",
        nothing_body: "O texto não tem nada que este leia",
        too_long: "O texto é longo demais",
        too_long_body: ["Cabem ", " letras. Uma com acento conta como duas"],
        result_too_long: "O resultado é longo demais",
        result_too_long_body: "Tente com um texto mais curto",
        no_text: "Isto não é um texto",
        no_text_body: "O arquivo tem outra coisa",
        empty: "O arquivo está vazio",
        empty_body: "Escolha outro",
        code_too_long: "Longo demais para um QR code",
        code_too_long_body: "Ele não cabe na tela",
        tag_too_long: "Longo demais para uma tag",
    },
};
