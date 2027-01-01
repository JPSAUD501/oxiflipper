// SPDX-License-Identifier: GPL-3.0-only

//! What a person and a program at the other end of the cable see.

use std::{
    future::pending,
    pin::pin,
    task::{Context, Poll, Waker},
};

use oxiflipper_console::{
    Arguments, Around, Command, Commands, Effect, Greeting, Hears, LONGEST_LINE, List, Next, Operation, Shell, Trust,
    Work, Wrong,
};

const STOPPED: &str = "the person pressed Back on the Flipper";
const LOCKED: &str = "the Flipper is locked";

/// Some that act as those of an area do.
#[derive(Default)]
struct Some {
    lamp: bool,
    mark: bool,
    wipes: usize,
}

enum Run {
    Count {
        next: u32,
        last: u32,
    },
    Lamp,
    Glow,
    Mark,
    Wipe,
    Stuck,
    Take {
        left: usize,
    },
    Say(String),
    Long(usize),
    /// A game on the card, with what was typed after its name.
    Card(String),
}

const COMMANDS: List = List::Both(&HERE, &List::ByName(Command::new("<game>", "", "A game on the card, by its name")));
const HERE: List = List::These(&[
    Command::new("count", "<last>", "Counts, one each second"),
    Command::new("lamp", "", "Has a light on until Ctrl+C").alone(),
    Command::new("mark", "", "Makes a mark"),
    Command::new("wipe", "", "Erases it all"),
    Command::new("stuck", "", "Has a light on, and waits for a chip that does not answer"),
    Command::new("take", "<bytes>", "Takes raw bytes"),
    Command::new("say", "<text>", "Says it").words(&["hello", "help me", "no"]),
    Command::new("long", "", "Has a long answer"),
    Command::new("deep", "", "Has its own commands").opens("[deep]", "It is dark\r\n"),
    Command::new("say", "", "Says where it is").within("[deep]"),
    Command::new("glow", "", "Leaves a light on").within("[deep]"),
]);

impl Commands for Some {
    type Run = Run;

    const LIST: &'static List = &COMMANDS;

    async fn start(&mut self, command: &Command, arguments: &mut Arguments<'_>) -> Result<Run, Wrong> {
        Ok(match (command.name, command.within) {
            ("count", _) => Run::Count { next: 1, last: arguments.number().ok_or(Wrong::Argument("count", "<last>"))? },
            ("lamp", _) => Run::Lamp,
            ("glow", _) => Run::Glow,
            ("mark", _) => Run::Mark,
            ("wipe", _) => Run::Wipe,
            ("stuck", _) => Run::Stuck,
            ("take", _) => Run::Take { left: arguments.number().ok_or(Wrong::Say("how many?"))? as usize },
            ("say", None) => Run::Say(arguments.rest().into()),
            ("long", _) => Run::Long(0),
            ("<game>", _) if arguments.rest().contains('/') => return Err(Wrong::Unknown),
            ("<game>", _) => Run::Card(arguments.rest().into()),
            _ => Run::Say("deep".into()),
        })
    }

    fn effect(run: &Run) -> Effect {
        match run {
            Run::Lamp | Run::Glow | Run::Mark | Run::Stuck | Run::Card(_) => Effect::Changes,
            Run::Take { .. } => Effect::Reads,
            Run::Wipe => Effect::Critical,
            _ => Effect::Open,
        }
    }

    fn needs_yes(run: &Run) -> Option<Operation> {
        matches!(run, Run::Wipe).then_some(Operation::DeviceWipe)
    }

    fn hears(run: &Run) -> Hears {
        match run {
            Run::Take { .. } => Hears::All,
            Run::Lamp => Hears::OnlyStop,
            _ => Hears::Stop,
        }
    }

    async fn next(&mut self, run: &mut Run, around: Around<'_, '_>) -> Next {
        let Around { now, heard, page } = around;
        match run {
            Run::Count { next, last } => {
                page.number((*next).into()).text("\r\n");
                *next += 1;
                if next > last { Next::Done } else { Next::At(now + 1_000) }
            }
            Run::Lamp => {
                self.lamp = true;
                Next::Listen
            }
            Run::Glow => {
                self.lamp = true;
                Next::Keeps
            }
            Run::Mark => {
                self.mark = true;
                Next::Done
            }
            Run::Wipe => {
                self.wipes += 1;
                Next::Done
            }
            Run::Stuck => {
                self.lamp = true;
                pending().await
            }
            Run::Take { left } => {
                let room = (*left).min(page.room());
                let taken = heard.take(&mut page.spare()[..room]);
                page.keep(taken);
                *left -= taken;
                if *left == 0 { Next::Done } else { Next::Listen }
            }
            Run::Say(text) => {
                page.text(text);
                Next::Done
            }
            Run::Card(line) => {
                let (name, rest) = line.split_once(' ').unwrap_or((line, ""));
                if !["snake", "say"].contains(&name) {
                    page.text(name);
                    return Next::Unknown;
                }
                page.text("plays ").text(name).text(" with ").text(rest);
                Next::Done
            }
            Run::Long(count) => {
                while page.room() > 0 {
                    page.raw(&[b'a' + (*count % 26) as u8]);
                    *count += 1;
                }
                if *count >= 100_000 { Next::Done } else { Next::More }
            }
        }
    }

    async fn stop(&mut self, _: &mut Run) {
        self.lamp = false;
    }

    async fn release(&mut self) {
        self.lamp = false;
    }
}

fn wait<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("nothing here waits"),
    }
}

/// The other end of the cable, and the clock.
struct Terminal {
    shell: Shell<Some>,
    commands: Some,
    now: u64,
    /// The last thing that the shell asked for.
    work: Work,
}

impl Terminal {
    fn open(trust: Trust) -> Self {
        let mut terminal = Self { shell: Shell::new(), commands: Some::default(), now: 1_000, work: Work::Again };
        terminal.shell.open(Greeting { drawing: "~o~\r\n", firmware: "Oxiflipper 1" }, trust, terminal.now);
        terminal
    }

    /// One that is ready for a command.
    fn ready() -> Self {
        let mut terminal = Self::open(Trust::Yes);
        terminal.after(100);
        terminal
    }

    fn see(&mut self) -> String {
        let mut seen = Vec::new();
        loop {
            self.work = wait(self.shell.work(&mut self.commands, self.now));
            // A packet is this long, and a piece ends anywhere in it.
            let mut packet = [0; 61];
            loop {
                let count = self.shell.take(&mut packet);
                if count == 0 {
                    break;
                }
                seen.extend_from_slice(&packet[..count]);
            }
            if self.work != Work::Again {
                return String::from_utf8(seen).expect("text");
            }
        }
    }

    fn after(&mut self, time: u64) -> String {
        self.now += time;
        self.see()
    }

    fn types(&mut self, text: &str) -> String {
        let mut left = text.as_bytes();
        let mut seen = String::new();
        while !left.is_empty() {
            let taken = self.shell.feed(&left[..left.len().min(64)]);
            left = &left[taken..];
            let more = self.see();
            assert!(taken > 0 || !more.is_empty(), "it hangs");
            seen += &more;
        }
        seen
    }
}

#[test]
fn a_program_finds_the_prompt_and_opens_a_session() {
    let mut terminal = Terminal::open(Trust::Asks);
    assert_eq!(terminal.see(), "");
    let greeting = terminal.after(100);
    // qFlipper waits for a blank line and the prompt, then for the echo of what it sends.
    assert!(greeting.ends_with("\r\n\r\n>: "), "{greeting:?}");
    assert_eq!(terminal.types("start_rpc_session\r\x04\x03"), "start_rpc_session\r\n");
    assert_eq!(terminal.work, Work::OpenSession);
    let mut left = [0; 8];
    assert_eq!(terminal.shell.left(&mut left), 2);
    assert_eq!(left[..2], [4, 3]);
    assert_eq!(terminal.shell.feed(b"for the session"), 0);

    // Most programs wait for the echo first.
    terminal.shell.session_ended();
    assert_eq!(terminal.see(), "\r\n>: ");
    assert_eq!(terminal.shell.feed(b"start_rpc_session\r"), 18);
    let mut packet = [0; 64];
    let mut length = 0;
    while !packet[..length].ends_with(b"\n") {
        assert_eq!(wait(terminal.shell.work(&mut terminal.commands, terminal.now)), Work::Again);
        length = terminal.shell.take(&mut packet);
    }
    assert_eq!([&[4, 8][..], &[3, 0x2a], &[0]].map(|packet| terminal.shell.feed(packet)), [2, 2, 1]);
    terminal.see();
    assert_eq!(terminal.work, Work::OpenSession);
    assert_eq!(terminal.shell.left(&mut left), 5);
    assert_eq!(left[..5], [4, 8, 3, 0x2a, 0]);

    terminal.shell.session_ended();
    assert_eq!(terminal.see(), "\r\n>: ");
    assert_eq!(terminal.types("count 1\r"), "count 1\r\n1\r\n\r\n>: ");

    terminal.types("start_rpc_session\r");
    terminal.shell.refuse_session("both places are taken");
    assert_eq!(terminal.see(), "Session start error: both places are taken\r\n\r\n>: ");
}

#[test]
fn an_answer_has_any_length_and_ctrl_c_ends_it() {
    let mut terminal = Terminal::ready();
    let seen = terminal.types("long\r");
    let answer = seen.strip_prefix("long\r\n").and_then(|seen| seen.strip_suffix("\r\n>: ")).expect("both ends");
    assert!(answer.len() >= 100_000);
    assert!(answer.bytes().enumerate().all(|(at, byte)| byte == b'a' + (at % 26) as u8));

    assert_eq!(terminal.types("count 5\r"), "count 5\r\n1\r\n");
    assert_eq!(terminal.after(999), "");
    assert_eq!(terminal.after(1), "2\r\n");
    // What was typed after it is a line of its own.
    assert_eq!(terminal.types("lost\x03say hello\r"), "\r\n>: say hello\r\nhello\r\n>: ");
}

#[test]
fn a_command_that_ends_only_with_ctrl_c_always_hears_it() {
    let mut terminal = Terminal::ready();
    terminal.types("lamp\r");
    assert!(terminal.commands.lamp);
    terminal.types(&"x".repeat(1_000));
    assert_eq!(terminal.types("\x03"), "\r\n>: ");
    assert!(!terminal.commands.lamp);

    // A script can send both at once.
    assert_eq!(terminal.types("lamp\r\x03"), "lamp\r\n\r\n>: ");
    assert!(!terminal.commands.lamp);

    // It goes off too when the cable comes out.
    terminal.types("lamp\r");
    wait(terminal.shell.close(&mut terminal.commands, terminal.now, &mut || {}));
    assert!(!terminal.commands.lamp);
}

#[test]
fn a_command_that_is_dropped_where_it_waits_is_stopped() {
    let dropped = || {
        let mut terminal = Terminal::ready();
        terminal.shell.feed(b"stuck\r");
        let waits = |terminal: &mut Terminal| {
            let work = pin!(terminal.shell.work(&mut terminal.commands, terminal.now));
            work.poll(&mut Context::from_waker(Waker::noop())).is_pending()
        };
        while !waits(&mut terminal) {
            terminal.shell.take(&mut [0; 64]);
        }
        assert!(terminal.commands.lamp);
        assert_eq!(terminal.shell.acts(), Some(Effect::Changes));
        terminal
    };
    let mut terminal = dropped();
    terminal.shell.stop(terminal.now);
    assert!(terminal.see().contains(STOPPED));
    assert!(!terminal.commands.lamp);
    assert_eq!(terminal.types("say no\r"), "say no\r\nno\r\n>: ");

    let mut terminal = dropped();
    wait(terminal.shell.close(&mut terminal.commands, terminal.now, &mut || {}));
    assert!(!terminal.commands.lamp);

    // Nobody knows how far it came, so it does not go on.
    let mut terminal = dropped();
    assert_eq!(terminal.see(), "\r\n>: ");
    assert!(!terminal.commands.lamp);
}

#[test]
fn a_script_can_send_a_line_and_leave() {
    // However far it came until then.
    for rounds in 0..4 {
        let mut terminal = Terminal::ready();
        assert_eq!(terminal.shell.feed(b"mark\r"), 5);
        for _ in 0..rounds {
            wait(terminal.shell.work(&mut terminal.commands, terminal.now));
        }
        let was_done = terminal.commands.mark;
        let mut is_told = false;
        wait(terminal.shell.close(&mut terminal.commands, terminal.now, &mut || is_told = true));
        assert!(terminal.commands.mark, "after {rounds} rounds");
        assert!(is_told || was_done, "after {rounds} rounds nobody sees it");
    }
}

/// Nobody reads the first one any more, and the second one is still wanted.
#[test]
fn a_line_after_one_that_only_reads_is_still_done() {
    for first in ["long", "count 100", "help"] {
        for rounds in 0..12 {
            let mut terminal = Terminal::ready();
            terminal.shell.feed(format!("{first}\rmark\r").as_bytes());
            for _ in 0..rounds {
                wait(terminal.shell.work(&mut terminal.commands, terminal.now));
                terminal.shell.take(&mut [0; 64]);
            }
            assert_eq!(wait(terminal.shell.close(&mut terminal.commands, terminal.now, &mut || {})), None);
            assert!(terminal.commands.mark, "{first} after {rounds} rounds");
        }
    }
}

#[test]
fn back_stops_the_last_line_of_a_script_that_left() {
    let mut terminal = Terminal::ready();
    terminal.shell.feed(b"stuck\rmark\r");
    let mut is_told = false;
    {
        let mut acts = || is_told = true;
        let close = pin!(terminal.shell.close(&mut terminal.commands, terminal.now, &mut acts));
        assert!(close.poll(&mut Context::from_waker(Waker::noop())).is_pending());
    }
    assert!(is_told && terminal.commands.lamp);
    terminal.shell.stop(terminal.now);
    wait(terminal.shell.close(&mut terminal.commands, terminal.now, &mut || {}));
    assert!(!terminal.commands.lamp && !terminal.commands.mark);
}

#[test]
fn a_command_can_take_every_byte() {
    let mut terminal = Terminal::ready();
    let raw: String = "\n\x03\x1b[A\r".repeat(100);
    let seen = terminal.types(&format!("take {}\r{raw}count 1\r", raw.len()));
    assert_eq!(seen, format!("take {}\r\n{raw}\r\n>: count 1\r\n1\r\n\r\n>: ", raw.len()));
}

#[test]
fn the_rest_of_what_a_stopped_command_took_is_no_line() {
    let mut terminal = Terminal::ready();
    terminal.types("take 1000\rsome of it");
    terminal.shell.stop(terminal.now);
    assert_eq!(terminal.see(), "");
    // Who sends it goes on, and knows nothing of Back.
    for _ in 0..3 {
        assert_eq!(terminal.shell.feed(b"\rcount 1\r\x03"), 10);
        assert_eq!(terminal.after(400), "");
    }
    let seen = terminal.after(500);
    assert!(seen.contains(STOPPED) && seen.ends_with("\r\n>: "), "{seen:?}");
    assert_eq!(terminal.types("count 1\r"), "count 1\r\n1\r\n\r\n>: ");
}

#[test]
fn the_person_is_asked_once() {
    let mut terminal = Terminal::open(Trust::Asks);
    terminal.after(100);
    // What the device is needs no answer.
    assert_eq!(terminal.types("count 1\r"), "count 1\r\n1\r\n\r\n>: ");
    terminal.types("lamp\r");
    assert_eq!(terminal.work, Work::Ask(Effect::Changes));
    assert_eq!(terminal.see(), "");
    assert!(!terminal.commands.lamp);
    terminal.shell.decide(Trust::Yes);
    terminal.see();
    assert!(terminal.commands.lamp);
    terminal.types("\x03lamp\r");
    assert!(terminal.commands.lamp);

    // Back on the device.
    terminal.shell.stop(terminal.now);
    assert!(terminal.see().contains(STOPPED));
    assert!(terminal.types("lamp\r").contains(STOPPED));
    assert!(!terminal.commands.lamp);
    assert_eq!(terminal.types("count 1\r"), "count 1\r\n1\r\n\r\n>: ");
    terminal.after(10_000);
    terminal.types("lamp\r");
    assert!(terminal.commands.lamp);
}

#[test]
fn a_question_that_nobody_answers_goes_away() {
    for (answer, says) in [(None, "nobody answered"), (Some(Trust::No), "not allowed")] {
        let mut terminal = Terminal::open(Trust::Asks);
        terminal.after(100);
        terminal.types("lamp\r");
        let mut seen = String::new();
        if let Some(answer) = answer {
            terminal.shell.decide(answer);
        } else {
            seen += &terminal.after(60_000);
            assert_eq!(terminal.work, Work::AskNoMore);
        }
        seen += &terminal.see();
        assert!(seen.contains(says), "{seen:?}");
        assert!(terminal.types("lamp\r").contains(says));
        assert!(!terminal.commands.lamp);
    }

    let mut terminal = Terminal::open(Trust::Asks);
    terminal.after(100);
    terminal.types("lamp\r");
    terminal.types("\x03");
    assert_eq!(terminal.work, Work::AskNoMore);
    // It was not an answer.
    terminal.types("lamp\r");
    assert_eq!(terminal.work, Work::Ask(Effect::Changes));
}

#[test]
fn what_erases_asks_each_time_and_its_answer_is_for_nothing_else() {
    let mut terminal = Terminal::ready();
    for (answer, wipes) in [(Trust::Yes, 1), (Trust::No, 1), (Trust::Yes, 2)] {
        terminal.types("wipe\r");
        assert_eq!(terminal.work, Work::AskFor(Operation::DeviceWipe));
        terminal.shell.decide(answer);
        terminal.see();
        assert_eq!(terminal.commands.wipes, wipes);
    }
    terminal.types("wipe\r");
    terminal.after(60_000);
    assert_eq!((terminal.work, terminal.shell.trust()), (Work::AskNoMore, Trust::Yes));

    let mut terminal = Terminal::open(Trust::Asks);
    terminal.after(100);
    terminal.types("wipe\r");
    terminal.shell.decide(Trust::Yes);
    terminal.see();
    assert_eq!((terminal.commands.wipes, terminal.shell.trust()), (1, Trust::Asks));
}

#[test]
fn some_commands_wait_until_the_app_is_closed() {
    let mut terminal = Terminal::ready();
    terminal.shell.set_app(true);
    assert!(terminal.types("lamp\r").contains("cannot be run while an application is open"));
    assert!(terminal.types("say no\r").contains("\r\nno\r\n"));
}

#[test]
fn a_name_that_is_no_command_can_be_on_the_card() {
    let mut terminal = Terminal::ready();
    assert_eq!(terminal.types("snake level 3\r"), "snake level 3\r\nplays snake with level 3\r\n>: ");
    // What the device has itself wins.
    assert_eq!(terminal.types("say no\r"), "say no\r\nno\r\n>: ");
    assert!(terminal.types("mork 1\r").contains("could not find command `mork`, did you mean `mark`?"));
    assert!(terminal.types("games/snake\r").contains("could not find command `games/snake`"));
    let help = terminal.types("help\r");
    assert!(help.contains("stuck") && help.contains("A game on the card, by its name\r\n`help <command>`"), "{help}");
    // An inner command line has only its own.
    assert!(terminal.types("deep\rsnake\r").contains("could not find command `snake`"));

    let mut terminal = Terminal::open(Trust::Asks);
    terminal.after(100);
    terminal.types("snake\r");
    assert_eq!(terminal.work, Work::Ask(Effect::Changes));
    terminal.shell.decide(Trust::No);
    assert!(!terminal.see().contains("plays"));
}

#[test]
fn an_inner_command_line_has_its_own_commands() {
    let mut terminal = Terminal::ready();
    assert_eq!(terminal.types("deep\r"), "deep\r\nIt is dark\r\n\r\n[deep]>: ");
    assert_eq!(terminal.types("say it\r"), "say it\r\ndeep\r\n[deep]>: ");
    assert!(terminal.types("count 1\r").contains("could not find command"));
    let help = terminal.types("help\r");
    assert!(help.contains("exit") && help.contains("Says where it is") && !help.contains("Counts"));
    assert_eq!(terminal.types("exit\r"), "exit\r\n\r\n>: ");
    assert!(terminal.types("exit\r").contains("could not find command"));
}

#[test]
fn what_a_command_leaves_on_goes_off_with_whoever_wanted_it() {
    let glows = || {
        let mut terminal = Terminal::ready();
        terminal.types("deep\rglow\r");
        assert_eq!((terminal.commands.lamp, terminal.shell.acts()), (true, Some(Effect::Changes)));
        terminal
    };
    let ends: [&dyn Fn(&mut Terminal); 3] = [
        &|terminal| _ = terminal.types("exit\r"),
        &|terminal| {
            terminal.shell.stop(terminal.now);
            terminal.see();
        },
        &|terminal| _ = wait(terminal.shell.close(&mut terminal.commands, terminal.now, &mut || {})),
    ];
    for end in ends {
        let mut terminal = glows();
        end(&mut terminal);
        assert_eq!((terminal.commands.lamp, terminal.shell.acts()), (false, None));
    }
}

#[test]
fn a_line_can_have_letters_of_any_length() {
    let mut terminal = Terminal::ready();
    assert_eq!(terminal.types("say pão"), "say pão");
    assert_eq!(terminal.types("\x1b[D\x7f"), "\x1b[1D\x1b[1Do\x1b[0K\x1b[1D");
    assert_eq!(terminal.types("é\r"), "\x1b[4hé\x1b[4l\r\npéo\r\n>: ");
    // The key for it takes away what is under the cursor.
    terminal.types("say não");
    assert_eq!(terminal.types("\x1b[D\x1b[D\x1b[3~"), "\x1b[1D\x1b[1Do\x1b[0K\x1b[1D");
    assert_eq!(terminal.types("\r"), "\r\nno\r\n>: ");
}

#[test]
fn a_line_of_a_terminal_ends_in_three_ways() {
    let mut terminal = Terminal::ready();
    for end in ["\r", "\n", "\r\n"] {
        assert_eq!(terminal.types(&format!("say 1{end}say 2{end}")), "say 1\r\n1\r\n>: say 2\r\n2\r\n>: ");
    }
}

#[test]
fn a_line_that_is_too_long_is_not_run_in_part() {
    let mut terminal = Terminal::ready();
    let longest = format!("say {}", "x".repeat(LONGEST_LINE - 4));
    let seen = terminal.types(&format!("{longest}\r"));
    assert_eq!(seen, format!("{longest}\r\n{}\r\n>: ", &longest[4..]));
    let seen = terminal.types(&format!("{longest}y\r"));
    assert!(seen.contains("\x07") && seen.contains("longer than 1024 bytes"), "{seen:?}");
    // Not once the person took some of it away.
    let seen = terminal.types(&format!("{longest}y\x7f\x7f\r"));
    assert!(seen.ends_with(&format!("\r\n{}\r\n>: ", &longest[4..LONGEST_LINE - 2])), "{seen:?}");
}

#[test]
fn the_lines_that_were_typed_outlive_the_cable() {
    let mut terminal = Terminal::ready();
    terminal.types("say 1\rsay 2\rsay 1\r");
    wait(terminal.shell.close(&mut terminal.commands, terminal.now, &mut || {}));
    terminal.shell.open(Greeting::default(), Trust::Yes, terminal.now);
    terminal.after(100);
    terminal.types("say 3");
    assert_eq!(terminal.types("\x1b[A"), "\x1b[1G>: say 1\x1b[0K");
    assert_eq!(terminal.types("\x1b[A\x1b[A"), "\x1b[1G>: say 2\x1b[0K");
    // What was being typed is still there.
    terminal.types("\x1b[B");
    assert_eq!(terminal.types("\x1b[B\r"), "\x1b[1G>: say 3\x1b[0K\r\n3\r\n>: ");
}

#[test]
fn tab_knows_what_goes_after_a_command() {
    let mut terminal = Terminal::ready();
    assert_eq!(terminal.types("sa\t"), "sa\x1b[4Gsay\x1b[0K");
    assert_eq!(terminal.types(" n\t\r"), " n\x1b[4Gsay no\x1b[0K\r\nno\r\n>: ");
    let menu = terminal.types("say h\t");
    assert!(menu.contains("\x1b[7mhello") && menu.contains("help me"));
    // The next one, then into the line, then run.
    assert!(terminal.types("\t\r\r").ends_with("\r\nhelp me\r\n>: "));
}

#[test]
fn a_locked_device_answers_only_what_it_is() {
    let mut terminal = Terminal::ready();
    terminal.types("lamp\r");
    terminal.shell.set_locked(true);
    assert!(terminal.see().contains(LOCKED));
    assert!(!terminal.commands.lamp);
    for command in ["take 3\r", "mark\r", "wipe\r"] {
        assert!(terminal.types(command).contains(LOCKED), "{command}");
    }
    assert!(!terminal.commands.mark);
    assert_eq!(terminal.types("count 2\r"), "count 2\r\n1\r\n");
    terminal.shell.set_locked(true);
    assert_eq!(terminal.after(1_000), "2\r\n\r\n>: ");

    // The yes was for as long as the cable is in.
    terminal.shell.set_locked(false);
    terminal.types("mark\r");
    assert!(terminal.commands.mark);

    let mut terminal = Terminal::open(Trust::Asks);
    terminal.after(100);
    terminal.types("mark\r");
    assert_eq!(terminal.work, Work::Ask(Effect::Changes));
    terminal.shell.set_locked(true);
    assert_eq!(wait(terminal.shell.work(&mut terminal.commands, terminal.now)), Work::AskNoMore);
    // It came too late.
    terminal.shell.decide(Trust::Yes);
    assert!(terminal.see().contains(LOCKED));
    assert!(!terminal.commands.mark);
}
