// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

use crate::bars::Kind;

pub struct Words {
    pub title: &'static str,
    pub show: &'static str,
    pub edit: &'static str,
    pub new: &'static str,
    pub help: &'static str,
    pub open: &'static str,
    pub read: &'static str,
    pub begin: &'static str,
    pub none_yet: &'static str,
    pub kind: &'static str,
    pub name: &'static str,
    pub data: &'static str,
    pub save: &'static str,
    pub delete: &'static str,
    pub change: &'static str,
    pub delete_it: &'static str,
    pub keep: &'static str,
    pub leave_it: &'static str,
    pub go_on: &'static str,
    pub leave: &'static str,
    pub deleted: &'static str,
    pub no_code: &'static str,
    pub last_digit: &'static str,
    /// The digit goes between them.
    pub last_digit_body: [&'static str; 2],
    pub too_wide: &'static str,
    pub too_wide_body: &'static str,
    pub other_kind: &'static str,
    pub other_kind_body: &'static str,
    /// What goes in each kind of code.
    pub rules: fn(Kind) -> &'static str,
    pub all_rules: &'static str,
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        title: "Barcode",
        show: "Show",
        edit: "Edit",
        new: "New",
        help: "Types",
        open: "Open",
        read: "Read",
        begin: "Start",
        none_yet: "Make one with New",
        kind: "Type",
        name: "Name",
        data: "Data",
        save: "Save",
        delete: "Delete",
        change: "Change",
        delete_it: "Delete for good?",
        keep: "Keep it",
        leave_it: "Lose the changes?",
        go_on: "Go on",
        leave: "Leave",
        deleted: "Deleted",
        no_code: "The data does not fit",
        last_digit: "The last digit is off",
        last_digit_body: ["It has to be ", ". Fix it, or leave it out"],
        too_wide: "It is too wide",
        too_wide_body: "Shorter data makes a code that fits here",
        other_kind: "The type is not known",
        other_kind_body: "Choose one in Edit",
        rules: |kind| match kind {
            Kind::UpcA => "It takes 11 or 12 digits",
            Kind::Ean8 => "It takes 7 or 8 digits",
            Kind::Ean13 => "It takes 12 or 13 digits",
            Kind::Code39 => "It takes A to Z, digits and - . $ / + %",
            Kind::Code128 => "It takes all but letters with accents",
            Kind::Code128C => "It takes digits, two by two",
            Kind::Codabar => "It takes digits and - $ : / . + with A to D at each end",
        },
        all_rules: "UPC-A: 11 digits, and one that is worked out.\n\
            EAN-8: 7 digits, and one that is worked out.\n\
            EAN-13: 12 digits, and one that is worked out.\n\
            CODE-39: A to Z, digits, spaces and - . $ / + %\n\
            CODE-128: all but letters with accents.\n\
            CODE-128C: digits, two by two.\n\
            Codabar: digits and - $ : / . + between two letters from A to D, such as A123B.",
    },
    portuguese: Words {
        title: "Código de barras",
        show: "Mostrar",
        edit: "Editar",
        new: "Novo",
        help: "Tipos",
        open: "Abrir",
        read: "Ler",
        begin: "Criar",
        none_yet: "Crie um em Novo",
        kind: "Tipo",
        name: "Nome",
        data: "Dados",
        save: "Salvar",
        delete: "Apagar",
        change: "Mudar",
        delete_it: "Apagar de vez?",
        keep: "Manter",
        leave_it: "Perder as mudanças?",
        go_on: "Continuar",
        leave: "Sair",
        deleted: "Apagado",
        no_code: "Os dados não servem",
        last_digit: "O último dígito não bate",
        last_digit_body: ["Ele tem que ser ", ". Corrija, ou deixe de fora"],
        too_wide: "É largo demais",
        too_wide_body: "Com menos dados o código cabe aqui",
        other_kind: "Tipo não conhecido",
        other_kind_body: "Escolha um em Editar",
        rules: |kind| match kind {
            Kind::UpcA => "Ele leva 11 ou 12 dígitos",
            Kind::Ean8 => "Ele leva 7 ou 8 dígitos",
            Kind::Ean13 => "Ele leva 12 ou 13 dígitos",
            Kind::Code39 => "Ele leva A a Z, dígitos e - . $ / + %",
            Kind::Code128 => "Ele leva tudo, menos letras com acento",
            Kind::Code128C => "Ele leva dígitos, de dois em dois",
            Kind::Codabar => "Ele leva dígitos e - $ : / . + com A a D em cada ponta",
        },
        all_rules: "UPC-A: 11 dígitos, e mais um que é calculado.\n\
            EAN-8: 7 dígitos, e mais um que é calculado.\n\
            EAN-13: 12 dígitos, e mais um que é calculado.\n\
            CODE-39: A a Z, dígitos, espaços e - . $ / + %\n\
            CODE-128: tudo, menos letras com acento.\n\
            CODE-128C: dígitos, de dois em dois.\n\
            Codabar: dígitos e - $ : / . + entre duas letras de A a D, como A123B.",
    },
};
