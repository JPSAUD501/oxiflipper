// SPDX-License-Identifier: GPL-3.0-only

//! A remote that did not exist before: its maker, its kind and its numbers. Its name is the one of `name`, and nothing
//! is on the card before that was chosen.

use oxiflipper_design::{
    Action, Alphabet, Content, Detail, Found as Choices, Icon, Keyboard, Line, List, Message, Name, Picture, Row, Text,
    View,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Both, CardTrouble, Change, Choice as _, Shown, Sight, Stays, Step, words::common};

use crate::{
    About, Brand, ENDING, FOLDER, Model, Numbers, Options, Part, Place, Problem, Screen, Sheet, Subghz, Work,
    lessons::Course, name::Naming, words,
};

/// The row has no room for more beside its icon, so the title of the next screen has all of it.
pub(crate) const NEW: Both = Both("New remote", "Novo");
const NEW_REMOTE: Both = Both("New remote", "Novo controle");
pub(crate) const CHOOSE: Both = Both("Choose", "Escolher");
const NOT_SURE: Both = Both("Not sure?", "Não sabe?");
const CANNOT_MAKE: Both = Both("Cannot make it", "Não dá para criar");
const NO_KEY_OF_MAKER: Both =
    Both("The key of this maker is not on the card", "A chave deste fabricante não está no cartão");
const OTHER_MAKER: Both = Both("Other maker", "Outra marca");
/// Why to put a card in.
pub(crate) const KEYS_ARE_THERE: Both = Both("The keys of this maker are on it", "As chaves do fabricante ficam nele");
const NAME_IT: Both = Both("Name it", "Dar nome");
const TEACH_IT: Both = Both("Teach it", "Cadastrar");
const USE_IT: Both = Both("Use it", "Usar");
pub(crate) const NOT_VALID: Both = Both("Not valid", "Inválido");

/// A remote that nobody saved yet.
#[derive(Stays)]
pub(crate) struct Making {
    pub model: Model,
    /// The model in words, for the screens of the parts that have no recipes.
    pub title: Line,
    /// None until the dice were rolled, for which the card has to have what its maker needs.
    pub numbers: Option<Numbers>,
    /// The code on the keyboard is typed, and nobody knows yet whether a remote can have it.
    pub is_typed: bool,
    /// How it will be called, and whatever is typed for it.
    pub naming: Naming,
}

/// "CAME Atomo", for what is said beside other things.
fn short(model: Model) -> Line {
    let (brand, kind) = (model.brand().name(), model.recipe().kind());
    if kind.is_empty() { Line::of(brand) } else { Line::from_format(format_args!("{brand} {kind}")) }
}

/// "CAME Atomo 433".
pub(crate) fn whole(model: Model) -> Line {
    let short = short(model);
    match model.recipe().band() {
        Some(band) => Line::from_format(format_args!("{} {band}", short.as_str())),
        None => short,
    }
}

/// "Atomo 433", under the name of the maker.
fn kind(model: Model) -> Text<24> {
    let recipe = model.recipe();
    match (recipe.kind(), recipe.band()) {
        (kind, None) => Text::of(kind),
        ("", Some(band)) => Text::from_format(format_args!("{band}")),
        (kind, Some(band)) => Text::from_format(format_args!("{kind} {band}")),
    }
}

impl Part {
    const fn words(self) -> Both {
        match self {
            Self::Code => words::CODE,
            Self::Serial => words::SERIAL,
            Self::Button => words::BUTTON,
            Self::Counter => words::COUNTER,
            Self::Seed => words::SEED,
        }
    }

    fn of(self, numbers: &Numbers) -> u64 {
        match self {
            Self::Code | Self::Serial => numbers.first,
            Self::Button => numbers.button.into(),
            Self::Counter => numbers.counter.into(),
            Self::Seed => numbers.seed.into(),
        }
    }
}

fn digits(number: u64, count: usize) -> Text<16> {
    Text::from_format(format_args!("{number:0count$X}"))
}

impl Subghz {
    pub(crate) fn makers(options: &Options) -> Place {
        Place::new(Screen::Makers).on_row(options.new_maker.row())
    }

    /// What is being made. None once it is saved.
    pub(crate) fn making(&self) -> Option<(Model, Option<Numbers>)> {
        match &self.sheet {
            Sheet::Making(making) => Some((making.model, making.numbers)),
            _ => None,
        }
    }

    pub(crate) fn has_numbers(&self) -> bool {
        self.making().is_some_and(|(_, numbers)| numbers.is_some())
    }

    /// The numbers that a person can change, how many digits each has, and what it is now.
    pub(crate) fn parts(&self) -> &'static [(Part, usize)] {
        self.making().map_or(&[], |(model, _)| model.recipe().parts())
    }

    /// The maker whose kind the search for a frequency is to tell.
    pub(crate) fn unsure_of(&self) -> Option<Brand> {
        self.way.back().find_map(|place| if let Screen::Kinds(brand) = place.screen { Some(brand) } else { None })
    }

    /// The kind of this frequency is selected, and not chosen.
    pub(crate) fn is_at(&mut self, brand: Brand, hertz: u32) -> Step {
        self.way.pop_to(|screen| screen == Screen::Kinds(brand));
        self.way.top_mut().row = brand.near(hertz) as u8;
        Change::Returned.into()
    }

    pub(crate) fn rolled(&mut self, numbers: Numbers) -> Step {
        if let Sheet::Making(making) = &mut self.sheet {
            making.numbers = Some(numbers);
            if core::mem::take(&mut making.is_typed) {
                return self.leave();
            }
        }
        Change::Moved.into()
    }

    /// The dice are only not rolled when the card does not have the keys of the maker, and a number that was typed is only
    /// refused when no remote has it.
    pub(crate) fn was_rolled(&mut self, failure: Option<ProblemCode>) -> Step {
        if let Sheet::Making(Making { is_typed: is_typed @ true, .. }) = &mut self.sheet {
            *is_typed = false;
            return self.refuse_number();
        }
        if self.screen() != Screen::Names(About::New) || self.has_numbers() {
            return Change::Stay.into();
        }
        if failure.is_none() {
            return self.leave();
        }
        if let Some(trouble) = failure.and_then(CardTrouble::of) {
            return Step::Card(trouble.saying(KEYS_ARE_THERE));
        }
        self.way.replace(Screen::NoKeys);
        Change::Opened.into()
    }

    fn make(&mut self, model: Model) -> Step {
        self.sheet = Sheet::Making(Making {
            model,
            title: whole(model),
            numbers: None,
            is_typed: false,
            naming: Naming::default(),
        });
        self.go(Screen::Names(About::New))
    }

    /// With one kind there is nothing to choose.
    pub(crate) fn go_brand(&mut self, brand: Brand) -> Step {
        let mut models = brand.models();
        match (models.len(), models.next()) {
            (1, Some(model)) => self.make(model),
            _ => self.go(Screen::Kinds(brand)),
        }
    }

    pub(crate) fn make_rows(&self) -> usize {
        match self.screen() {
            Screen::Makers => Brand::ALL.len(),
            Screen::Kinds(brand) => brand.models().len() + usize::from(brand.asks_for_frequency()),
            Screen::Numbers => self.parts().len() + 1,
            Screen::Made(_) => 2,
            _ => 0,
        }
    }

    pub(crate) fn press_make(&mut self, options: &mut Options) -> Step {
        let row = self.row();
        match self.screen() {
            Screen::Makers => {
                let Some(brand) = Brand::ALL.get(row).copied() else { return Change::Stay.into() };
                options.new_maker = brand;
                self.go_brand(brand)
            }
            Screen::Kinds(brand) => match brand.models().nth(row) {
                Some(model) => self.make(model),
                None => self.go(Screen::Analyzer { is_on: true }),
            },
            Screen::Numbers => match self.parts().get(row) {
                Some((part, count)) => self.go_type(*part, *count),
                None => self.leave(),
            },
            Screen::NoKeys => {
                self.way.pop_to(|screen| screen == Screen::Makers);
                Change::Returned.into()
            }
            Screen::Made(model) if row == 0 => {
                let recipe = model.recipe();
                self.go_teach(Course::of(recipe.protocol, recipe.key.unwrap_or_default()))
            }
            Screen::Made(_) => self.go(Screen::Gate),
            _ => Change::Stay.into(),
        }
    }

    fn go_type(&mut self, part: Part, count: usize) -> Step {
        /// Each count of digits, for a keyboard that takes no other.
        static LENGTHS: [[usize; 1]; 17] = {
            let mut lengths = [[0]; 17];
            let mut at = 0;
            while at < lengths.len() {
                lengths[at] = [at];
                at += 1;
            }
            lengths
        };
        let Sheet::Making(Making { numbers: Some(numbers), naming, .. }) = &mut self.sheet else {
            return Change::Stay.into();
        };
        let text = digits(part.of(numbers), count);
        naming.keyboard =
            Keyboard::new(Alphabet::Hex, count).with_lengths(&LENGTHS[count.min(16)]).with_text(text.as_str());
        self.go(Screen::TypeNumber(part))
    }

    /// The number that was typed is there from now on, or the keyboard says that it cannot be.
    pub(crate) fn set_number(&mut self, part: Part) -> Step {
        let typed = self.typed_number(part);
        let Sheet::Making(making) = &mut self.sheet else { return Change::Stay.into() };
        match typed {
            // What else is in a code follows from the number, and only its protocol knows how.
            Some(_) if part == Part::Code => {
                making.is_typed = true;
                Change::Stay.into()
            }
            Some(changed) => {
                making.numbers = Some(changed);
                self.leave()
            }
            None => self.refuse_number(),
        }
    }

    /// The numbers with the one on the keyboard. None when no remote of this kind can have it.
    fn typed_number(&self, part: Part) -> Option<Numbers> {
        let Sheet::Making(Making { model, numbers: Some(numbers), naming, .. }) = &self.sheet else { return None };
        let value = u64::from_str_radix(naming.keyboard.as_ref()?.text(), 16).ok()?;
        model.recipe().with(*numbers, part, value)
    }

    fn refuse_number(&mut self) -> Step {
        let Some(keyboard) = self.sheet.keyboard_mut() else { return Change::Stay.into() };
        let same = Text::<16>::of(keyboard.text());
        keyboard.offer(same.as_str());
        Change::Corrected.into()
    }

    /// Finds out whether a remote can have the code that was typed.
    pub(crate) fn check_typed(&self, part: Part) -> Option<Work> {
        let Sheet::Making(Making { model, is_typed: true, .. }) = &self.sheet else { return None };
        Some(Work::Roll { model: *model, typed: Some(self.typed_number(part)?) })
    }

    /// It is on the card now, and Back goes to where the new remote began.
    pub(crate) fn was_made(&mut self, failure: Option<ProblemCode>) -> Step {
        let again = Screen::Saving(About::New);
        match failure {
            // The card is another one by now.
            Some(ProblemCode::Unsupported) => {
                return self.fail_instead(Problem::no_key().again(again));
            }
            Some(code) => return self.fail_instead(Problem::file(words::NOT_SAVED, code).again(again)),
            None => {}
        }
        let Some((model, _)) = self.making() else { return self.leave() };
        self.path = Line::from_format(format_args!("{FOLDER}/{}{ENDING}", self.chosen_name()));
        self.opened_of = None;
        self.way.pop_to(|screen| screen == Screen::Makers);
        self.way.replace(if model.recipe().is_rolling() { Screen::Made(model) } else { Screen::Gate });
        Change::Opened.into()
    }

    pub(crate) fn title_of_new(&self) -> Line {
        match &self.sheet {
            Sheet::Making(making) => making.title.clone(),
            _ => Line::default(),
        }
    }

    pub(crate) fn show_make(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let choose = Action::press(sight.say(CHOOSE));
        match self.screen() {
            Screen::Makers => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let Some(brand) = Brand::ALL.get(at) else { return };
                    let row = Row::new(Name(brand.name()), choose);
                    show(if brand.models().len() > 1 { row.detail(Detail::More) } else { row });
                };
                let list = List { count: self.make_rows(), selected: self.row(), row: &row, empty: None };
                to.view("new.brand", &View::new(sight.say(NEW_REMOTE), Content::List(list)));
            }
            Screen::Kinds(brand) => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match brand.models().nth(at) {
                    Some(model) => show(Row::new(Name(kind(model).as_str()), choose)),
                    None => show(Row::of(Action::press(sight.say(NOT_SURE))).detail(Detail::More)),
                };
                let list = List { count: self.make_rows(), selected: self.row(), row: &row, empty: None };
                to.view("new.kind", &View::new(Name(brand.name()), Content::List(list)));
            }
            Screen::NoKeys => {
                let title = self.title_of_new();
                let message = Message {
                    picture: Picture::Icon(Icon::Info),
                    heading: sight.say(CANNOT_MAKE),
                    body: sight.say(NO_KEY_OF_MAKER),
                    progress: None,
                };
                let action = Some(Action::press(sight.say(OTHER_MAKER)));
                to.view("new.no-keys", &View { action, ..View::new(Name(title.as_str()), Content::Message(message)) });
            }
            Screen::Numbers => {
                let title = self.title_of_new();
                let numbers = self.making().and_then(|(_, numbers)| numbers).unwrap_or_default();
                let change = Action::press(sight.say(common::CHANGE));
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.parts().get(at) {
                    Some((part, count)) => {
                        let number = digits(part.of(&numbers), *count);
                        show(Row::new(sight.say(part.words()), change).detail(Detail::Text(number.as_str().into())));
                    }
                    None => show(Row::of(Action::press(sight.say(NAME_IT)))),
                };
                let list = List { count: self.make_rows(), selected: self.row(), row: &row, empty: None };
                to.view("new.numbers", &View::new(Name(title.as_str()), Content::Menu(list)));
            }
            Screen::TypeNumber(part) => self.show_typing("new.number", part.words(), to, sight),
            Screen::Made(model) => {
                let thing = Line::from_format(format_args!("{}, {}", self.title().as_str(), short(model).as_str()));
                let actions = [TEACH_IT, USE_IT].map(|words| Action::press(sight.say(words)));
                let (thing, selected) = (Name(thing.as_str()), self.row());
                let found = Choices { icon: Icon::Gate, thing, actions: &actions, selected };
                to.view("new.saved", &View::new(sight.say(words::SAVED), Content::Found(found)));
            }
            _ => {}
        }
    }
}
