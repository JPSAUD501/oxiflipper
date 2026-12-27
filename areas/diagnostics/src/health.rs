// SPDX-License-Identifier: GPL-3.0-only

//! What is wrong with the device itself, which nobody would see until something fails because of it.

use oxiflipper_design::{Action, Content, Details, Fact, Icon, Scroll, Text, Touch, View};
use oxiflipper_ports::bench::{Inside, Task};
use oxiflipper_ui::{Around, Both, Change, Language, Route, Shown, Sight, Stays};

use crate::{
    Give, Options, Place, Screen, What,
    inside::TASKS,
    page::{Page, STAY, Then, icon, size},
    work::Found,
};

pub(crate) const PROBLEMS: Both = Both("Problems", "Problemas");

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Health {
    /// The clock of the device comes from its crystal, and not from the less exact one inside the chip.
    pub crystal_runs: bool,
    /// The task whose stack came nearest to its end, when less than an eighth of it was left.
    pub tight: Option<Task>,
}

impl Health {
    pub(crate) fn of(inside: &dyn Inside) -> Self {
        let left = |task: &Task| task.stack.saturating_sub(task.stack_used);
        let tight = (0..)
            .map_while(|at| inside.task(at))
            .filter(|task| left(task) < task.stack / 8)
            .min_by_key(|task| left(task));
        Self { crystal_runs: inside.crystal_runs(), tight }
    }

    /// How many things are wrong, for the row that leads there.
    pub(crate) fn words(&self, language: Language) -> Text<16> {
        match usize::from(!self.crystal_runs) + usize::from(self.tight.is_some()) {
            0 => Text::of(Both("None", "Nenhum").of(language)),
            count => Text::from_format(format_args!("{count}")),
        }
    }
}

#[derive(Stays)]
pub(crate) struct Problems {
    health: Option<Health>,
    scroll: Scroll,
}

impl Problems {
    pub fn new() -> Self {
        Self { health: None, scroll: Scroll::default() }
    }
}

impl Page for Problems {
    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let title = sight.say(PROBLEMS);
        let Some(health) = &self.health else {
            let content = Content::Loading(sight.say(Both("Looking", "Olhando")));
            return to.view("problems", &View::new(title, content));
        };
        let left = health.tight.map(|task| {
            let left = size(task.stack.saturating_sub(task.stack_used), sight.language());
            match sight.language() {
                Language::English => Text::<48>::from_format(format_args!("{}, {} left", task.name, left.as_str())),
                Language::Portuguese => Text::from_format(format_args!("{}, sobram {}", task.name, left.as_str())),
            }
        });
        let stopped = Both("Stopped. The radios may fail", "Parou. Os rádios podem falhar");
        let facts = [
            Fact::new(sight.say(Both("Crystal", "Cristal")), sight.say(stopped)),
            Fact::new(
                sight.say(Both("Stack almost full", "Pilha quase cheia")),
                left.as_ref().map_or("", Text::as_str),
            ),
        ];
        let facts = &facts[usize::from(health.crystal_runs)..1 + usize::from(left.is_some())];
        let content = if facts.is_empty() {
            Content::Message(icon(Icon::Check, sight.say(Both("Nothing wrong", "Tudo certo")), ""))
        } else {
            Content::Details(Details { facts, scroll: &self.scroll })
        };
        let action = left.is_some().then_some(Action::press(sight.say(TASKS)));
        to.view("problems", &View { action, ..View::new(title, content) });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Around<'_, '_, Options>) -> Then {
        if is_ok && self.health.is_some_and(|health| health.tight.is_some()) {
            // Back comes here again, and not to where the tasks usually are.
            return Then::Go(Route::to(Place::Tasks.whole_name()));
        }
        self.scroll.touch(touch);
        STAY
    }

    fn what(&self) -> Option<What> {
        Some(What::Health)
    }

    fn found(&mut self, found: Found, _: &mut Around<'_, '_, Options>) -> Change {
        let Found::Health(health) = found else { return Change::Stay };
        self.health = Some(health);
        Change::Progress
    }
}

pub(crate) fn scenes(give: &mut Give<'_>) {
    let (name, stack_used, stack) = ("radio", 3_968, 4_096);
    let task = Task { name, waits_for: "", priority: 3, stack_used, stack, memory: None, processor: 0 };
    let mut on = |words, health| {
        give(words, Place::Problems, Screen::Problems(Problems { health: Some(health), ..Problems::new() }));
    };
    on("", Health { crystal_runs: false, tight: Some(task) });
    on("none", Health { crystal_runs: true, tight: None });
}
