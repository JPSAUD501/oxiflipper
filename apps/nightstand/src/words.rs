// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Line;
use oxiflipper_kit::{Both, Clock, Order};

pub struct Words {
    pub title: &'static str,
    pub stopwatch: &'static str,
    pub pause: &'static str,
    pub go_on: &'static str,
    pub stop: &'static str,
    pub put_away: &'static str,
    /// From Monday on.
    days: [&'static str; 7],
    months: [&'static str; 12],
}

pub const WORDS: Both<Words> = Both {
    english: Words {
        title: "Nightstand Clock",
        stopwatch: "Stopwatch",
        pause: "Pause",
        go_on: "Go on",
        stop: "Stop",
        put_away: "Put away",
        days: ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"],
        months: ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
    },
    portuguese: Words {
        title: "Relógio de cabeceira",
        stopwatch: "Cronômetro",
        pause: "Pausar",
        go_on: "Continuar",
        stop: "Parar",
        put_away: "Guardar",
        days: ["Segunda", "Terça", "Quarta", "Quinta", "Sexta", "Sábado", "Domingo"],
        months: ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"],
    },
};

impl Words {
    pub fn day(&self, clock: &Clock) -> &'static str {
        self.days[clock.time.weekday() as usize]
    }

    /// 25 Dec 2026, in the order of this person. With a word for the month nobody takes it for the day.
    pub fn date(&self, clock: &Clock) -> Line {
        let [year, month, day] = clock.time.date();
        let month = self.months[usize::from(month - 1)];
        match clock.order {
            Order::DayMonthYear => Line::from_format(format_args!("{day} {month} {year}")),
            Order::MonthDayYear => Line::from_format(format_args!("{month} {day}, {year}")),
            Order::YearMonthDay => Line::from_format(format_args!("{year} {month} {day}")),
        }
    }
}
