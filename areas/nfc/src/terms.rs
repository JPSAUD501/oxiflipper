// SPDX-License-Identifier: GPL-3.0-only

//! What a line about a card is called. The lines stay in the memory that all parts of the area share, so they have the name
//! of the words and not the words.

use oxiflipper_ui::{Both, Language, Stays};

use crate::facts::What;

/// The name of a line.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Name {
    Term(Term),
    Fact(What),
}

impl Name {
    pub const fn words(self) -> Both {
        match self {
            Self::Term(term) => term.words(),
            Self::Fact(what) => what.words(),
        }
    }
}

impl From<Term> for Name {
    fn from(term: Term) -> Self {
        Self::Term(term)
    }
}

impl From<What> for Name {
    fn from(what: What) -> Self {
        Self::Fact(what)
    }
}

macro_rules! terms {
    ($($name:ident = $english:literal $portuguese:literal,)*) => {
        /// The words of the memory and of the rules of a card.
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
        pub enum Term {
            $($name,)*
        }

        impl Term {
            pub const fn words(self) -> Both {
                match self {
                    $(Self::$name => Both($english, $portuguese),)*
                }
            }

            pub const fn of(self, language: Language) -> &'static str {
                self.words().of(language)
            }
        }
    };
}

terms! {
    AboutIt = "About it" "Sobre ele",
    Afi = "AFI" "AFI",
    AfiLocked = "AFI locked" "AFI travado",
    AllOfIt = "All of it" "Tudo",
    Answer = "Answer" "Resposta",
    Anyone = "Anyone" "Qualquer um",
    AnyoneAdds = "Anyone adds" "Todos criam",
    AnyoneLists = "Anyone lists" "Todos listam",
    AppData = "App data" "Dados do app",
    AppId = "App ID" "ID do app",
    Apps = "Apps" "Apps",
    Areas = "Areas" "Áreas",
    AtOnce = "At once" "De uma vez",
    Atqa = "ATQA" "ATQA",
    Backup = "Backup" "Com cópia",
    Batch = "Batch" "Lote",
    Blocks = "Blocks" "Blocos",
    CardSends = "Card sends" "Cartão envia",
    ChangesKeys = "Changes keys" "Troca chaves",
    ChangesRules = "Changes rules" "Muda regras",
    Chip = "Chip" "Chip",
    ChipAndProgram = "Chip, program" "Chip e prog.",
    ChipNumber = "Chip number" "N. do chip",
    Ciphered = "Ciphered" "Cifrada",
    Classic = "Classic" "Classic",
    Counter0 = "Counter 0" "Contador 0",
    Counter1 = "Counter 1" "Contador 1",
    Counter2 = "Counter 2" "Contador 2",
    Data = "Data" "Dados",
    Desfire = "DESFire" "DESFire",
    DoesNotSay = "Does not say" "Não informa",
    Dsfid = "DSFID" "DSFID",
    DsfidLocked = "DSFID locked" "DSFID travado",
    Each = "Each" "Cada um",
    EasLocked = "EAS locked" "EAS travado",
    Emv = "EMV" "EMV",
    ExtraBytes = "Extra bytes" "Bytes extras",
    FactoryKey = "Factory key" "Ch. fábrica",
    Felica = "FeliCa" "FeliCa",
    File = "File" "Arquivo",
    Flags = "Flags" "Estado",
    ForEas = "For EAS and AFI" "Para EAS e AFI",
    Frame = "Frame" "Quadro",
    Free = "Free" "Livre",
    HasOne = "Has one" "Tem",
    Hidden = "Hidden" "Oculto",
    Highest = "Highest" "Máximo",
    Ic = "IC" "IC",
    Idm = "IDm" "IDm",
    IsoA3 = "14443-3A" "14443-3A",
    IsoA4 = "14443-4A" "14443-4A",
    IsoB3 = "14443-3B" "14443-3B",
    IsoB4 = "14443-4B" "14443-4B",
    IsoV = "15693-3" "15693-3",
    Key = "Key" "Chave",
    Key0 = "Key 0" "Chave 0",
    Key1 = "Key 1" "Chave 1",
    Key2 = "Key 2" "Chave 2",
    Key3 = "Key 3" "Chave 3",
    Key4 = "Key 4" "Chave 4",
    Key5 = "Key 5" "Chave 5",
    KeyType = "Key type" "Tipo de chave",
    KeysUpTo = "Keys up to" "Chaves até",
    List = "List" "Lista",
    Locked = "Locked" "Travada",
    LongestWait = "Longest wait" "Espera máx.",
    Lowest = "Lowest" "Mínimo",
    Made = "Made" "Fabricado",
    MainKey = "Main key" "Chave mestra",
    Memory = "Memory" "Memória",
    Mode = "Mode" "Modo",
    NadAndCid = "NAD, CID" "NAD e CID",
    NeedsKey = "Needs a key" "Pede chave",
    NoKeyNeeded = "Open to all" "Abertos",
    Nobody = "Nobody" "Ninguém",
    Ntag = "NTAG" "NTAG",
    Ntag4xx = "NTAG 4xx" "NTAG 4xx",
    OlderName = "Older name" "Nome antigo",
    Open = "Open" "Aberta",
    OtherFiles = "Other files" "Outros arq.",
    Otp = "OTP" "OTP",
    Page = "Page" "Página",
    Password = "Password" "Senha",
    Plus = "Plus" "Plus",
    Pmm = "PMm" "PMm",
    Profile = "Profile" "Perfil",
    Protected = "Protected" "Protegido",
    Protection = "Protection" "Proteção",
    ReadOnly = "Read only" "Só leitura",
    ReaderSends = "Reader sends" "Leitor envia",
    Reading = "Reading" "Leitura",
    Reads = "Reads" "Lê",
    ReadsAndWrites = "Both" "Lê e escreve",
    Record = "Record" "Registro",
    Records = "Records" "Registros",
    Ring = "Ring" "Circular",
    RulesChange = "Rules change" "Regras mudam",
    Sak = "SAK" "SAK",
    Seal = "Seal" "Lacre",
    Services = "Services" "Serviços",
    Signature = "Signature" "Assinatura",
    SignatureIsSilent = "But not" "Mas não",
    SignatureSays = "It says" "Ela diz",
    Signed = "Signed" "Assinada",
    Size = "Size" "Tamanho",
    Slix = "SLIX" "SLIX",
    SplitAt = "Split at" "Dividido em",
    SplitLocked = "Split locked" "Divisão fixa",
    St25tb = "ST25TB" "ST25TB",
    Standard = "Standard" "Padrão",
    Systems = "Systems" "Sistemas",
    Text = "Text" "Texto",
    ToDestroy = "To destroy the tag" "Para destruir a tag",
    ToHide = "To hide the tag" "Para esconder a tag",
    ToRead = "To read" "Para ler",
    ToWrite = "To write" "Para escrever",
    TopUp = "Top-up" "Recarga",
    Type = "Type" "Tipo",
    Type4 = "Type 4" "Type 4",
    Unknown = "Unknown" "Desconhecido",
    UsedOn = "Used on" "Usado em",
    UsesUpTo = "Uses up to" "Usos até",
    Value = "Value" "Valor",
    Version = "Version" "Versão",
    Writes = "Writes" "Escreve",
    Writing = "Writing" "Escrita",
}
