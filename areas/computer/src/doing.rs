// SPDX-License-Identifier: GPL-3.0-only

//! Does the [`Work`] of the screens with a computer, or a phone, at the other end.

use core::cell::Cell;
use core::future::poll_fn;
use core::ops::Range;
use core::pin::{Pin, pin};
use core::task::Poll;

use oxiflipper_badusb::{BuiltIn, Layout};
use oxiflipper_design::Text;
use oxiflipper_hid::{Buttons, Modifiers};
use oxiflipper_ports::{
    Card, Clock, Files, Folder, Permit, Random, Stop,
    computer::{Asker, Computer, Down, Gone, Hands, LEAVES_AFTER, Link, Remote, State},
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::File;
use oxiflipper_ui::{By, Ending, Told, card_code};

use crate::work::{Along, Does, Every, Finger, Found, Held, Keeps, Known, Most, Now, Press, Speed, Then, Typed, Work};

/// What it needs of the device.
#[derive(Clone, Copy)]
pub struct Tools<'p> {
    pub computer: &'p dyn Computer,
    pub clock: &'p dyn Clock,
    pub random: &'p dyn Random,
    /// The keyboard that the computer takes the device for. It is a setting of the person.
    pub layout: &'p Layout,
    /// For another keyboard that a program asks for.
    pub card: &'p dyn Card,
    /// Whose work it is, as its [`Order`](oxiflipper_ui::Order) says.
    pub by: By,
    /// Letting go ends what a key holds, and stopping ends anything.
    pub stop: &'p Stop,
}

/// Where the pointer has to be before it touches a video: near the corner first, wherever it was, and then on the video.
/// Some phones only take the second way in two steps. The numbers are those of upstream (Read).
const TO_CORNER: usize = 8;
const TO_VIDEO: [(i8, i8, u64); 2] = [(10, 60, 3), (0, 60, 50)];
/// The wheel as a finger turns it: slow, fast and slow. These too.
const SWIPE: [i8; 5] = [12, 24, 38, 24, 12];

/// In milliseconds. A key is down for so long at least, because a computer that looks at its keyboard now and then has to
/// find it there.
const TAP: u32 = 30;
/// In milliseconds. How often the pointer moves.
const TICK: u32 = 16;

const LAYOUTS: Folder = Folder::new("badusb/assets/layouts");

/// Why it ended before its end.
enum Cut {
    Stopped,
    Gone,
    Problem(ProblemCode),
}

impl From<ProblemCode> for Cut {
    fn from(code: ProblemCode) -> Self {
        Self::Problem(code)
    }
}

impl From<Gone> for Cut {
    fn from(_: Gone) -> Self {
        Self::Gone
    }
}

/// Does all of it, and says how it ended. Without a permit nothing is pressed.
///
/// When it was told to stop, what it pressed comes up at once. The link stays for a while: see [`Computer::rest`].
pub async fn work(work: &Work, permit: Option<&impl Permit>, tools: Tools<'_>, tell: &dyn Fn(Told<Found>)) -> Ending {
    let signs = (0..128).filter(|sign| tools.layout.stroke(char::from(*sign)).is_some());
    let signs = signs.fold(0, |all, sign| all | 1 << sign);
    let (name, usual) = (tools.computer.called(work.role.name.as_str()), tools.computer.called(""));
    let known = Known { name, usual, signs };
    let theirs;
    let tools = match &work.does {
        Does::Asks => {
            tell(Told::Found(Found::Known(known)));
            return Ending::Done;
        }
        Does::Looks { program, system } => {
            let now = Now { state: tools.computer.now(), name, program: *program, system: *system };
            tell(Told::Found(Found::Now(now)));
            return Ending::Done;
        }
        Does::Leaves => return leaves(tools).await,
        Does::Types { layout, .. } if !layout.as_str().is_empty() => {
            match tools.stop.race(|| layout_of(tools.card, layout.as_str())).await {
                Ok(Ok(layout)) => theirs = layout,
                Ok(Err(code)) => return Ending::Failed(code),
                Err(_) => return Ending::Stopped,
            }
            Tools { layout: &theirs, ..tools }
        }
        _ => tools,
    };
    if let Does::Waits { .. } | Does::Connects = work.does {
        tell(Told::Found(Found::Known(known)));
    }
    let by = if tools.by == By::Person { Asker::Person } else { Asker::Program };
    let remote = Remote::new(tools.computer, &work.role, by);
    let ended = match (&work.does, permit) {
        (Does::Waits { keeps }, _) => {
            let waits = pin!(waits(&remote, *keeps, tell));
            unless_stopped(tools.stop, false, waits).await
        }
        (does, Some(permit)) => {
            let base = base(does, &remote.down());
            let doing =
                Doing { hands: remote.hands(permit), remote: &remote, base, has_opened: Cell::new(false), tools, tell };
            let ended = {
                let does_it = pin!(doing.does(does));
                unless_stopped(tools.stop, goes_out_whole(does), does_it).await
            };
            if !matches!(ended, Err(Cut::Gone)) {
                doing.ends(does).await;
            }
            ended
        }
        (_, None) => Err(Cut::Problem(ProblemCode::Unsupported)),
    };
    match ended {
        Ok(()) => Ending::Done,
        Err(Cut::Stopped) => Ending::Stopped,
        Err(Cut::Gone) => Ending::Failed(match tools.computer.now() {
            Some(State { link: Link::InUse, .. }) => ProblemCode::Busy,
            _ => ProblemCode::NotFound,
        }),
        Err(Cut::Problem(code)) => Ending::Failed(code),
    }
}

/// Until nobody has the device for a keyboard. No remote is there now, so the link ends by itself.
async fn leaves(tools: Tools<'_>) -> Ending {
    const LOOKS_EVERY: u64 = 50;
    let end = tools.clock.now() + u64::from(LEAVES_AFTER) + 1000;
    let is_there = || {
        let link = tools.computer.now().map(|state| state.link);
        matches!(link, Some(Link::Waits(_) | Link::Here(_)))
    };
    while is_there() {
        if tools.clock.now() >= end {
            return Ending::Failed(ProblemCode::Failed);
        }
        if tools.stop.race(|| tools.clock.sleep(LOOKS_EVERY)).await.is_err() {
            return Ending::Stopped;
        }
    }
    Ending::Done
}

/// One that the firmware has, or a file of the person's.
async fn layout_of(card: &dyn Card, name: &str) -> Result<Layout, ProblemCode> {
    if let Some(ours) = BuiltIn::find(name) {
        return Ok(ours.layout());
    }
    // There is no such keyboard. NOT_FOUND would say that no computer is there.
    let code = |error| match card_code(error) {
        ProblemCode::NotFound => ProblemCode::Invalid,
        code => code,
    };
    let mut files = Files::new(card);
    let path = Text::<64>::from_format(format_args!("{name}.kl"));
    let mut file = files.open(LAYOUTS.path(path.as_str()).map_err(code)?).await.map_err(code)?;
    let mut bytes = [0; Layout::FILE_SIZE];
    let count = files.read(&mut file, 0, &mut bytes).await.map_err(code)?;
    let is_whole = file.size() == bytes.len() as u64 && count == bytes.len();
    if is_whole { Ok(Layout::of(&bytes)) } else { Err(ProblemCode::Invalid) }
}

/// The letters of a text, one after the other. Of a file only a part is in memory.
struct Letters<'t> {
    from: Source<'t>,
    /// Where the next part starts.
    at: u64,
    part: [u8; 64],
    left: Range<usize>,
}

enum Source<'t> {
    Text(&'t str),
    File(Files<'t>, File),
}

impl<'t> Letters<'t> {
    async fn of(text: &'t Typed, card: &'t dyn Card) -> Result<Self, ProblemCode> {
        let from = match text {
            Typed::Text(text) => Source::Text(text.as_str()),
            Typed::File(path) => {
                let mut files = Files::new(card);
                let path = path.as_str().strip_prefix("/ext/").ok_or(ProblemCode::NotFound)?;
                let file = files.open(Folder::CARD.path(path).map_err(card_code)?).await.map_err(card_code)?;
                Source::File(files, file)
            }
        };
        Ok(Self { from, at: 0, part: [0; 64], left: 0..0 })
    }

    fn go_back(&mut self) {
        (self.at, self.left) = (0, 0..0);
    }

    async fn next(&mut self) -> Result<Option<char>, ProblemCode> {
        // No letter has more bytes.
        if self.left.len() < 4 {
            self.part.copy_within(self.left.clone(), 0);
            self.left = 0..self.left.len();
            let room = &mut self.part[self.left.end..];
            let new = match &mut self.from {
                Source::Text(text) => {
                    let rest = text.as_bytes().get(self.at as usize..).unwrap_or_default();
                    room.iter_mut().zip(rest).map(|(place, byte)| *place = *byte).count()
                }
                Source::File(files, file) => files.read(file, self.at, room).await.map_err(card_code)?,
            };
            self.at += new as u64;
            self.left.end += new;
        }
        let left = &self.part[self.left.clone()];
        if left.is_empty() {
            return Ok(None);
        }
        let letters = left.utf8_chunks().next().map_or("", |chunk| chunk.valid());
        // A file with something else than a text.
        let letter = letters.chars().next().ok_or(ProblemCode::Damaged)?;
        self.left.start += letter.len_utf8();
        Ok(Some(letter))
    }
}

/// What stays down before, between and after what it presses.
fn base(does: &Does, now: &Down) -> Down {
    let keeps = match does {
        Does::Taps { keeps, .. } | Does::Holds { keeps, .. } | Does::Puts(keeps) | Does::Moves { keeps, .. } => *keeps,
        Does::Points { .. } | Does::Rolls(_) => Keeps::All,
        _ => Keeps::NOTHING,
    };
    match keeps {
        Keeps::These { modifiers, buttons } => Down { buttons, ..Down::keys(modifiers, None) },
        Keeps::All => Down { buttons: now.buttons, ..Down::keys(now.keyboard.modifiers, None) },
    }
}

/// Whether it knows by itself what to do when the key of the person is up: a short tap is a whole key on the computer.
/// Anything else ends there, as with a stop.
const fn goes_out_whole(does: &Does) -> bool {
    match does {
        Does::Taps { hold_ms, times, .. } => *hold_ms == 0 && *times == 1,
        Does::Holds { for_ms, .. } => *for_ms == 0,
        Does::Puts(_) | Does::Moves { .. } | Does::Rolls(_) | Does::Swipes { .. } => true,
        Does::Asks | Does::Looks { .. } | Does::Waits { .. } | Does::Connects | Does::Leaves => false,
        Does::Clicks { .. } | Does::Stirs { .. } | Does::Types { .. } | Does::Points { .. } => false,
    }
}

async fn unless_stopped(
    stop: &Stop,
    goes_out_whole: bool,
    mut work: Pin<&mut impl Future<Output = Result<(), Cut>>>,
) -> Result<(), Cut> {
    let until_let_go = || {
        poll_fn(move |cx| match goes_out_whole || stop.is_wanted() {
            true => work.as_mut().poll(cx),
            false => Poll::Ready(Err(Cut::Stopped)),
        })
    };
    stop.race(until_let_go).await.unwrap_or(Err(Cut::Stopped))
}

async fn waits(remote: &Remote<'_>, keeps: Keeps, tell: &dyn Fn(Told<Found>)) -> Result<(), Cut> {
    let mut known = None;
    loop {
        let state = remote.state(known).await;
        if let (Link::Here(_), Keeps::These { modifiers, buttons }) = (state.link, keeps)
            && known.is_none()
            && remote.keep(modifiers, buttons).await == Ok(false)
        {
            tell(Told::Found(Found::LetGo));
        }
        tell(Told::Found(Found::State(state)));
        known = Some(state);
    }
}

struct Doing<'a> {
    hands: Hands<'a>,
    remote: &'a Remote<'a>,
    base: Down,
    /// It turned a microphone on that it has to turn off again.
    has_opened: Cell<bool>,
    tools: Tools<'a>,
    tell: &'a dyn Fn(Told<Found>),
}

impl Doing<'_> {
    async fn does(&self, does: &Does) -> Result<(), Cut> {
        match *does {
            // Whoever gave these has them done above.
            Does::Asks | Does::Looks { .. } | Does::Waits { .. } | Does::Leaves => Ok(()),
            Does::Connects => self.connects().await,
            Does::Taps { press, hold_ms, times, .. } => {
                let down = self.with(press)?;
                for done in 1..=times {
                    self.tap(&down, hold_ms.max(TAP)).await?;
                    if done < times {
                        self.sleep(TAP).await;
                    }
                    self.progress(done, times);
                }
                Ok(())
            }
            Does::Holds { press, how, for_ms, .. } => {
                let down = self.with(press)?;
                match how {
                    Held::Down => {
                        self.hands.put(&down).await?;
                        self.sleep(TAP).await;
                    }
                    Held::Twice => {
                        self.has_opened.set(true);
                        self.tap(&down, TAP).await?;
                    }
                }
                if for_ms > 0 {
                    self.sleep(for_ms).await
                } else {
                    self.let_go().await
                }
                Ok(())
            }
            Does::Puts(_) => Ok(self.hands.put(&self.base).await?),
            Does::Moves { along, speed, .. } => {
                self.hands.put(&self.base).await?;
                self.moves(along, speed).await
            }
            Does::Rolls(wheel) => Ok(self.hands.moves(0, 0, wheel).await?),
            Does::Swipes { with, centers } => {
                if centers {
                    self.centers().await?;
                }
                self.swipes(with).await
            }
            Does::Clicks { button, rate, most } => self.clicks(button, rate, most).await,
            Does::Stirs { every, most_ms } => self.stirs(every, most_ms).await,
            Does::Types { ref text, gap_ms, .. } => self.types(text, gap_ms).await,
            Does::Points { x, y, wheel, buttons, then } => self.points((x, y), wheel, buttons, then).await,
        }
    }

    /// What is done also when it was told to stop: nothing stays down that is not to, and a microphone that was opened is
    /// closed.
    async fn ends(&self, does: &Does) {
        const PATIENCE: u64 = 500;
        let ending = async || {
            match *does {
                Does::Holds { press, .. } if self.has_opened.get() => {
                    if let Ok(down) = self.with(press) {
                        self.tap(&down, TAP).await?;
                    }
                }
                Does::Points { then: Then::Nothing | Then::Down | Then::Up, .. } | Does::Puts(_) => {}
                Does::Points { buttons, .. } => {
                    self.hands.put(&Down { buttons: self.base.buttons.without(buttons), ..self.base }).await?;
                }
                _ => self.hands.put(&self.base).await?,
            }
            Ok::<_, Cut>(())
        };
        // Whoever is gone meanwhile knows of nothing that is down.
        _ = self.tools.clock.within(PATIENCE, ending).await;
    }

    fn with(&self, press: Press) -> Result<Down, Cut> {
        let mut down = match press {
            Press::Keys(modifiers, key) => Down::keys(modifiers, Some(key)),
            Press::Media(media) => Down::media(media),
            Press::Buttons(buttons) => Down::buttons(buttons),
            Press::All(down) => down,
            Press::Sign(modifiers, sign) => {
                let stroke = self.tools.layout.stroke(sign);
                let (with, key) = stroke.ok_or(Cut::Problem(ProblemCode::Invalid))?;
                Down::keys(modifiers | with, Some(key))
            }
        };
        down.keyboard.modifiers |= self.base.keyboard.modifiers;
        down.buttons = down.buttons | self.base.buttons;
        Ok(down)
    }

    async fn sleep(&self, milliseconds: u32) {
        self.tools.clock.sleep(milliseconds.into()).await;
    }

    /// Until the key of the person comes up.
    async fn let_go(&self) {
        poll_fn(|_| if self.tools.stop.is_wanted() { Poll::Pending } else { Poll::Ready(()) }).await;
    }

    fn progress(&self, done: u32, total: u32) {
        (self.tell)(Told::Progress { done, total });
    }

    async fn tap(&self, down: &Down, milliseconds: u32) -> Result<(), Cut> {
        self.tap_over(&self.base, down, milliseconds).await
    }

    async fn tap_over(&self, base: &Down, down: &Down, milliseconds: u32) -> Result<(), Cut> {
        // The same may be down already, and then it would not be pressed again.
        self.hands.put(base).await?;
        self.hands.put(down).await?;
        self.sleep(milliseconds).await;
        Ok(self.hands.put(base).await?)
    }

    async fn connects(&self) -> Result<(), Cut> {
        let mut known = None;
        loop {
            let state = self.remote.state(known).await;
            (self.tell)(Told::Found(Found::State(state)));
            match state.link {
                Link::Asleep => {
                    self.tools.computer.wake();
                    known = Some(state);
                }
                Link::Here(_) => return Ok(()),
                Link::InUse => return Err(Cut::Problem(ProblemCode::Busy)),
                Link::NoRadio => return Err(Cut::Problem(ProblemCode::Failed)),
                Link::Waits(_) => known = Some(state),
            }
        }
    }

    async fn moves(&self, along: Along, speed: Speed) -> Result<(), Cut> {
        let clock = self.tools.clock;
        let start = clock.now();
        let mut went = way(along.for_ms, speed);
        if along.for_ms == 0 {
            // One tap of an arrow is one small step.
            went = 0;
        }
        loop {
            let on_the_way = u32::try_from(clock.now() - start).unwrap_or(u32::MAX).saturating_add(along.for_ms);
            let now = way(on_the_way, speed);
            // Of a computer that was away for a while.
            let step = i8::try_from(now.saturating_sub(went)).unwrap_or(i8::MAX);
            went = now;
            if step > 0 {
                self.hands.moves(step * along.right, step * along.down, 0).await?;
            }
            self.wait_or_end(TICK).await?;
            if !self.tools.stop.is_wanted() {
                return Ok(());
            }
        }
    }

    /// Waits for so long, or until the key comes up.
    async fn wait_or_end(&self, milliseconds: u32) -> Result<(), Cut> {
        let clock = self.tools.clock;
        let end = clock.now() + u64::from(milliseconds);
        let mut nap = pin!(clock.until(end));
        poll_fn(|cx| if self.tools.stop.is_wanted() { nap.as_mut().poll(cx) } else { Poll::Ready(()) }).await;
        Ok(())
    }

    async fn centers(&self) -> Result<(), Cut> {
        for _ in 0..TO_CORNER {
            self.hands.moves(-i8::MAX, -i8::MAX, 0).await?;
            self.sleep(50).await;
        }
        for (x, y, rest) in TO_VIDEO {
            self.hands.moves(x, y, 0).await?;
            self.tools.clock.sleep(rest).await;
        }
        Ok(())
    }

    async fn swipes(&self, with: Finger) -> Result<(), Cut> {
        match with {
            // The wheel goes up for what comes before, as on any page.
            Finger::Up | Finger::Down => {
                for step in SWIPE {
                    self.hands.moves(0, 0, if with == Finger::Up { step } else { -step }).await?;
                }
            }
            Finger::Taps(times) => {
                for at in 0..times {
                    if at > 0 {
                        self.sleep(75).await;
                    }
                    self.tap(&Down::buttons(Buttons::LEFT), if times > 1 { 25 } else { 50 }).await?;
                }
            }
        }
        Ok(())
    }

    async fn clicks(&self, button: Buttons, rate: u8, most: Most) -> Result<(), Cut> {
        let clock = self.tools.clock;
        let (start, rate) = (clock.now(), u64::from(rate.max(1)));
        let down = Down::buttons(button);
        for done in 0u32.. {
            let is_over = match most {
                Most::NoEnd => false,
                Most::Times(times) => done >= times,
                Most::Milliseconds(most) => clock.now() - start >= u64::from(most),
            };
            if is_over {
                break;
            }
            clock.until(start + u64::from(done) * 1000 / rate).await;
            self.tap(&down, (500 / rate as u32).min(TAP)).await?;
            self.progress(done + 1, if let Most::Times(times) = most { times } else { 0 });
        }
        Ok(())
    }

    async fn stirs(&self, every: Every, most_ms: u32) -> Result<(), Cut> {
        let clock = self.tools.clock;
        let end = if most_ms == 0 { u64::MAX } else { clock.now() + u64::from(most_ms) };
        let mut away: Option<(i8, i8)> = None;
        for done in 1u32.. {
            let (x, y) = match (away.take(), every) {
                (Some((x, y)), _) => (-x, -y),
                (None, Every::Milliseconds(_)) => *away.insert((5, 0)),
                // In any direction, and never nowhere.
                (None, Every::Between(..)) => {
                    let side = |distance: i8| if self.random(0, 1) == 0 { distance } else { -distance };
                    let step = || i8::try_from(self.random(1, 120)).unwrap_or(1);
                    *away.insert((side(step()), side(step())))
                }
            };
            self.hands.moves(x, y, 0).await?;
            self.progress(done, 0);
            let rest = match every {
                Every::Milliseconds(milliseconds) => milliseconds,
                Every::Between(least, most) => self.random(least, most),
            };
            let next = clock.now() + u64::from(rest);
            if next > end {
                clock.until(end).await;
                break;
            }
            clock.until(next).await;
        }
        Ok(())
    }

    /// From one to the other, with both.
    fn random(&self, least: u32, most: u32) -> u32 {
        let mut bytes = [0; 4];
        // Without a number it is the least, which moves the pointer too.
        let _ = self.tools.random.fill(&mut bytes);
        let count = u64::from(most.saturating_sub(least)) + 1;
        // Not all of them are quite as likely, by one in thousands.
        least + u32::try_from((u64::from(u32::from_le_bytes(bytes)) * count) >> 32).unwrap_or(0)
    }

    async fn types(&self, text: &Typed, gap_ms: u32) -> Result<(), Cut> {
        let mut letters = Letters::of(text, self.tools.card).await?;
        let mut total = 0;
        // All of it or nothing: half of a password helps nobody.
        while let Some(letter) = letters.next().await? {
            self.tools.layout.stroke(letter).ok_or(ProblemCode::Invalid)?;
            total += 1;
        }
        letters.go_back();
        const LEAST: u32 = 10;
        for done in 1..=total {
            let Some(letter) = letters.next().await? else { break };
            let down = self.with(Press::Sign(Modifiers::NONE, letter))?;
            self.tap(&down, LEAST).await?;
            self.sleep(gap_ms.max(LEAST)).await;
            self.progress(done, total);
        }
        Ok(())
    }

    async fn points(&self, to: (i32, i32), wheel: i32, buttons: Buttons, then: Then) -> Result<(), Cut> {
        let (mut x, mut y, mut wheel) = (to.0, to.1, wheel);
        while (x, y, wheel) != (0, 0, 0) {
            let step = |left: &mut i32| {
                let step = (*left).clamp(-127, 127);
                *left -= step;
                step as i8
            };
            self.hands.moves(step(&mut x), step(&mut y), step(&mut wheel)).await?;
        }
        let now = self.base;
        let (down, up) =
            (Down { buttons: now.buttons | buttons, ..now }, Down { buttons: now.buttons.without(buttons), ..now });
        match then {
            Then::Nothing => Ok(()),
            Then::Click => self.tap_over(&up, &down, TAP).await,
            Then::Twice => {
                self.tap_over(&up, &down, TAP).await?;
                self.sleep(75).await;
                self.tap_over(&up, &down, TAP).await
            }
            Then::Down => Ok(self.hands.put(&down).await?),
            Then::Up => Ok(self.hands.put(&up).await?),
        }
    }
}

/// How many dots the pointer went after so many milliseconds. A tap is a step of 5, however long the finger takes for it.
/// An arrow that stays down goes from 50 dots a second to 1,200 in three seconds, as upstream does in larger steps
/// (Read).
fn way(for_ms: u32, speed: Speed) -> u32 {
    const FIRST: u64 = 5;
    const LONGEST_TAP: u32 = 150;
    const SLOWEST: u64 = 50;
    const FASTEST: u64 = 1200;
    const GROWS_FOR: u64 = 3000;
    let time = u64::from(for_ms.saturating_sub(LONGEST_TAP));
    let growing = time.min(GROWS_FOR);
    let dots = FIRST * 1000
        + SLOWEST * growing
        + (FASTEST - SLOWEST) * growing * growing / (2 * GROWS_FOR)
        + FASTEST * (time - growing);
    let dots = match speed {
        Speed::Slow => dots / 2,
        Speed::Normal => dots,
        Speed::Fast => dots * 2,
    };
    u32::try_from(dots / 1000).unwrap_or(u32::MAX)
}
