// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub title: &'static str,
    pub guess: &'static str,
    pub make: &'static str,
    pub begin: &'static str,
    pub change: &'static str,
    pub level: &'static str,
    /// In the order of [`Level::ALL`](crate::colors::Level::ALL).
    pub levels: [&'static str; 3],
    pub vibrate: &'static str,
    pub light: &'static str,
    pub light_off: &'static str,
    pub your_color: &'static str,
    pub options: &'static str,
    pub another: &'static str,
    pub answer: &'static str,
    pub show: &'static str,
    pub found: &'static str,
    /// Between the color and the time it took.
    pub in_time: &'static str,
    /// Before how close the last guess was.
    pub close: &'static str,
    /// Red, green and blue.
    pub parts: [&'static str; 3],
    /// The same, where there is only room for two letters.
    pub short_parts: [&'static str; 3],
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        title: "Color Guess",
        guess: "Guess a color",
        make: "Make a color",
        begin: "Start",
        change: "Change",
        level: "Level",
        levels: ["Easy", "Normal", "Hard"],
        vibrate: "Vibrate",
        light: "Light",
        light_off: "Light is off",
        your_color: "Your color",
        options: "Options",
        another: "New color",
        answer: "The answer",
        show: "Show",
        found: "You found it",
        in_time: "in",
        close: "Your guess was at",
        parts: ["Red", "Green", "Blue"],
        short_parts: ["R", "G", "B"],
    },
    portuguese: Words {
        title: "Adivinhe a cor",
        guess: "Adivinhar",
        make: "Criar uma cor",
        begin: "Começar",
        change: "Mudar",
        level: "Nível",
        levels: ["Fácil", "Normal", "Difícil"],
        vibrate: "Vibrar",
        light: "Luz",
        light_off: "Luz apagada",
        your_color: "Sua cor",
        options: "Opções",
        another: "Nova cor",
        answer: "A resposta",
        show: "Mostrar",
        found: "Você acertou",
        in_time: "em",
        close: "Seu palpite estava em",
        parts: ["Verm.", "Verde", "Azul"],
        short_parts: ["Vm", "Vd", "Az"],
    },
};
