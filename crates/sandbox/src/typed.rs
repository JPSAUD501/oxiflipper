// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::{Cell, RefCell},
    task::{Context, Poll},
};

use oxiflipper_design::Text;
use oxiflipper_kit::{End, Refusal, Through, Typed};
use oxiflipper_ports::WakerSlot;

/// Between a question of the app that the firmware [types](oxiflipper_kit::Ask::Type) something and whoever does that, who
/// comes for it and is gone after it.
pub struct TypeDesk {
    stage: Cell<Stage>,
    wish: Cell<Types>,
    /// What the keyboard is called, or who is in its way.
    name: RefCell<Text<32>>,
    /// The person did not see this yet.
    is_new: Cell<bool>,
    app: WakerSlot,
    typist: WakerSlot,
}

/// What is to be typed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Types {
    pub through: Through,
    pub count: u32,
    /// The person said that whoever has the cable or the radio has to go.
    pub takes_over: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Nothing,
    /// The app gave it for a key that says on the picture that it sends, and has the right to it.
    Allowed,
    /// Nobody is at it yet.
    Wanted,
    /// It waits for a computer.
    Waits,
    /// In percent.
    Types(u8),
    /// It did not begin. The person reads why.
    Cannot(Refusal),
    /// The person left it, and whoever types it says how far it is.
    Stops,
    /// The app did not hear it yet.
    Over(Typed),
}

const NOT_BEGUN: Typed = Typed { end: End::Stopped, count: 0, left_out: 0 };

impl TypeDesk {
    pub(crate) const fn new() -> Self {
        Self {
            stage: Cell::new(Stage::Nothing),
            wish: Cell::new(Types { through: Through::Cable, count: 0, takes_over: false }),
            name: RefCell::new(Text::EMPTY),
            is_new: Cell::new(false),
            app: WakerSlot::new(),
            typist: WakerSlot::new(),
        }
    }

    fn goes(&self, stage: Stage) {
        self.stage.set(stage);
        self.is_new.set(true);
        self.app.wake();
        self.typist.wake();
    }
}

/// The side of the app, and of the person.
impl TypeDesk {
    pub fn stage(&self) -> Stage {
        self.stage.get()
    }

    pub(crate) fn name(&self) -> Text<32> {
        self.name.borrow().clone()
    }

    /// What the app asks for next may be typed, or may not. What is still at work has to end first.
    pub(crate) fn allow(&self, is_allowed: bool) {
        match self.stage.get() {
            Stage::Nothing if is_allowed => self.stage.set(Stage::Allowed),
            Stage::Allowed if !is_allowed => self.stage.set(Stage::Nothing),
            _ => {}
        }
    }

    /// Whether that is so, and then somebody has to come for it.
    pub(crate) fn wants(&self, types: Types) -> bool {
        let is_allowed = self.stage.get() == Stage::Allowed;
        if is_allowed {
            self.wish.set(types);
            self.goes(Stage::Wanted);
        }
        is_allowed
    }

    /// The person wants it here, and not where the keyboard is in use.
    pub(crate) fn take_over(&self) {
        self.wish.set(Types { takes_over: true, ..self.wish.get() });
        self.goes(Stage::Wanted);
    }

    /// Nothing is typed after this.
    pub(crate) fn stop(&self) {
        match self.stage.get() {
            Stage::Wanted | Stage::Cannot(_) => self.goes(Stage::Over(NOT_BEGUN)),
            Stage::Waits | Stage::Types(_) => self.goes(Stage::Stops),
            Stage::Nothing | Stage::Allowed | Stage::Stops | Stage::Over(_) => {}
        }
    }

    pub(crate) fn take_typed(&self) -> Option<Typed> {
        let Stage::Over(typed) = self.stage.get() else { return None };
        self.stage.set(Stage::Nothing);
        Some(typed)
    }

    /// Ready when there is something new to see, or to tell the app.
    pub(crate) fn poll_new(&self, cx: &Context<'_>) -> Poll<()> {
        self.app.register(cx.waker());
        if self.is_new.take() { Poll::Ready(()) } else { Poll::Pending }
    }
}

/// The side of whoever types.
impl TypeDesk {
    /// Ready when somebody has to come.
    pub fn poll_wanted(&self, cx: &Context<'_>) -> Poll<()> {
        self.typist.register(cx.waker());
        if self.stage.get() == Stage::Wanted { Poll::Ready(()) } else { Poll::Pending }
    }

    /// What there is to type, for the one who came. From here on it is at work.
    pub fn take(&self) -> Option<Types> {
        let is_wanted = self.stage.get() == Stage::Wanted;
        if is_wanted {
            self.goes(Stage::Waits);
        }
        is_wanted.then(|| self.wish.get())
    }

    /// It is not typed, and the person reads why. `by` is who has the cable or the radio.
    pub fn cannot(&self, why: Refusal, by: &str) {
        if let Stage::Wanted | Stage::Waits | Stage::Types(_) = self.stage.get() {
            *self.name.borrow_mut() = Text::of(by);
            self.goes(Stage::Cannot(why));
        } else {
            self.stops_at(NOT_BEGUN);
        }
    }

    /// What the other side reads while it looks for a keyboard.
    pub fn is_called(&self, name: &str) {
        *self.name.borrow_mut() = Text::of(name);
        self.is_new.set(true);
        self.app.wake();
    }

    pub fn is_at(&self, percent: u8) {
        if let Stage::Waits | Stage::Types(_) = self.stage.get() {
            self.goes(Stage::Types(percent));
        }
    }

    /// Ready when the person left it. Nothing more goes out then.
    pub fn poll_stops(&self, cx: &Context<'_>) -> Poll<()> {
        self.typist.register(cx.waker());
        if self.stage.get() == Stage::Stops { Poll::Ready(()) } else { Poll::Pending }
    }

    /// It is over, and all keys are up.
    pub fn over(&self, typed: Typed) {
        if let Stage::Waits | Stage::Types(_) = self.stage.get() {
            self.goes(Stage::Over(typed));
        } else {
            self.stops_at(typed);
        }
    }

    fn stops_at(&self, typed: Typed) {
        if self.stage.get() == Stage::Stops {
            self.goes(Stage::Over(typed));
        }
    }
}
