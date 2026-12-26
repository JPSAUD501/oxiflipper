// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

use crate::{pen::Tool, store::Format};

/// What is large, and what is under it.
type Told = (&'static str, &'static str);

pub struct Words {
    pub name_of_app: &'static str,
    /// Of a picture that nobody gave a name.
    pub new_name: &'static str,
    pub draw: &'static str,
    pub frame: &'static str,
    pub help: &'static str,
    /// In the order of [`Tool::ALL`].
    tools: [&'static str; Tool::ALL.len()],
    pub radius: &'static str,
    pub undo: &'static str,

    pub view: &'static str,
    pub play: &'static str,
    pub choose: &'static str,
    pub copy: &'static str,
    pub add: &'static str,
    pub carry: &'static str,
    pub speed: &'static str,
    /// After a number: so many in a second.
    pub a_second: &'static str,
    pub delete: &'static str,
    pub paused: &'static str,

    pub new: &'static str,
    pub open: &'static str,
    pub save: &'static str,
    pub type_it: &'static str,
    pub name: &'static str,
    pub none_here: &'static str,

    pub size: &'static str,
    pub other_size: &'static str,
    pub width: &'static str,
    pub height: &'static str,
    pub begin: &'static str,
    pub change: &'static str,

    pub frames: &'static str,
    pub all: &'static str,
    c: &'static str,
    pub only: &'static str,
    pub its_name: &'static str,
    pub picture: &'static str,

    pub lose: &'static str,
    pub keep: &'static str,
    pub lose_it: &'static str,
    pub replace: &'static str,
    pub keep_file: &'static str,
    pub other_name: &'static str,
    pub replace_it: &'static str,

    pub go_on: &'static str,
    pub saved: Told,
    pub saved_all: Told,
    pub saved_one: Told,
    pub restored: Told,
    pub cut: Told,
    pub other_kind: Told,
    pub damaged: Told,
    pub too_large: Told,
    pub no_room: Told,
    pub typed: Told,
    pub left_out: Told,
    pub lost: Told,
    pub not_kept: &'static str,
    pub leave: &'static str,

    /// How to use it, each page with its name.
    pub pages: [(&'static str, &'static str); 3],
}

impl Words {
    pub const fn tool(&self, tool: Tool) -> &'static str {
        self.tools[tool as usize]
    }

    pub const fn format(&self, format: Format) -> &'static str {
        match format {
            Format::Png => "PNG",
            Format::C => self.c,
            Format::Xbm => "XBM",
            Format::Bmx => "BMX",
        }
    }
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        name_of_app: "Icon Editor",
        new_name: "icon",
        draw: "Draw",
        frame: "Frame",
        help: "Help",
        tools: ["Dots", "Line", "Circle", "Box", "Block", "Erase"],
        radius: "Radius",
        undo: "Undo",

        view: "View",
        play: "Play",
        choose: "Choose",
        copy: "Copy",
        add: "Add empty",
        carry: "Move",
        speed: "Speed",
        a_second: "/s",
        delete: "Delete",
        paused: "Paused",

        new: "New",
        open: "Open",
        save: "Save",
        type_it: "Type",
        name: "Name",
        none_here: "PNG, C, XBM and BMX files show up here",

        size: "Size",
        other_size: "Another size",
        width: "Width",
        height: "Height",
        begin: "Start",
        change: "Change",

        frames: "Frames",
        all: "All",
        c: "C code",
        only: "Only",
        its_name: "Name",
        picture: "Picture",

        lose: "Lose the changes?",
        keep: "Keep them",
        lose_it: "Lose them",
        replace: "Replace it?",
        keep_file: "Keep it",
        other_name: "Other name",
        replace_it: "Replace",

        go_on: "Go on",
        saved: ("Saved", ""),
        saved_all: ("Saved", "All the frames"),
        saved_one: ("Saved", "Only this frame, and not the others"),
        restored: ("Here it is again", "It was not saved when the app closed"),
        cut: ("Not all of it came", "The file is damaged. This is what was in it"),
        other_kind: ("This file does not open", "It is not a picture that is known here"),
        damaged: ("This file does not open", "What is in it is not right"),
        too_large: ("Too large", "It does not fit in the memory"),
        no_room: ("No room", "There is no memory for one more frame"),
        typed: ("Typed", "All of it went to the computer"),
        left_out: ("Some letters are missing", "The keyboard of the computer does not have them"),
        lost: ("It was cut off", "The computer went away, or there was none"),
        not_kept: "The changes will be lost",
        leave: "Leave",

        pages: [
            (
                "Keys",
                "The arrows move the pen. Hold one to go on.\n\
                 With Dots, OK turns a dot dark or light. Hold OK and move to draw on.\n\
                 With the others, OK starts the shape and OK again ends it. A circle starts in its middle.\n\
                 Back gives up a shape, and then goes to the menu.\n\
                 Undo takes back the last thing you did, and again brings it back.\n\
                 While it plays, OK stops it, Left and Right go through the frames, and Up and Down change the size.",
            ),
            (
                "Files",
                "They are in apps_data/iconedit on the SD card.\n\
                 PNG is for any program. An animation is a folder of them, and opens again from any of its frames.\n\
                 C is for the code of a Flipper app. It keeps the frames and the speed.\n\
                 XBM is C code with one picture.\n\
                 BMX is one picture, packed as the Flipper does.\n\
                 Only C and the PNG folder keep an animation.",
            ),
            (
                "Computer",
                "Type sends the picture through the cable, as a keyboard would.\n\
                 C and XBM go into any editor.\n\
                 PNG and BMX need receive.py on the computer. It comes with Oxiflipper.\n\
                 The computer needs a keyboard set to English (US).",
            ),
        ],
    },
    portuguese: Words {
        name_of_app: "Editor de ícones",
        new_name: "desenho",
        draw: "Desenhar",
        frame: "Quadro",
        help: "Ajuda",
        tools: ["Pontos", "Linha", "Círculo", "Caixa", "Bloco", "Apagar"],
        radius: "Raio",
        undo: "Desfazer",

        view: "Ver",
        play: "Animar",
        choose: "Escolher",
        copy: "Copiar",
        add: "Pôr vazio",
        carry: "Mover",
        speed: "Ritmo",
        a_second: "/s",
        delete: "Apagar",
        paused: "Pausado",

        new: "Novo",
        open: "Abrir",
        save: "Salvar",
        type_it: "Digitar",
        name: "Nome",
        none_here: "Arquivos PNG, C, XBM e BMX aparecem aqui",

        size: "Tamanho",
        other_size: "Outro",
        width: "Largura",
        height: "Altura",
        begin: "Começar",
        change: "Mudar",

        frames: "Quadros",
        all: "Todos",
        c: "Código C",
        only: "Só",
        its_name: "Nome",
        picture: "Desenho",

        lose: "Perder as mudanças?",
        keep: "Manter",
        lose_it: "Perder",
        replace: "Substituir?",
        keep_file: "Manter",
        other_name: "Outro nome",
        replace_it: "Substituir",

        go_on: "Continuar",
        saved: ("Salvo", ""),
        saved_all: ("Salvo", "Todos os quadros"),
        saved_one: ("Salvo", "Só este quadro, e não os outros"),
        restored: ("Aqui está de novo", "Não estava salvo quando o app fechou"),
        cut: ("Não veio tudo", "O arquivo está danificado. Isto é o que havia nele"),
        other_kind: ("Este arquivo não abre", "Não é um desenho conhecido aqui"),
        damaged: ("Este arquivo não abre", "O conteúdo dele está errado"),
        too_large: ("Grande demais", "Não cabe na memória"),
        no_room: ("Sem espaço", "Não há memória para mais um quadro"),
        typed: ("Digitado", "Tudo foi para o computador"),
        left_out: ("Faltam letras", "O teclado do computador não tem algumas delas"),
        lost: ("Ficou pela metade", "O computador sumiu, ou não havia nenhum"),
        not_kept: "As mudanças vão se perder",
        leave: "Sair",

        pages: [
            (
                "Teclas",
                "As setas movem a caneta. Segure uma para continuar.\n\
                 Com Pontos, OK escurece ou clareia um ponto. Segure OK e mova para riscar.\n\
                 Com as outras, OK começa a forma e OK de novo termina. Um círculo começa no meio.\n\
                 Voltar desiste da forma, e depois vai para o menu.\n\
                 Desfazer tira a última coisa que você fez, e de novo a traz de volta.\n\
                 Enquanto anima, OK para, Esquerda e Direita passam os quadros, e Cima e Baixo mudam o tamanho.",
            ),
            (
                "Arquivos",
                "Ficam em apps_data/iconedit no cartão SD.\n\
                 PNG serve para qualquer programa. Uma animação é uma pasta deles, e abre de novo por qualquer quadro.\n\
                 C é para o código de um app do Flipper. Guarda os quadros e o ritmo.\n\
                 XBM é código C com um desenho.\n\
                 BMX é um desenho, compactado como o Flipper faz.\n\
                 Só o C e a pasta de PNG guardam uma animação.",
            ),
            (
                "Computador",
                "Digitar manda o desenho pelo cabo, como um teclado faria.\n\
                 C e XBM vão para qualquer editor.\n\
                 PNG e BMX precisam do receive.py no computador. Ele vem com o Oxiflipper.\n\
                 O computador precisa do teclado em inglês (EUA).",
            ),
        ],
    },
};
