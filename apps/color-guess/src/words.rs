// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::Both;

pub struct Words {
    pub title: &'static str,
    /// What the game is, as the app opens.
    pub what: &'static str,
    pub how: &'static str,
    pub guess: &'static str,
    pub make: &'static str,
    pub begin: &'static str,
    pub change: &'static str,
    pub level: &'static str,
    /// In the order of [`Level::ALL`](crate::colors::Level::ALL).
    pub levels: [&'static str; 3],
    pub vibrate: &'static str,
    pub light: &'static str,
    /// Where the color is, while there is one.
    pub light_on: &'static str,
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
    pub guess_was: &'static str,
    /// After a percentage: what it says of the guess.
    pub close: &'static str,
    /// Red, green and blue.
    pub parts: [&'static str; 3],
    /// The same, where there is only room for two letters.
    pub short_parts: [&'static str; 3],
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        title: "Color Guess",
        what: "Guess the code",
        how: "The color is on the device's light",
        guess: "Guess a color",
        make: "Make a color",
        begin: "Start",
        change: "Change",
        level: "Level",
        levels: ["Easy", "Normal", "Hard"],
        vibrate: "Vibrate",
        light: "Light",
        light_on: "Look at the light",
        light_off: "Light is off",
        your_color: "Your color",
        options: "Options",
        another: "New color",
        answer: "The answer",
        show: "Show",
        found: "You found it",
        in_time: "in",
        guess_was: "Your guess was",
        close: "close",
        parts: ["Red", "Green", "Blue"],
        short_parts: ["R", "G", "B"],
    },
    portuguese: Words {
        title: "Adivinhe a cor",
        what: "Ache o código",
        how: "A cor está na luz do aparelho",
        guess: "Adivinhar",
        make: "Criar uma cor",
        begin: "Começar",
        change: "Mudar",
        level: "Nível",
        levels: ["Fácil", "Normal", "Difícil"],
        vibrate: "Vibrar",
        light: "Luz",
        light_on: "Olhe para a luz",
        light_off: "Luz apagada",
        your_color: "Sua cor",
        options: "Opções",
        another: "Nova cor",
        answer: "A resposta",
        show: "Mostrar",
        found: "Você acertou",
        in_time: "em",
        guess_was: "Seu palpite era",
        close: "igual",
        parts: ["Verm.", "Verde", "Azul"],
        short_parts: ["Vm", "Vd", "Az"],
    },
};
