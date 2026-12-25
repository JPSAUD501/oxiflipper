// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Touch;
use oxiflipper_protocol::oxi::{JobFound, ProblemCode, Request};
use oxiflipper_ui::{App, Area, Card, Change, Nature, Place, Returned, Route, Settings, Shown, Step, To, Told};

use crate::{CARDS, First, Found, Here, Home, Options, Work};

/// How many areas are open at once, over the first screen.
pub const OPEN: usize = 3;
const _: () = assert!(OPEN < Place::MOST, "the shell does not know whose each of them is");
/// The most memory that one area may have, in bytes. All of them take the room of the largest, for each one that is open.
pub(crate) const LARGEST: usize = 4096;
/// The same for what the works of an area keep: the timings of a long signal, or the dump of a card of 4 KB, with what
/// says which parts of it are known.
pub(crate) const LARGEST_HELD: usize = 5 * 1024;

/// The areas of the device, and where the person is in them.
///
/// An area that opens comes over the one before, which is still there on the way back. None of them is ever thrown away
/// for another one: when there is no room, the new one does not open, and whoever wanted it hears so.
pub struct System {
    first: First,
    /// The last one is on. Each has the number of its opening.
    over: [Option<(u32, Here)>; OPEN],
    /// How many have opened so far.
    openings: u32,
    /// A program opened the last one, and nobody did anything on it since. The next one that a program opens takes its
    /// place, unless something would be lost with it.
    is_asked: bool,
    /// Whoever keeps the settings reads them here, and fills them before the shell gets this.
    pub options: Options,
}

impl Default for System {
    fn default() -> Self {
        Self {
            first: First::Home(Home::START),
            over: [const { None }; OPEN],
            openings: 0,
            is_asked: false,
            options: Options::default(),
        }
    }
}

/// One of the areas, as the shell uses it. The first one and those over it are two types, because the first is there all
/// the time and is small.
pub(crate) trait Screens {
    fn nature(&self) -> Nature;
    fn show(&self, to: &mut Shown<'_>, options: &Options, settings: &Settings);
    fn touch(&mut self, touch: Touch, is_ok: bool, options: &mut Options, settings: &mut Settings, now: u32) -> Step;
    fn end(&mut self) -> Step;
    fn stop(&mut self) -> Step;
    fn returned(&mut self, with: Returned<'_>) -> Step;
    fn work(&self) -> Option<Work>;
    fn begins(&mut self, work: &Work);
    fn heard(&mut self, work: &Work, told: Told<Found>) -> Step;
    fn is_unsaved(&self) -> bool;
    fn found(&self) -> JobFound<'_>;
}

impl System {
    /// What there is on this device, for a list of it. One that is not begun has no name.
    pub fn cards() -> impl Iterator<Item = &'static Card> {
        CARDS.iter().copied().filter(|card| !card.name.is_empty())
    }

    /// Gives each screen of each area with made-up things in it, and with a word for what is special about it. The
    /// pictures of the documentation come from here, and so do the checks that go over all screens.
    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        First::scenes(&mut |words, first| give(words, Self { first, ..Self::default() }));
        Here::scenes(&mut |words, here| {
            let mut system = Self::default();
            system.put(0, here, false);
            give(words, system);
        });
    }

    /// How many are open over the first screen.
    fn depth(&self) -> usize {
        self.over.iter().flatten().count()
    }

    fn top(&self) -> &dyn Screens {
        match self.over.iter().rev().flatten().next() {
            Some((_, here)) => here,
            None => &self.first,
        }
    }

    /// The one that is on, and the settings of all: two parts of the same thing.
    fn top_mut(&mut self) -> (&mut dyn Screens, &mut Options) {
        let top: &mut dyn Screens = match self.over.iter_mut().rev().flatten().next() {
            Some((_, here)) => here,
            None => &mut self.first,
        };
        (top, &mut self.options)
    }

    /// Where the next one that opens goes. One that a program asks for takes the place of the last one that it asked for.
    fn free(&self, is_asking: bool) -> Result<usize, ProblemCode> {
        let at = self.depth() - usize::from(is_asking && self.is_asked && !self.top().is_unsaved());
        // To go back makes room.
        if at < OPEN { Ok(at) } else { Err(ProblemCode::TooManyOpen) }
    }

    /// `at` is from [`System::free`], asked before the area is made, so that nothing changes when there is no room.
    fn put(&mut self, at: usize, here: Here, is_asking: bool) -> Change {
        // 0 is for no area.
        self.openings = self.openings.wrapping_add(1).max(1);
        self.over[at] = Some((self.openings, here));
        self.is_asked = is_asking;
        Change::Opened
    }

    /// `name` is an area or one of its entries, "infrared.learn", or empty for whoever opens this.
    fn go(
        &mut self,
        name: &str,
        to: Option<To<'_>>,
        is_asking: bool,
        settings: &mut Settings,
        now: u32,
    ) -> Result<Change, ProblemCode> {
        let (area, entry) = name.split_once('.').unwrap_or((name, ""));
        let to = to.unwrap_or(if entry.is_empty() { To::Start } else { To::Entry(entry) });
        if area == Home::CARD.name {
            // The first screen is there already, under what is open. So to go there closes all of that, as "Go home" does.
            // The person sees what they throw away with that, and whoever says a name does not.
            if self.over.iter().flatten().any(|(_, here)| here.is_unsaved()) {
                return Err(ProblemCode::Busy);
            }
            let first = First::open(area, to, &mut self.options, settings, now).ok_or(ProblemCode::NotFound)?;
            self.home();
            self.first = first;
            return Ok(Change::Opened);
        }
        let at = self.free(is_asking)?;
        let cards = Self::cards().filter(|card| match to {
            To::File(path) => card.opens(path) && (area.is_empty() || card.name == area),
            // Only one has an answer.
            To::Pick(_) => true,
            To::Start | To::Entry(_) => card.name == area,
        });
        let here = { cards }.find_map(|card| Here::open(card.name, to, &mut self.options, settings, now));
        Ok(self.put(at, here.ok_or(ProblemCode::NotFound)?, is_asking))
    }

    fn follow(&mut self, step: Step, settings: &mut Settings, now: u32) -> Change {
        let Step::Go(route) = step else { return self.follow_here(step) };
        let opened = match &route {
            Route::Area(name) => self.go(name, None, false, settings, now),
            Route::File(path) => self.go("", Some(To::File(path.as_str())), false, settings, now),
            Route::Pick(pick) => self.go("", Some(To::Pick(pick)), false, settings, now),
        };
        opened.unwrap_or_else(|code| {
            let step = self.top_mut().0.returned(Returned::NotOpened(code));
            self.follow_here(step)
        })
    }

    /// For what comes by itself, which never opens another area over what the person sees.
    fn follow_here(&mut self, step: Step) -> Change {
        match step {
            Step::Here(change) => change,
            Step::Leave => self.leave(Returned::Left),
            Step::Give(path) => self.leave(Returned::Picked(path.as_str())),
            Step::Go(_) => {
                debug_assert!(false, "it goes to another area, and no key said so");
                Change::Stay
            }
        }
    }

    fn leave(&mut self, with: Returned<'_>) -> Change {
        // There is nowhere to go from the first screen.
        let Some(last) = self.over.iter_mut().rev().find(|place| place.is_some()) else { return Change::Stay };
        (*last, self.is_asked) = (None, false);
        let step = self.top_mut().0.returned(with);
        self.follow_here(step)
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
        self.is_asked = false;
        let (top, options) = self.top_mut();
        let step = top.touch(touch, is_ok, options, settings, now);
        self.follow(step, settings, now)
    }

    fn end(&mut self) -> Change {
        let step = self.top_mut().0.end();
        self.follow_here(step)
    }

    fn stop(&mut self) -> Change {
        let step = self.top_mut().0.stop();
        self.follow_here(step)
    }

    fn home(&mut self) {
        self.first = First::Home(Home::START);
        self.over = [const { None }; OPEN];
        self.is_asked = false;
    }

    fn work(&self) -> Option<Work> {
        self.top().work()
    }

    fn place(&self) -> Place {
        let last = self.over.iter().flatten().enumerate().last();
        // The first screen is only on when nothing is open over it, so it has the room of what would be there.
        last.map_or(Place::default(), |(at, (opening, _))| Place { at, opening: *opening })
    }

    fn begins(&mut self, work: &Work) {
        self.top_mut().0.begins(work);
    }

    fn heard(&mut self, work: &Work, told: Told<Found>) -> Change {
        let step = self.top_mut().0.heard(work, told);
        self.follow_here(step)
    }

    fn ask(&mut self, request: &Request<'_>, settings: &mut Settings, now: u32) -> Result<Change, ProblemCode> {
        let operation = request.operation().ok_or(ProblemCode::Unsupported)?;
        let target = request.target();
        let mut cards = Self::cards().filter(|card| card.operations.contains(&operation)).peekable();
        cards.peek().ok_or(ProblemCode::Unsupported)?;
        // Two areas may do the same, each with its own files.
        let card = cards.find(|card| target.is_empty() || card.opens(target)).ok_or(ProblemCode::Invalid)?;
        let at = self.free(true)?;
        let here = Here::ask(card.name, request, &mut self.options, settings, now)?;
        Ok(self.put(at, here, true))
    }

    fn open(
        &mut self,
        name: &str,
        file: Option<&str>,
        settings: &mut Settings,
        now: u32,
    ) -> Result<Change, ProblemCode> {
        self.go(name, file.map(To::File), true, settings, now)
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
    (
        first $first:ident: $First:ident = $from:path $(, $is_begun:ident)?;
        $($field:ident: $Name:ident = $path:path $(, $begun:ident)?;)*
    ) => {
        $crate::system::line! { $First = $from $(, $is_begun)? }
        $($crate::system::line! { $Name = $path $(, $begun)? })*

        $crate::system::all! { $first: $First; $($field: $Name;)* }
        $crate::system::screens! {
            /// The first screen of the device, which is always open.
            First { $first: $First; }
        }
        $crate::system::screens! {
            /// One of the other areas, as the person left it.
            Here { $($field: $Name;)* }
        }
        const _: () = assert!(size_of::<Here>() <= $crate::system::LARGEST, "an area keeps more than there is room for");
    };
}
pub(crate) use areas;

/// What there is one of for each area, whether it is open or not.
macro_rules! all {
    ($($field:ident: $Name:ident;)*) => {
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

            fn name(&self) -> &'static str {
                match self {
                    $(Self::$Name(work) => ::oxiflipper_ui::Work::name(work),)*
                }
            }
        }

        /// What the work of one of the areas found.
        #[allow(clippy::large_enum_variant, reason = "there is no heap to put the largest one in")]
        pub enum Found {
            $($Name(<$Name as ::oxiflipper_ui::Area>::Found),)*
        }

        /// What the works of one of the areas keep.
        #[derive(Default)]
        #[allow(clippy::large_enum_variant, reason = "there is no heap to put the largest one in")]
        pub enum Held {
            #[default]
            Nothing,
            $($Name(<$Name as ::oxiflipper_ui::Area>::Held),)*
        }

        const _: () = assert!(
            size_of::<Held>() <= $crate::system::LARGEST_HELD,
            "the works of an area keep more than there is room for",
        );

        impl Held {
            $(pub fn $field(&mut self) -> &mut <$Name as ::oxiflipper_ui::Area>::Held {
                if !matches!(self, Self::$Name(_)) {
                    *self = Self::$Name(::core::default::Default::default());
                }
                let Self::$Name(held) = self else { unreachable!("it was just put there") };
                held
            })*
        }

        /// The settings of all areas.
        #[derive(Default)]
        pub struct Options {
            $(pub $field: <$Name as ::oxiflipper_ui::Area>::Options,)*
        }

        impl Options {
            /// Gives each one: the area, the setting and what it is now.
            pub fn each(&self, give: &mut dyn FnMut(&'static str, &::oxiflipper_ui::options::Setting, &str)) {
                $(::oxiflipper_ui::Options::each(&self.$field, &mut |setting, now| {
                    give(stringify!($field), setting, now);
                });)*
            }

            /// The same as [`Options::set`](::oxiflipper_ui::Options::set), with the name of the area: "infrared.kind".
            pub fn set(
                &mut self,
                name: &str,
                to: Option<&str>,
                by: ::oxiflipper_ui::By,
            ) -> Result<(), ::oxiflipper_ui::options::Unset> {
                match name.split_once('.') {
                    $(Some((stringify!($field), key)) => ::oxiflipper_ui::Options::set(&mut self.$field, key, to, by),)*
                    _ => Err(::oxiflipper_ui::options::Unset::NotFound),
                }
            }
        }
    };
}
pub(crate) use all;

/// A type for some of the areas, one of which is there.
macro_rules! screens {
    ($(#[$about:meta])* $Some:ident { $($field:ident: $Name:ident;)* }) => {
        $(#[$about])*
        #[allow(clippy::large_enum_variant, reason = "there is no heap to put the largest one in")]
        enum $Some {
            $($Name($Name),)*
        }

        #[allow(unreachable_patterns, dead_code, reason = "there is only one kind of first screen, and no program asks it")]
        impl $Some {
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

            fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
                $(<$Name as ::oxiflipper_ui::Area>::scenes(&mut |words, area| give(words, Self::$Name(area)));)*
            }
        }

        #[allow(unreachable_patterns, reason = "there is only one kind of first screen")]
        impl $crate::system::Screens for $Some {
            fn nature(&self) -> ::oxiflipper_ui::Nature {
                match self {
                    $(Self::$Name(area) => ::oxiflipper_ui::Area::nature(area),)*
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

            fn returned(&mut self, with: ::oxiflipper_ui::Returned<'_>) -> ::oxiflipper_ui::Step {
                match self {
                    $(Self::$Name(area) => ::oxiflipper_ui::Area::returned(area, with),)*
                }
            }

            fn work(&self) -> Option<Work> {
                match self {
                    $(Self::$Name(area) => ::oxiflipper_ui::Area::work(area).map(Work::$Name),)*
                }
            }

            fn begins(&mut self, work: &Work) {
                match (self, work) {
                    $((Self::$Name(area), Work::$Name(work)) => ::oxiflipper_ui::Area::begins(area, work),)*
                    _ => {}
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

            fn is_unsaved(&self) -> bool {
                match self {
                    $(Self::$Name(area) => ::oxiflipper_ui::Area::is_unsaved(area),)*
                }
            }

            fn found(&self) -> ::oxiflipper_protocol::oxi::JobFound<'_> {
                match self {
                    $(Self::$Name(area) => ::oxiflipper_ui::Area::found(area),)*
                }
            }
        }
    };
}
pub(crate) use screens;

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
