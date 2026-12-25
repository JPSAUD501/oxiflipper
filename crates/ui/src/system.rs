// SPDX-License-Identifier: GPL-3.0-only

//! The areas that are open, one over the other, and the way between them. Which areas there are is in a registry, which
//! [`areas!`](crate::areas) makes from one line for each.

use oxiflipper_design::Touch;
use oxiflipper_protocol::oxi::{Effect, JobFound, Operation, ProblemCode, Reply, Request};

use crate::{
    app::{App, Change, Device, Nature},
    area::{Answer, Around, At, Card, Returned, Route, Spot, Step, To},
    favorites::Favorites,
    guests::Guest,
    options::Groups,
    settings::Settings,
    shown::Shown,
    work::{Place, Told, Work},
};

/// How many areas have room at once, over the first screen.
pub const OPEN: usize = 3;
/// How many more can be under them, of which only a [`Spot`] is left.
const FOLDED: usize = 2;
/// The most memory that one area may have, in bytes. All of them take the room of the largest, for each one that is open.
pub const LARGEST_AREA: usize = 4096;
/// The same for what the works of an area keep: the timings of a long signal, or the dump of a card of 4 KB, with what
/// says which parts of it are known.
pub const LARGEST_HELD: usize = 5 * 1024;

/// One of each thing, made from all areas.
pub trait Registry: Sized + 'static {
    /// The first screen of the device, which is always open. It is a type of its own because it is small.
    type First: Screens<Self>;
    /// One of the other areas, as the person left it.
    type Here: Screens<Self>;
    type Work: Work;
    type Found;
    /// The settings of all areas.
    type Options: Groups + Default;
    const CARDS: &'static [&'static Card];

    fn first() -> Self::First;
}

/// One of the areas, as the system uses it.
pub trait Screens<R: Registry> {
    fn open(name: &str, to: To<'_>, with: &mut With<'_, '_, R>) -> Option<Self>
    where
        Self: Sized;
    fn ask(name: &str, request: &Request<'_>, with: &mut With<'_, '_, R>) -> Result<Self, ProblemCode>
    where
        Self: Sized;
    fn scenes(give: &mut dyn FnMut(&'static str, Self))
    where
        Self: Sized;
    fn nature(&self) -> Nature;
    fn show(&self, to: &mut Shown<'_>, options: &R::Options, settings: &Settings, favorites: &Favorites);
    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_, '_, R>) -> Step;
    fn end(&mut self, with: &mut With<'_, '_, R>) -> Step;
    fn stop(&mut self, with: &mut With<'_, '_, R>) -> Step;
    fn returned(&mut self, returned: Returned<'_>, with: &mut With<'_, '_, R>) -> Step;
    fn fold(&self) -> Option<Spot>;
    fn work(&self) -> Option<R::Work>;
    fn begins(&mut self, work: &R::Work);
    fn heard(&mut self, work: &R::Work, told: Told<R::Found>, with: &mut With<'_, '_, R>) -> Step;
    fn found(&self) -> JobFound<'_>;
    fn answer(&self, request: &Request<'_>, now: u32, give: &mut dyn FnMut(Reply<'_>)) -> bool;
}

/// What is at hand when something is done in an area.
pub struct With<'a, 'b, R: Registry> {
    pub options: &'a mut R::Options,
    pub device: &'a mut Device<'b>,
}

impl<'b, R: Registry> With<'_, 'b, R> {
    /// For one of them, which sees its own options and no others.
    pub fn around<O>(&mut self, options: impl FnOnce(&mut R::Options) -> &mut O) -> Around<'_, 'b, O> {
        Around::new(options(self.options), self.device, R::CARDS)
    }
}

/// One of those that are open, from the first screen up.
#[derive(Clone, Copy)]
enum Link {
    /// In this room.
    Open(usize),
    /// Only this spot is left of it.
    Folded(usize),
}

/// Where the next one that opens goes. It is worked out before the area is made, so that nothing changes when it does not
/// open.
#[allow(clippy::large_enum_variant, reason = "it is used at once, and there is no heap to put the spot in")]
enum Room {
    Free(usize),
    /// In the place of the last one, which a program opened.
    Last(usize),
    /// This link makes room, and begins again from there.
    Fold {
        link: usize,
        spot: Spot,
    },
}

/// Where the person is in the areas of the device.
///
/// An area that opens comes over the one before, which is still there on the way back. None of them is ever thrown away
/// for another one: see [`Area::fold`](crate::Area::fold).
pub struct System<R: Registry> {
    first: R::First,
    /// Each has the number of its opening.
    rooms: [Option<(u32, R::Here)>; OPEN],
    folded: [Option<Spot>; FOLDED],
    /// The last one is on, and always has a room.
    chain: [Option<Link>; OPEN + FOLDED],
    /// How many have opened so far.
    openings: u32,
    /// A program opened the last one, nobody did anything on it since, and it has nothing that would be lost. The next
    /// one that a program opens takes its place.
    is_asked: bool,
    pub options: R::Options,
}

impl<R: Registry> Default for System<R> {
    fn default() -> Self {
        Self {
            first: R::first(),
            rooms: [const { None }; OPEN],
            folded: [const { None }; FOLDED],
            chain: [None; OPEN + FOLDED],
            openings: 0,
            is_asked: false,
            options: R::Options::default(),
        }
    }
}

impl<R: Registry> System<R> {
    /// What there is on this device, for a list of it. One that is not begun has no name.
    pub fn cards() -> impl Iterator<Item = &'static Card> {
        R::CARDS.iter().copied().filter(|card| !card.name.is_empty())
    }

    /// What can come by itself, of all areas.
    pub fn guests() -> impl Iterator<Item = &'static dyn Guest> {
        Self::cards().flat_map(|card| card.guests).copied()
    }

    /// Gives each screen of each area with made-up things in it, and with a word for what is special about it. The
    /// pictures of the documentation come from here, and so do the checks that go over all screens.
    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        R::First::scenes(&mut |words, first| give(words, Self { first, ..Self::default() }));
        R::Here::scenes(&mut |words, here| {
            let mut system = Self::default();
            system.put(Room::Free(0), here, false);
            give(words, system);
        });
    }

    fn links(&self) -> impl DoubleEndedIterator<Item = Link> {
        self.chain.iter().flatten().copied()
    }

    fn top(&self) -> &dyn Screens<R> {
        match self.links().last() {
            Some(Link::Open(at)) if let Some((_, here)) = &self.rooms[at] => here,
            _ => &self.first,
        }
    }

    fn top_mut(&mut self) -> (&mut dyn Screens<R>, &mut R::Options) {
        let top: &mut dyn Screens<R> = match self.chain.iter().flatten().last() {
            Some(Link::Open(at)) if let Some((_, here)) = &mut self.rooms[*at] => here,
            _ => &mut self.first,
        };
        (top, &mut self.options)
    }

    fn room(&self, is_asking: bool) -> Result<Room, ProblemCode> {
        if let Some(Link::Open(at)) = self.links().last().filter(|_| is_asking && self.is_asked) {
            return Ok(Room::Last(at));
        }
        if let Some(at) = self.rooms.iter().position(Option::is_none) {
            return Ok(Room::Free(at));
        }
        // Whoever opens the next one waits there for what comes of it.
        let below = self.links().enumerate().take(self.links().count().saturating_sub(1));
        let folds = { below }.find_map(|(link, one)| match one {
            Link::Open(at) => {
                let spot = self.rooms[at].as_ref().and_then(|(_, here)| here.fold())?;
                Some(Room::Fold { link, spot })
            }
            Link::Folded(_) => None,
        });
        // A program does not take the way back from the person.
        folds.filter(|_| !is_asking || self.folded.iter().any(Option::is_none)).ok_or(ProblemCode::Busy)
    }

    /// `room` is from [`System::room`].
    fn put(&mut self, room: Room, here: R::Here, is_asking: bool) -> Change {
        let (at, is_over) = match room {
            Room::Free(at) => (at, true),
            Room::Last(at) => (at, false),
            Room::Fold { link, spot } => (self.fold(link, spot), true),
        };
        // 0 is for no area.
        self.openings = self.openings.wrapping_add(1).max(1);
        self.rooms[at] = Some((self.openings, here));
        if is_over && let Some(end) = self.chain.iter_mut().find(|link| link.is_none()) {
            *end = Some(Link::Open(at));
        }
        self.is_asked = is_asking;
        Change::Opened
    }

    /// Gives the room of this link. When there are too many, the way back gets shorter by its lowest one, which had
    /// nothing to lose either.
    fn fold(&mut self, link: usize, spot: Spot) -> usize {
        let Some(Link::Open(room)) = self.chain[link] else { return 0 };
        match self.folded.iter().position(Option::is_none) {
            Some(place) => {
                (self.folded[place], self.chain[link]) = (Some(spot), Some(Link::Folded(place)));
            }
            None => {
                let lowest = self.chain.iter().position(|link| matches!(link, Some(Link::Folded(_)))).unwrap_or(0);
                if let Some(Link::Folded(place)) = self.chain[lowest] {
                    (self.folded[place], self.chain[link]) = (Some(spot), Some(Link::Folded(place)));
                }
                self.chain[lowest..].rotate_left(1);
                self.chain[OPEN + FOLDED - 1] = None;
            }
        }
        room
    }

    /// `area` is empty for whoever opens this.
    fn open_in(
        &mut self,
        area: &str,
        to: To<'_>,
        is_asking: bool,
        device: &mut Device<'_>,
    ) -> Result<Change, ProblemCode> {
        if R::CARDS.first().is_some_and(|first| first.name == area) {
            // The first screen is there already, under what is open. So to go there closes all of that.
            if to == To::Screen(At::START) {
                return Ok(self.close(device));
            }
            let with = &mut With { options: &mut self.options, device };
            let first = R::First::open(area, to, with).ok_or(ProblemCode::NotFound)?;
            self.close(device);
            self.first = first;
            return Ok(Change::Opened);
        }
        let room = self.room(is_asking)?;
        let cards = Self::cards().filter(|card| match to {
            To::File(path) | To::Use(path) => card.opens(path) && (area.is_empty() || card.name == area),
            // Only one has an answer.
            To::Errand(_) => true,
            To::Screen(_) => card.name == area,
        });
        let with = &mut With { options: &mut self.options, device };
        let here = { cards }.find_map(|card| R::Here::open(card.name, to, with));
        Ok(self.put(room, here.ok_or(ProblemCode::NotFound)?, is_asking))
    }

    fn follow(&mut self, step: Step, device: &mut Device<'_>) -> Change {
        let Step::Go(route) = step else { return self.follow_here(step, device) };
        let opened = match &route {
            Route::Spot(Spot { screen, about, row }) => {
                let (area, entry) = parts(screen);
                self.open_in(area, To::Screen(At { entry, about: about.as_str(), row: *row }), false, device)
            }
            Route::File(path) => self.open_in("", To::File(path.as_str()), false, device),
            Route::Use(path) => self.open_in("", To::Use(path.as_str()), false, device),
            Route::Errand(errand) => self.open_in("", To::Errand(errand), false, device),
        };
        opened.unwrap_or_else(|code| {
            let (top, options) = self.top_mut();
            let step = top.returned(Returned::NotOpened(code), &mut With { options, device });
            self.follow_here(step, device)
        })
    }

    /// For what comes by itself, which never opens another area over what the person sees.
    fn follow_here(&mut self, step: Step, device: &mut Device<'_>) -> Change {
        match step {
            Step::Here(change) => change,
            Step::Leave => self.leave(None, device),
            Step::Give(answer) => self.leave(Some(answer), device),
            Step::Go(_) => {
                debug_assert!(false, "it goes to another area, and no key said so");
                Change::Stay
            }
        }
    }

    fn leave(&mut self, answer: Option<Answer>, device: &mut Device<'_>) -> Change {
        let mut with = answer.as_ref().map_or(Returned::Left, Returned::Answer);
        // There is nowhere to go from the first screen.
        let Some(last) = self.links().count().checked_sub(1) else { return Change::Stay };
        if let Some(Link::Open(at)) = self.chain[last].take() {
            self.rooms[at] = None;
        }
        self.is_asked = false;
        while let Some(link) = self.links().count().checked_sub(1)
            && let Some(Link::Folded(place)) = self.chain[link]
        {
            self.chain[link] = None;
            if self.unfold(place, device) {
                break;
            }
            // Whoever wanted the answer is not there any more.
            with = Returned::Left;
        }
        let (top, options) = self.top_mut();
        let step = top.returned(with, &mut With { options, device });
        self.follow_here(step, device)
    }

    /// Says whether it opened. The file that it was about may be gone.
    fn unfold(&mut self, place: usize, device: &mut Device<'_>) -> bool {
        let (Some(spot), Ok(room)) = (self.folded[place].take(), self.room(false)) else { return false };
        let (area, entry) = parts(spot.screen);
        let to = To::Screen(At { entry, about: spot.about.as_str(), row: spot.row });
        let here = R::Here::open(area, to, &mut With { options: &mut self.options, device });
        here.map(|here| self.put(room, here, false)).is_some()
    }

    /// Closes all that is over the first screen, which is as it was.
    fn close(&mut self, device: &mut Device<'_>) -> Change {
        self.rooms = [const { None }; OPEN];
        self.folded = [const { None }; FOLDED];
        self.chain = [None; OPEN + FOLDED];
        self.is_asked = false;
        match self.first.returned(Returned::Left, &mut With { options: &mut self.options, device }) {
            Step::Here(change) => change,
            _ => Change::Returned,
        }
    }
}

/// The area and the entry of "infrared.learn".
fn parts(screen: &str) -> (&str, &str) {
    screen.split_once('.').unwrap_or((screen, ""))
}

impl<R: Registry> App for System<R> {
    type Work = R::Work;
    type Found = R::Found;

    fn nature(&self) -> Nature {
        self.top().nature()
    }

    fn show(&self, to: &mut Shown<'_>, settings: &Settings, favorites: &Favorites) {
        self.top().show(to, &self.options, settings, favorites);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, device: &mut Device<'_>) -> Change {
        self.is_asked = false;
        let (top, options) = self.top_mut();
        let step = top.touch(touch, is_ok, &mut With { options, device });
        self.follow(step, device)
    }

    fn end(&mut self, device: &mut Device<'_>) -> Change {
        let (top, options) = self.top_mut();
        let step = top.end(&mut With { options, device });
        self.follow_here(step, device)
    }

    fn stop(&mut self, device: &mut Device<'_>) -> Change {
        let (top, options) = self.top_mut();
        let step = top.stop(&mut With { options, device });
        self.follow_here(step, device)
    }

    fn home(&mut self, device: &mut Device<'_>) {
        self.close(device);
    }

    fn work(&self) -> Option<R::Work> {
        self.top().work()
    }

    fn place(&self) -> Place {
        // The first screen is only on when nothing is open over it, so it has the room of what would be there.
        let Some(Link::Open(at)) = self.links().last() else { return Place::default() };
        self.rooms[at].as_ref().map_or(Place::default(), |(opening, _)| Place { at, opening: *opening })
    }

    fn begins(&mut self, work: &R::Work) {
        self.top_mut().0.begins(work);
    }

    fn heard(&mut self, work: &R::Work, told: Told<R::Found>, device: &mut Device<'_>) -> Change {
        // What was heard or read from a card does not come again when somebody asks for it, as a file does. The area
        // knows of what is still there, such as a chip on a wire.
        let may_be_lost = matches!(told, Told::Found(_)) && work.effect() > Effect::Reads;
        let (top, options) = self.top_mut();
        let step = top.heard(work, told, &mut With { options, device });
        let is_lost = may_be_lost && top.fold().is_none();
        self.is_asked &= !is_lost;
        self.follow_here(step, device)
    }

    fn ask(&mut self, request: &Request<'_>, device: &mut Device<'_>) -> Result<Change, ProblemCode> {
        let operation = request.operation().ok_or(ProblemCode::Unsupported)?;
        let target = request.target();
        let mut cards = Self::cards().filter(|card| card.operations.contains(&operation)).peekable();
        cards.peek().ok_or(ProblemCode::Unsupported)?;
        // Two areas may do the same, each with its own files.
        let card = cards.find(|card| target.is_empty() || card.opens(target)).ok_or(ProblemCode::Invalid)?;
        let room = self.room(true)?;
        let here = R::Here::ask(card.name, request, &mut With { options: &mut self.options, device })?;
        Ok(self.put(room, here, true))
    }

    fn open(&mut self, name: &str, file: Option<&str>, device: &mut Device<'_>) -> Result<Change, ProblemCode> {
        let (area, entry) = parts(name);
        let to = file.map_or(To::Screen(At::entry(entry)), To::File);
        self.open_in(area, to, true, device)
    }

    fn go(&mut self, Spot { screen, about, row }: &Spot, device: &mut Device<'_>) -> Result<Change, ProblemCode> {
        let (area, entry) = parts(screen);
        self.open_in(area, To::Screen(At { entry, about: about.as_str(), row: *row }), false, device)
    }

    fn has(&self, area: &str) -> bool {
        Self::cards().any(|card| card.name == area)
    }

    fn question(&self, operation: Operation) -> Option<&'static dyn Guest> {
        Self::guests().find(|guest| guest.operation() == Some(operation))
    }

    fn options(&self) -> &dyn Groups {
        &self.options
    }

    fn options_mut(&mut self) -> Option<&mut dyn Groups> {
        Some(&mut self.options)
    }

    fn found(&self) -> JobFound<'_> {
        self.top().found()
    }

    fn answer(&self, request: &Request<'_>, now: u32, give: &mut dyn FnMut(Reply<'_>)) -> bool {
        let open = { self.links() }.rev().filter_map(|link| match link {
            Link::Open(at) => self.rooms[at].as_ref(),
            Link::Folded(_) => None,
        });
        { open }.any(|(_, here)| here.answer(request, now, give)) || self.first.answer(request, now, give)
    }
}

/// Whether an area has the name of its line. One that is not begun has none.
#[doc(hidden)]
pub const fn is_name(name: &str, line: &str) -> bool {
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

/// The registry of the areas, one line for each: the first screen of the device, and then the others in the order of the
/// menu. It makes one of each thing from all of them, so that the rest of the device does not know them apart. A line
/// that says `begun` shows only where the feature of that name is on, which is never on the device.
///
/// It gives `System`, which the shell runs, and what goes with it: `Work`, `Found`, `Held` and `Options`.
#[macro_export]
macro_rules! areas {
    (
        first $first:ident: $First:ident = $from:path $(, $is_begun:ident)?;
        $($field:ident: $Name:ident = $path:path $(, $begun:ident)?;)*
    ) => {
        $crate::areas! { @line $First = $from $(, $is_begun)? }
        $($crate::areas! { @line $Name = $path $(, $begun)? })*

        $crate::areas! { @all $first: $First; $($field: $Name;)* }
        $crate::areas! {
            @screens
            /// The first screen of the device, which is always open.
            First { $first: $First; }
        }
        $crate::areas! {
            @screens
            /// One of the other areas, as the person left it.
            Here { $($field: $Name;)* }
        }
        const _: () = assert!(size_of::<Here>() <= $crate::LARGEST_AREA, "an area keeps more than there is room for");

        /// The areas of this device.
        pub enum Areas {}

        pub type System = $crate::System<Areas>;

        impl $crate::Registry for Areas {
            type First = First;
            type Here = Here;
            type Work = Work;
            type Found = Found;
            type Options = Options;
            const CARDS: &'static [&'static $crate::Card] = CARDS;

            fn first() -> First {
                First::$First(::core::default::Default::default())
            }
        }
    };

    // The type of a line, or nothing to show where it is only begun.
    (@line $Name:ident = $path:path) => {
        type $Name = $path;
    };
    (@line $Name:ident = $path:path, begun) => {
        #[cfg(feature = "begun")]
        type $Name = $path;
        #[cfg(not(feature = "begun"))]
        type $Name = $crate::Planned;
        // It still has to compile, and nothing of it gets into the firmware.
        #[cfg(not(feature = "begun"))]
        const _: usize = size_of::<$path>();
    };

    // What there is one of for each area, whether it is open or not.
    (@all $($field:ident: $Name:ident;)*) => {
        const CARDS: &[&$crate::Card] = &[$(&<$Name as $crate::Area>::CARD),*];

        // The name of an area is said in one place, and the line has the same.
        $(const _: () = assert!(
            $crate::is_name(<$Name as $crate::Area>::CARD.name, stringify!($field)),
            concat!("the card of ", stringify!($field), " has another name"),
        );)*

        /// What one of the areas wants done.
        #[derive(Clone, PartialEq)]
        #[allow(clippy::large_enum_variant, reason = "there is no heap to put the largest one in")]
        pub enum Work {
            $($Name(<$Name as $crate::Area>::Work),)*
        }

        impl $crate::Work for Work {
            fn effect(&self) -> $crate::oxi::Effect {
                match self {
                    $(Self::$Name(work) => $crate::Work::effect(work),)*
                }
            }

            fn name(&self) -> &'static str {
                match self {
                    $(Self::$Name(work) => $crate::Work::name(work),)*
                }
            }
        }

        /// What the work of one of the areas found.
        #[allow(clippy::large_enum_variant, reason = "there is no heap to put the largest one in")]
        pub enum Found {
            $($Name(<$Name as $crate::Area>::Found),)*
        }

        /// What the works of one of the areas keep.
        #[derive(Default)]
        #[allow(clippy::large_enum_variant, reason = "there is no heap to put the largest one in")]
        pub enum Held {
            #[default]
            Nothing,
            $($Name(<$Name as $crate::Area>::Held),)*
        }

        const _: () = assert!(
            size_of::<Held>() <= $crate::LARGEST_HELD,
            "the works of an area keep more than there is room for",
        );

        impl Held {
            $(pub fn $field(&mut self) -> &mut <$Name as $crate::Area>::Held {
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
            $(pub $field: <$Name as $crate::Area>::Options,)*
        }

        $crate::groups! { Options { $($field)* } }
    };

    // A type for some of the areas, one of which is there.
    (@screens $(#[$about:meta])* $Some:ident { $($field:ident: $Name:ident;)* }) => {
        $(#[$about])*
        #[allow(clippy::large_enum_variant, reason = "there is no heap to put the largest one in")]
        pub enum $Some {
            $($Name($Name),)*
        }

        #[allow(unreachable_patterns, reason = "there is only one kind of first screen")]
        impl $crate::Screens<Areas> for $Some {
            fn open(name: &str, to: $crate::To<'_>, with: &mut $crate::With<'_, '_, Areas>) -> Option<Self> {
                match name {
                    $(stringify!($field) => {
                        let around = &mut with.around(|options| &mut options.$field);
                        <$Name as $crate::Area>::open(to, around).map(Self::$Name)
                    })*
                    _ => None,
                }
            }

            fn ask(
                name: &str,
                request: &$crate::oxi::Request<'_>,
                with: &mut $crate::With<'_, '_, Areas>,
            ) -> Result<Self, $crate::oxi::ProblemCode> {
                match name {
                    $(stringify!($field) => {
                        let around = &mut with.around(|options| &mut options.$field);
                        <$Name as $crate::Area>::ask(request, around).map(Self::$Name)
                    })*
                    _ => Err($crate::oxi::ProblemCode::Unsupported),
                }
            }

            fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
                $(<$Name as $crate::Area>::scenes(&mut |words, area| give(words, Self::$Name(area)));)*
            }

            fn nature(&self) -> $crate::Nature {
                match self {
                    $(Self::$Name(area) => $crate::Area::nature(area),)*
                }
            }

            fn show(
                &self,
                to: &mut $crate::Shown<'_>,
                options: &Options,
                settings: &$crate::Settings,
                favorites: &$crate::Favorites,
            ) {
                match self {
                    $(Self::$Name(area) => {
                        let sight = $crate::Sight::new(&options.$field, settings, favorites, CARDS);
                        $crate::Area::show(area, &mut to.of(stringify!($field)), &sight);
                    })*
                }
            }

            fn touch(
                &mut self,
                touch: $crate::Touch,
                is_ok: bool,
                with: &mut $crate::With<'_, '_, Areas>,
            ) -> $crate::Step {
                match self {
                    $(Self::$Name(area) => {
                        let around = &mut with.around(|options| &mut options.$field);
                        $crate::Area::touch(area, touch, is_ok, around)
                    })*
                }
            }

            fn end(&mut self, with: &mut $crate::With<'_, '_, Areas>) -> $crate::Step {
                match self {
                    $(Self::$Name(area) => $crate::Area::end(area, &mut with.around(|options| &mut options.$field)),)*
                }
            }

            fn stop(&mut self, with: &mut $crate::With<'_, '_, Areas>) -> $crate::Step {
                match self {
                    $(Self::$Name(area) => $crate::Area::stop(area, &mut with.around(|options| &mut options.$field)),)*
                }
            }

            fn returned(
                &mut self,
                returned: $crate::Returned<'_>,
                with: &mut $crate::With<'_, '_, Areas>,
            ) -> $crate::Step {
                match self {
                    $(Self::$Name(area) => {
                        $crate::Area::returned(area, returned, &mut with.around(|options| &mut options.$field))
                    })*
                }
            }

            fn fold(&self) -> Option<$crate::Spot> {
                match self {
                    $(Self::$Name(area) => $crate::Area::fold(area),)*
                }
            }

            fn work(&self) -> Option<Work> {
                match self {
                    $(Self::$Name(area) => $crate::Area::work(area).map(Work::$Name),)*
                }
            }

            fn begins(&mut self, work: &Work) {
                match (self, work) {
                    $((Self::$Name(area), Work::$Name(work)) => $crate::Area::begins(area, work),)*
                    _ => {}
                }
            }

            /// What comes of a work goes to the area that asked for it, and to no other.
            fn heard(
                &mut self,
                work: &Work,
                told: $crate::Told<Found>,
                with: &mut $crate::With<'_, '_, Areas>,
            ) -> $crate::Step {
                match (self, work) {
                    $((Self::$Name(area), Work::$Name(work)) => {
                        let told = told.of(|found| match found {
                            Found::$Name(found) => Some(found),
                            _ => None,
                        });
                        let stay = $crate::Change::Stay.into();
                        let around = &mut with.around(|options| &mut options.$field);
                        told.map_or(stay, |told| $crate::Area::heard(area, work, told, around))
                    })*
                    _ => $crate::Change::Stay.into(),
                }
            }

            fn found(&self) -> $crate::oxi::JobFound<'_> {
                match self {
                    $(Self::$Name(area) => $crate::Area::found(area),)*
                }
            }

            fn answer(
                &self,
                request: &$crate::oxi::Request<'_>,
                now: u32,
                give: &mut dyn FnMut($crate::oxi::Reply<'_>),
            ) -> bool {
                match self {
                    $(Self::$Name(area) => $crate::Area::answer(area, request, now, give),)*
                }
            }
        }
    };
}
