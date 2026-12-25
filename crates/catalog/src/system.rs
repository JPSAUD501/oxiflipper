// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Touch;
use oxiflipper_protocol::oxi::{JobFound, ProblemCode, Request};
use oxiflipper_ui::{App, Card, Change, Nature, Settings, Shown, Step, To, Told};

use crate::{CARDS, Found, Here, Home, Options, Work};

/// How many areas are open at once, over the first screen.
const OPEN: usize = 2;
/// The most memory that one area may have, in bytes. All of them take the room of the largest, for each one that is open.
const LARGEST: usize = 4096;
const _: () = assert!(size_of::<Here>() <= LARGEST, "this area keeps more than there is room for");

/// The areas of the device, and where the person is in them.
///
/// An area that opens comes over the one before, which is still there on the way back. When there are too many, the
/// person goes from there to the first screen.
pub struct System {
    first: Here,
    /// The last one is on.
    over: [Option<Here>; OPEN],
    /// Whoever keeps the settings reads them here, and fills them before the shell gets this.
    pub options: Options,
}

impl Default for System {
    fn default() -> Self {
        Self { first: Self::START, over: [const { None }; OPEN], options: Options::default() }
    }
}

impl System {
    const START: Here = Here::Home(Home::START);

    /// What there is on this device, for a list of it. One that is not begun has no name.
    pub fn cards() -> impl Iterator<Item = &'static Card> {
        CARDS.iter().copied().filter(|card| !card.name.is_empty())
    }

    /// Gives each screen of each area with made-up things in it, and with a word for what is special about it. The
    /// pictures of the documentation come from here, and so do the checks that go over all screens.
    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        Here::scenes(&mut |words, here| {
            let mut system = Self::default();
            system.push(here);
            give(words, system);
        });
    }

    fn top(&self) -> &Here {
        self.over.iter().rev().flatten().next().unwrap_or(&self.first)
    }

    fn top_mut(&mut self) -> &mut Here {
        self.over.iter_mut().rev().flatten().next().unwrap_or(&mut self.first)
    }

    fn push(&mut self, here: Here) {
        match self.over.iter_mut().find(|place| place.is_none()) {
            Some(free) => *free = Some(here),
            None => {
                self.over.rotate_left(1);
                self.over[OPEN - 1] = Some(here);
            }
        }
    }

    /// `name` is an area or one of its entries, "infrared.learn", or empty for whoever opens the file.
    fn go(&mut self, name: &str, file: Option<&str>, settings: &mut Settings, now: u32) -> Option<Change> {
        let (area, entry) = name.split_once('.').unwrap_or((name, ""));
        let card = Self::cards().find(|card| {
            (area.is_empty() && file.is_some() || card.name == area) && file.is_none_or(|path| card.opens(path))
        })?;
        let to = match (file, entry) {
            (Some(path), _) => To::File(path),
            (None, "") => To::Start,
            (None, entry) => To::Entry(entry),
        };
        let here = Here::open(card.name, to, &mut self.options, settings, now)?;
        self.push(here);
        Some(Change::Opened)
    }

    fn follow(&mut self, step: Step, settings: &mut Settings, now: u32) -> Change {
        match step {
            Step::Here(change) => change,
            Step::Leave => self.leave(),
            Step::Go(route) => self.go(route.name(), route.path(), settings, now).unwrap_or(Change::Stay),
        }
    }

    fn leave(&mut self) -> Change {
        match self.over.iter_mut().rev().find(|place| place.is_some()) {
            Some(place) => *place = None,
            // There is nowhere to go from the first screen.
            None => return Change::Stay,
        }
        Change::Returned
    }

    /// For what comes by itself, which never opens another area over what the person sees.
    fn follow_here(&mut self, step: Step) -> Change {
        match step {
            Step::Here(change) => change,
            Step::Leave => self.leave(),
            Step::Go(_) => Change::Stay,
        }
    }
}

impl App for System {
    type Work = Work;
    type Found = Found;

    fn nature(&self) -> Nature {
        self.top().nature()
    }

    fn show(&self, to: &mut Shown<'_>, settings: &Settings) {
        self.top().show(to, &self.options, settings);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, settings: &mut Settings, now: u32) -> Change {
        // The one that is on, and the settings of all: two parts of the same thing.
        let Self { first, over, options } = self;
        let top = over.iter_mut().rev().flatten().next().unwrap_or(first);
        let step = top.touch(touch, is_ok, options, settings, now);
        self.follow(step, settings, now)
    }

    fn end(&mut self) -> Change {
        let step = self.top_mut().end();
        self.follow_here(step)
    }

    fn stop(&mut self) -> Change {
        let step = self.top_mut().stop();
        self.follow_here(step)
    }

    fn home(&mut self) {
        (self.first, self.over) = (Self::START, [const { None }; OPEN]);
    }

    fn work(&self) -> Option<Work> {
        self.top().work()
    }

    fn heard(&mut self, work: &Work, told: Told<Found>) -> Change {
        let step = self.top_mut().heard(work, told);
        self.follow_here(step)
    }

    fn ask(&mut self, request: &Request<'_>, settings: &mut Settings, now: u32) -> Result<Change, ProblemCode> {
        let operation = request.operation().ok_or(ProblemCode::Unsupported)?;
        let target = request.target();
        let mut cards = Self::cards().filter(|card| card.operations.contains(&operation)).peekable();
        cards.peek().ok_or(ProblemCode::Unsupported)?;
        // Two areas may do the same, each with its own files.
        let card = cards.find(|card| target.is_empty() || card.opens(target)).ok_or(ProblemCode::Invalid)?;
        let here = Here::ask(card.name, request, &mut self.options, settings, now)?;
        self.push(here);
        Ok(Change::Opened)
    }

    fn open(
        &mut self,
        name: &str,
        file: Option<&str>,
        settings: &mut Settings,
        now: u32,
    ) -> Result<Change, ProblemCode> {
        self.go(name, file, settings, now).ok_or(ProblemCode::NotFound)
    }

    fn found(&self) -> JobFound<'_> {
        self.top().found()
    }
}

/// The type of a line, or nothing to show where it is only begun.
macro_rules! line {
    ($Name:ident = $path:path) => {
        type $Name = $path;
    };
    ($Name:ident = $path:path, begun) => {
        #[cfg(feature = "begun")]
        type $Name = $path;
        #[cfg(not(feature = "begun"))]
        type $Name = ::oxiflipper_ui::Planned;
        // It still has to compile, and nothing of it gets into the firmware.
        #[cfg(not(feature = "begun"))]
        const _: usize = size_of::<$path>();
    };
}
pub(crate) use line;

/// Makes one of each thing from all areas, so that the rest of the device does not know them apart.
macro_rules! areas {
    ($($field:ident: $Name:ident = $path:path $(, $begun:ident)?;)*) => {
        $($crate::system::line! { $Name = $path $(, $begun)? })*

        static CARDS: &[&::oxiflipper_ui::Card] = &[$(&<$Name as ::oxiflipper_ui::Area>::CARD),*];

        // The name of an area is said in one place, and the line has the same.
        $(const _: () = assert!(
            $crate::system::is_name(<$Name as ::oxiflipper_ui::Area>::CARD.name, stringify!($field)),
            concat!("the card of ", stringify!($field), " has another name"),
        );)*

        /// What one of the areas wants done.
        #[derive(Clone, PartialEq)]
        #[allow(clippy::large_enum_variant, reason = "there is no heap to put the largest one in")]
        pub enum Work {
            $($Name(<$Name as ::oxiflipper_ui::Area>::Work),)*
        }

        impl ::oxiflipper_ui::Work for Work {
            fn effect(&self) -> ::oxiflipper_protocol::oxi::Effect {
                match self {
                    $(Self::$Name(work) => ::oxiflipper_ui::Work::effect(work),)*
                }
            }
        }

        /// What the work of one of the areas found.
        #[allow(clippy::large_enum_variant, reason = "there is no heap to put the largest one in")]
        pub enum Found {
            $($Name(<$Name as ::oxiflipper_ui::Area>::Found),)*
        }

        /// The settings of all areas.
        #[derive(Default)]
        pub struct Options {
            $(pub $field: <$Name as ::oxiflipper_ui::Area>::Options,)*
        }

        impl Options {
            /// Gives each one: the area, the key and what it is now.
            pub fn each(&self, give: &mut dyn FnMut(&'static str, &'static str, &'static str)) {
                $(::oxiflipper_ui::Options::each(&self.$field, &mut |key, now| give(stringify!($field), key, now));)*
            }

            /// Changes one by its name, "infrared.kind", and says whether there is such a one and such a choice.
            pub fn set(&mut self, name: &str, to: &str) -> bool {
                match name.split_once('.') {
                    $(Some((stringify!($field), key)) => ::oxiflipper_ui::Options::set(&mut self.$field, key, to),)*
                    _ => false,
                }
            }
        }

        /// One of the areas, as the person left it.
        #[allow(clippy::large_enum_variant, reason = "there is no heap to put the largest one in")]
        enum Here {
            $($Name($Name),)*
        }

        impl Here {
            fn open(
                name: &str,
                to: ::oxiflipper_ui::To<'_>,
                options: &mut Options,
                settings: &mut ::oxiflipper_ui::Settings,
                now: u32,
            ) -> Option<Self> {
                match name {
                    $(stringify!($field) => {
                        let around = &mut ::oxiflipper_ui::Around::new(&mut options.$field, settings, now, CARDS);
                        <$Name as ::oxiflipper_ui::Area>::open(to, around).map(Self::$Name)
                    })*
                    _ => None,
                }
            }

            fn ask(
                name: &str,
                request: &::oxiflipper_protocol::oxi::Request<'_>,
                options: &mut Options,
                settings: &mut ::oxiflipper_ui::Settings,
                now: u32,
            ) -> Result<Self, ::oxiflipper_protocol::oxi::ProblemCode> {
                match name {
                    $(stringify!($field) => {
                        let around = &mut ::oxiflipper_ui::Around::new(&mut options.$field, settings, now, CARDS);
                        <$Name as ::oxiflipper_ui::Area>::ask(request, around).map(Self::$Name)
                    })*
                    _ => Err(::oxiflipper_protocol::oxi::ProblemCode::Unsupported),
                }
            }

            fn show(
                &self,
                to: &mut ::oxiflipper_ui::Shown<'_>,
                options: &Options,
                settings: &::oxiflipper_ui::Settings,
            ) {
                match self {
                    $(Self::$Name(area) => {
                        let sight = ::oxiflipper_ui::Sight::new(&options.$field, settings, CARDS);
                        ::oxiflipper_ui::Area::show(area, &mut to.of(stringify!($field)), &sight);
                    })*
                }
            }

            fn touch(
                &mut self,
                touch: ::oxiflipper_design::Touch,
                is_ok: bool,
                options: &mut Options,
                settings: &mut ::oxiflipper_ui::Settings,
                now: u32,
            ) -> ::oxiflipper_ui::Step {
                match self {
                    $(Self::$Name(area) => {
                        let around = &mut ::oxiflipper_ui::Around::new(&mut options.$field, settings, now, CARDS);
                        ::oxiflipper_ui::Area::touch(area, touch, is_ok, around)
                    })*
                }
            }

            fn nature(&self) -> ::oxiflipper_ui::Nature {
                match self {
                    $(Self::$Name(area) => ::oxiflipper_ui::Area::nature(area),)*
                }
            }

            fn end(&mut self) -> ::oxiflipper_ui::Step {
                match self {
                    $(Self::$Name(area) => ::oxiflipper_ui::Area::end(area),)*
                }
            }

            fn stop(&mut self) -> ::oxiflipper_ui::Step {
                match self {
                    $(Self::$Name(area) => ::oxiflipper_ui::Area::stop(area),)*
                }
            }

            fn work(&self) -> Option<Work> {
                match self {
                    $(Self::$Name(area) => ::oxiflipper_ui::Area::work(area).map(Work::$Name),)*
                }
            }

            /// What comes of a work goes to the area that asked for it, and to no other.
            fn heard(&mut self, work: &Work, told: ::oxiflipper_ui::Told<Found>) -> ::oxiflipper_ui::Step {
                match (self, work) {
                    $((Self::$Name(area), Work::$Name(work)) => {
                        let told = told.of(|found| match found {
                            Found::$Name(found) => Some(found),
                            _ => None,
                        });
                        let stay = ::oxiflipper_ui::Change::Stay.into();
                        told.map_or(stay, |told| ::oxiflipper_ui::Area::heard(area, work, told))
                    })*
                    _ => ::oxiflipper_ui::Change::Stay.into(),
                }
            }

            fn found(&self) -> ::oxiflipper_protocol::oxi::JobFound<'_> {
                match self {
                    $(Self::$Name(area) => ::oxiflipper_ui::Area::found(area),)*
                }
            }

            fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
                $(<$Name as ::oxiflipper_ui::Area>::scenes(&mut |words, area| give(words, Self::$Name(area)));)*
            }
        }
    };
}
pub(crate) use areas;

/// Whether an area has the name of its line. One that is not begun has none.
pub(crate) const fn is_name(name: &str, line: &str) -> bool {
    let (name, line) = (name.as_bytes(), line.as_bytes());
    let mut at = 0;
    while at < name.len() {
        if at >= line.len() || name[at] != line[at] {
            return false;
        }
        at += 1;
    }
    name.is_empty() || name.len() == line.len()
}
