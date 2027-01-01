// SPDX-License-Identifier: GPL-3.0-only

//! The screens that are no list: what is known, what is asked, what goes on and what went wrong.

use oxiflipper_design::{
    Action, Commands, Content, Details, Dial, Dialing, Fact, Icon, Journey, Keyboard, List, Message, Page as Text,
    Picture, Progress, Row, Scroll, Turn, View,
};
use oxiflipper_ports::machine::{CardIs, Speeds, Start, Trouble};
use oxiflipper_ui::{
    Language, Now, Settings as Device, Shown, Sight, Sign, Spoken,
    options::NoOptions,
    settings::{Alarm, Hours},
};

use crate::{
    Asks, Does, Known, Lack, Screen, Settings, What,
    asked::{Asked, FORMATS, Over, RESETS, WIPES, all_of_it},
    passcode::{IS_REMOVED, IS_SAVED},
    restart,
    rows::{Page, Rows, Seen, name},
    say::{self, short},
    words::*,
};

/// What it needs from a card, in bytes each second for what is written in blocks of 512. **Assumed**, until cards were
/// measured on a device.
const FAST_ENOUGH: u32 = 80_000;

static DELETES_ALARM: Asked<Word> = Asked { title: FOR_GOOD, icon: Icon::Trash, no: KEEP, yes: DELETE };
static OPENS_USB: Asked<Word> = Asked { title: USE_WHILE_LOCKED, icon: Icon::Usb, no: NO, yes: ALLOW };
static OPENS_BLUETOOTH: Asked<Word> = Asked { title: USE_WHILE_LOCKED, icon: Icon::Bluetooth, no: NO, yes: ALLOW };
static ERASES_AFTER_TEN: Asked<Word> = Asked { title: DELETE_AT_10_WRONG, icon: Icon::Warning, no: NO, yes: TURN_ON };

/// A message that says what is there and what to do.
pub(crate) type Notice = oxiflipper_ui::Note<Word>;

impl Lack {
    const fn notice(self) -> &'static Notice {
        const fn of(name: &'static str, icon: Icon, heading: Word, body: Word) -> Notice {
            Notice::new(name, Sign::Icon(icon), CARD, heading, body)
        }
        match self {
            Self::Missing => const { &of("card.missing", Icon::SdCard, CARD_MISSING, CARD_PUT_ONE_IN) },
            Self::Gone => const { &of("card.gone", Icon::Warning, CARD_GONE, CARD_PUT_BACK).back(CARD_LEAVE) },
            Self::NotRead => const { &of("card.bad", Icon::Warning, CARD_NOT_READ, CARD_TRY_ANOTHER).ok(FORMAT) },
            Self::Released { is_power_needed: false } => {
                const { &of("card.out", Icon::SdCard, TAKE_IT_OUT_NOW, TURNS_PIN_9_OFF).commits(USE_IT) }
            }
            Self::Released { is_power_needed: true } => {
                const { &of("card.out", Icon::SdCard, TAKE_IT_OUT_NOW, UNPLUG_PIN_9).commits(USE_IT) }
            }
        }
    }
}

/// What went wrong, and what can be done about it. The same reasons are said in the same words, whatever the person
/// wanted to do. When the device did not start again, the keys that do it are said, which are others with each way of
/// holding it, so no message is ready for that.
const fn trouble(does: Does, trouble: Trouble) -> Result<&'static Notice, Start> {
    const fn of(name: &'static str, title: Word, heading: Word, body: Word) -> Notice {
        Notice::new(name, Sign::Icon(Icon::Warning), title, heading, body)
    }
    const fn not_formatted(why: Word) -> Notice {
        of("card.failed", FORMAT, NOT_FORMATTED, why).ok(TRY_AGAIN)
    }
    const fn not_deleted(why: Word) -> Notice {
        of("wipe.failed", DELETE_ALL, NOT_DELETED, why).ok(TRY_AGAIN)
    }
    Ok(match (does, trouble) {
        (Does::Restart(start), _) => return Err(start),
        (Does::Format, Trouble::Locked) => const { &not_formatted(CARD_LOCKED) },
        (Does::Format, Trouble::NoCard | Trouble::OtherCard) => const { &not_formatted(CARD_GONE) },
        (Does::Format, _) => const { &not_formatted(CARD_TRY_ANOTHER) },
        (Does::Reset, _) => const { &of("reset.failed", RESET, NOT_RESET, NOTHING_MORE).ok(TRY_AGAIN) },
        // Once it began there is no way back from it, and how it went is told after the start.
        (Does::Wipe, Trouble::InUse) => const { &not_deleted(STILL_SAVING) },
        (Does::Wipe, _) => const { &not_deleted(NOTHING_MORE) },
        (Does::Card, _) | (_, Trouble::InUse) => const { &of("card.in-use", CARD, LEAVE_IT_IN, STILL_SAVING) },
        (_, Trouble::Full) => const { &of("card.full", SPEED, CARD_FULL, CARD_DELETE_FIRST) },
        (_, Trouble::Locked) => const { &of("card.locked", SPEED, CARD_LOCKED, CARD_ONLY_OPENS).commits(TRY_AGAIN) },
        (Does::Measure, _) => {
            const { &of("card.unmeasured", SPEED, NOT_MEASURED, CARD_TRY_ANOTHER).commits(TRY_AGAIN) }
        }
    })
}

static NOT_MEASURED_SO_FAR: Notice =
    Notice::new("card.speed", Sign::Icon(Icon::SdCard), SPEED, NOT_MEASURED_YET, WRITES_ONE_FILE).commits(MEASURE);
static MEASURES: Notice =
    Notice::new("card.measuring", Sign::Icon(Icon::SdCard), SPEED, MEASURING, LEAVE_IN).back(STOP);
static IS_FORMATTING: Notice = Notice::new("card.formatting", Sign::Icon(Icon::SdCard), FORMAT, FORMATTING, LEAVE_IN);
static IS_READY: Notice = Notice::new("card.ready", Sign::Icon(Icon::Check), FORMAT, READY, CARD_IS_EMPTY);
static IS_READY_AND_BARE: Notice =
    Notice::new("card.ready", Sign::Icon(Icon::Check), FORMAT, READY, FILES_MISSING).commits(INSTALL);
static WHAT_IT_IS: Notice =
    Notice::new("lock.passcode.about", Sign::Icon(Icon::Lock), PASSCODE, ARROWS_AND_OK, FORGOT_IT).ok(NEXT).more(MORE);
/// A clock on the display, with what can be typed in it.
pub(crate) fn dial(hour: u8, minute: u8, settings: &Device) -> Dial {
    match settings.clock.hours {
        Hours::H24 => Dial::new(short!("{hour:02}:{minute:02}").as_str()),
        Hours::H12 => {
            let of_12 = say::hour_of_12(hour, settings.clock.midnight);
            Dial::new(short!("{of_12:02}:{minute:02}").as_str()).with_words(&say::HALVES, usize::from(hour >= 12))
        }
    }
}

/// The time that a dial says, if there is one.
pub(crate) fn read(dial: &Dial) -> Option<Alarm> {
    let (hour, minute) = dial.text().split_once(':')?;
    let (hour, minute) = (hour.parse::<u8>().ok()?, minute.parse().ok()?);
    let hour = match (dial.word(), hour) {
        ("", hour) => hour,
        ("AM", 0 | 12) => 0,
        ("AM", 1..12) => hour,
        ("PM", 12) => 12,
        ("PM", 1..12) => hour + 12,
        _ => return None,
    };
    Alarm::at(hour, minute)
}

/// Names, each with what is known of it, so many at once as a screen has.
pub(crate) fn facts<'a, W: Spoken + Copy, const COUNT: usize>(
    known: &[(W, &'a str)],
    language: Language,
) -> [Fact<'a>; COUNT] {
    let mut facts = [Fact::new("", ""); COUNT];
    for (fact, (name, value)) in facts.iter_mut().zip(known) {
        *fact = Fact::new(name.within(language), value);
    }
    facts
}

pub(crate) fn details(name: &'static str, title: &str, facts: &[Fact<'_>], scroll: &Scroll, to: &mut Shown<'_>) {
    to.view(name, &View::new(title, Content::Details(Details { facts, scroll })));
}

fn show_card(known: &Known, scroll: &Scroll, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let language = sight.language();
    let title = CARD.of(language);
    let Some(CardIs::InUse(card)) = &known.card else {
        return to.view("card.details", &View::new(title, Content::Loading(READING.of(language))));
    };
    let (free, all) = (say::size(card.free_kilobytes, language), say::size(card.kilobytes, language));
    let revision = short!("{}.{}", card.revision.0, card.revision.1);
    let serial = short!("{:08X}", card.serial);
    let made = short!("{:02}/{}", card.month, card.year);
    let all = [
        (NAME, card.name.as_str()),
        (FREE, free.as_str()),
        (SIZE, all.as_str()),
        (MADE_AS, card.format.as_str()),
        (MAKER, card.maker.as_str()),
        (PRODUCT, card.product.as_str()),
        (REVISION, revision.as_str()),
        (SERIAL, serial.as_str()),
        (MADE_IN, made.as_str()),
    ];
    details("card.details", title, &facts::<_, 9>(&all, language), scroll, to);
}

fn show_speeds(speeds: &Speeds, scroll: &Scroll, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let say = |words| sight.say(words);
    let (read, written) = (say(READ), say(WRITTEN));
    // From what matters most to what hardly does.
    let order = [4, 5, 3, 2, 1, 0];
    let texts = order.map(|at| {
        let (block, speed) = (Speeds::BLOCKS[at], speeds.0[at]);
        let block = if block < 1024 { short!("{block}\u{a0}B") } else { short!("{}\u{a0}KB", block / 1024) };
        [
            (short!("{read} {}", block.as_str()), say::speed(speed.read)),
            (short!("{written} {}", block.as_str()), say::speed(speed.written)),
        ]
    });
    let is_good = speeds.0[order[0]].written >= FAST_ENOUGH;
    let mut facts = [Fact::new(say(IN_SHORT), say(if is_good { GOOD } else { SLOW })); 13];
    for (fact, (name, value)) in facts[1..].iter_mut().zip(texts.iter().flatten()) {
        *fact = Fact::new(name.as_str(), value.as_str());
    }
    let content = Content::Details(Details { facts: &facts, scroll });
    let action = Some(Action::press(say(REPEAT)).commits());
    to.view("card.speeds", &View { action, ..View::new(say(SPEED), content) });
}

fn show_keyboard(keyboard: &Keyboard, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let [save, space, erase, all, taken] =
        [SAVE, SPACE, DELETE, ALL_LETTERS, NAME_IN_USE].map(|words| sight.say(words));
    let words = Commands { save, space, erase, all, taken };
    to.view("name.type", &View::new(sight.say(NAME), Content::Keyboard { keyboard, words }));
}

impl Settings {
    pub(crate) fn show_screen(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let (say, language) = (|words| sight.say(words), sight.language());
        if let Some(lack) = self.lack() {
            return lack.notice().show(&Now::default(), to, language);
        }
        let (notice, percent) = match &self.screen {
            Screen::List(page, item) => return self.show_list(*page, *item, to, sight),
            Screen::Time { dial, began, what } => {
                let (name, title, ok) = match what {
                    What::Clock => ("clock.time", TIME, Action::press(say(SET)).commits()),
                    What::Alarm | What::NewAlarm => ("alarm.time", RINGS_AT, Action::press(say(SAVE)).commits()),
                };
                let time = read(dial);
                let note = if time.is_some() { "" } else { say(NO_SUCH_TIME) };
                // Looking at the clock never sets it back.
                let done = Action::press(say(DONE));
                let action = time.map(|time| if Some(time) == *began { done } else { ok });
                let content = Content::Dial(Dialing { dial, unit: "", note });
                return to.view(name, &View { action, ..View::new(say(title), content) });
            }
            Screen::Points(dial) => {
                let content = Content::Dial(Dialing { dial, unit: "", note: "" });
                let action = Some(Action::press(say(SAVE)));
                return to.view("dolphin.points", &View { action, ..View::new(say(POINTS), content) });
            }
            Screen::Typing(keyboard) => return show_keyboard(keyboard, to, sight),
            Screen::Card(scroll) => return show_card(&self.known, scroll, to, sight),
            Screen::Speeds(speeds, scroll) => return show_speeds(speeds, scroll, to, sight),
            Screen::Asks(asks, selected) => return self.show_question(asks, *selected, to, sight),
            Screen::Goes(Does::Wipe, percent) => {
                let journey = Journey { heading: say(DELETING_ALL), body: say(LEAVE_IT_ON), percent: *percent };
                return to.view("wiping", &View::new("", Content::Journey(journey)));
            }
            Screen::Goes(Does::Reset | Does::Restart(_) | Does::Card | Does::Measure, _) => {
                return restart::show_restarting(to, sight);
            }
            Screen::Recovery(scroll) => return restart::show_recovery(scroll, to, sight),
            Screen::Rules(scroll) => {
                let action = Some(Action::press(say(NEXT)));
                let page = Content::Page(Text::new(say(GUIDE), scroll));
                return to.view("lock.passcode.more", &View { action, ..View::new(say(PASSCODE), page) });
            }
            Screen::Code(asking) => return asking.show(to, sight),
            Screen::Out => {
                let is_power_needed = self.known.card == Some(CardIs::Released { is_power_needed: true });
                (Lack::Released { is_power_needed }.notice(), None)
            }
            Screen::Speed(None) => (&NOT_MEASURED_SO_FAR, None),
            Screen::Speed(Some(percent)) => (&MEASURES, Some(*percent)),
            Screen::Goes(Does::Format, percent) => (&IS_FORMATTING, Some(*percent)),
            Screen::Ready { puts_back } => (if *puts_back { &IS_READY_AND_BARE } else { &IS_READY }, None),
            Screen::Trouble(does, why) => match trouble(*does, *why) {
                Ok(notice) => (notice, None),
                Err(start) => return restart::show_failed(start, to, sight),
            },
            Screen::Guide => (&WHAT_IT_IS, None),
            Screen::Saved => return IS_SAVED.show(&Now::default(), to, language),
            Screen::Removed => return IS_REMOVED.show(&Now::default(), to, language),
            // Other parts have these.
            Screen::Plain(_) | Screen::Battery(_) | Screen::About(_) => return,
        };
        let progress = percent.map(Progress::Known);
        notice.show(&Now { progress, ..Now::default() }, to, language);
    }

    fn show_list(&self, page: Page, item: crate::Item, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let say = |words| sight.say(words);
        let has = |screen: &str| sight.has(screen);
        let seen = Seen { settings: sight.settings, known: &self.known, alarms: &self.alarms, has: &has };
        let (selected, _) = seen.find(page, item);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            if let Some(item) = seen.rows(page).nth(at) {
                let is_selected = at == selected;
                let rows = Rows {
                    sight,
                    known: &self.known,
                    alarms: &self.alarms,
                    page,
                    alarm: self.alarm,
                    note: self.note.as_ref().filter(|_| is_selected),
                    is_short: !is_selected && sight.settings.turn == Turn::Portrait,
                };
                rows.show(item, show);
            }
        };
        let empty = Message {
            picture: Picture::Icon(Icon::Clock),
            heading: say(NONE_YET),
            body: say(RINGS_IN_SILENCE),
            progress: None,
        };
        let empty = (page == Page::Alarms).then_some(empty);
        let action = empty.is_some().then_some(Action::press(say(NEW)));
        let list = List { count: seen.rows(page).count(), selected, row: &row, empty };
        to.view(page.name(), &View { action, ..View::new(say(page.title()), Content::List(list)) });
    }

    fn show_question(&self, asks: &Asks, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let (settings, language) = (sight.settings, sight.language());
        let say = |words| sight.say(words);
        let thing = name(settings, &self.known);
        let text;
        let (question, screen, over) = match asks {
            Asks::DeleteAlarm => {
                let alarm = self.alarms.get(self.alarm).unwrap_or(Alarm::FIRST);
                let time = say::time(alarm.hour(), alarm.minute(), &settings.clock);
                text = short!("{}, {}", time.as_str(), say(say::repeats(alarm.days).1));
                (&DELETES_ALARM, "alarm.delete", Over { thing: text.as_str(), ..Over::default() })
            }
            Asks::Format => {
                let over = match &self.known.card {
                    Some(CardIs::InUse(card)) => {
                        text = all_of_it(card.kilobytes - card.free_kilobytes.min(card.kilobytes), language);
                        Over { thing: card.name.as_str(), words: text.as_str(), by: "" }
                    }
                    Some(CardIs::NotRead) => Over { thing: say(CARD), ..Over::default() },
                    _ => return to.view("card.format", &View::new(say(FORMAT), Content::Loading(say(READING)))),
                };
                return FORMATS.show("card.format", &over, selected, to, language);
            }
            Asks::Reset => {
                let over = Over { thing, words: say(ALL_BUT_CARD), by: "" };
                return RESETS.show("reset", &over, selected, to, language);
            }
            Asks::Wipe => {
                let has_no_card = self.known.card == Some(CardIs::None);
                let words = say(if has_no_card { ALL_WITHOUT_CARD } else { ALL_AND_CARD });
                return WIPES.show("wipe", &Over { thing, words, by: "" }, selected, to, language);
            }
            Asks::Usb => (&OPENS_USB, "lock.link", Over { thing: say(USB), words: say(WORKS_WHILE_LOCKED), by: "" }),
            Asks::Bluetooth => {
                (&OPENS_BLUETOOTH, "lock.link", Over { thing: say(BLUETOOTH), words: say(WORKS_WHILE_LOCKED), by: "" })
            }
            Asks::EraseAfterTen => {
                (&ERASES_AFTER_TEN, "lock.erase", Over { thing: say(CARD_AND_ALL), ..Over::default() })
            }
        };
        question.show(screen, &over, selected, to, language);
    }
}
