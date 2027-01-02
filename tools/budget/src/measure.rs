// SPDX-License-Identifier: GPL-3.0-only

//! What the firmware and its parts take, read from the programs that are linked.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::ops::Range;
use std::path::Path;

use oxiflipper_modules::guard;
use oxiflipper_pack::{
    Parts, TARGET, Workspace,
    built::{Function, MEMORY, Program},
    run,
    stack::{Depth, Stack},
};
use serde::{Deserialize, Serialize};

/// What the core puts on the stack before a handler runs: 26 words with the ones of the FPU, and one to align them.
const ENTRY: Depth = Depth { bytes: 27 * 4, is_open: false };
/// The place in the vector table of the first handler that is not for something that went wrong.
const FIRST_HANDLER: usize = 10;
/// The interrupt that all tasks run in, from `firmware/src/main.rs`.
const TASKS: &str = "LCD";
/// What `firmware/src/start.rs` does before any task runs. It gives what it made to `main`, which starts the tasks with it,
/// so none can run on top of it.
const START: &str = "::take_apart";
/// The same, and while it runs no interrupt comes either.
const ALONE: &str = "::make_first";
/// What a call of the card goes through when it waits, and the start of the stack that it is on, from
/// `firmware/src/fiber.rs`. The stack gets each call through a pointer.
const WAITS: &str = "::fiber::leave";
const CARD: &str = "::fiber::enter";
const CARD_STACK: &str = "::fiber::STACK";
/// What is on the stack for all that is short, from `firmware/src/errand.rs`, and what starts it there.
const ERRAND: &str = "::errand::Worker as ";
const ERRANDS: &str = "::stand::work";
const ERRAND_STACK: &str = "::errand::PLACE";
/// What starts plain code on a stack of so many words in the memory of its own work, from `firmware/src/stand.rs` and
/// `firmware/modules/src/known.rs`.
const OWN: [&str; 3] = ["::stand::Own<", "::stand::Stack<", "::known::OwnStack<"];
/// What is at the start of such a memory: what both sides know of it, and where a guard can begin.
const BEFORE_OWN: u64 = 32 + 28;
/// What lies below each of these stacks, for nobody.
const GUARD: u64 = 32;
/// What plain code goes through when it asks the card, which then waits, and what it waits for, from
/// `crates/ports/src/here.rs`. Each is on the same stack, and gets there through a pointer.
const ON_THE_WAY: [&str; 2] = ["::here::Here>::ask", "::here::Here>::stand"];
const WAITED_FOR: &str = "::here::Stand>::wait";
/// Where a call of a disk image goes on to the card, and what it goes to there, through a pointer. Both are from
/// `crates/ports/src/card/image.rs`.
const IMAGE: [(&str, &str); 3] = [("start", "open"), ("read", "read"), ("write", "write")];
/// What `crates/card` does with a card, which it never does with an image.
const CARD_ALONE: &str = "oxiflipper_card::";
/// How many urgencies there are above the tasks in `firmware/src/interrupts.rs` and `watch.rs`: signals, drivers,
/// pictures and the watch. An interrupt is only on top of what is less urgent, so there is one of each at the most.
const URGENCIES: usize = 4;
/// How many of the deepest tasks are shown with their way.
const DEEPEST: usize = 10;
/// What only a text between quotes needs, to know which letters nobody can see.
const QUOTES: &str = "unicode_data::grapheme_extend";

/// How many bytes of code each crate has in a program.
pub type Crates = BTreeMap<String, u64>;

/// The numbers of one build, in a form that a later one can be compared with.
#[derive(Serialize, Deserialize)]
pub struct Measure {
    pub image: Image,
    /// Of the firmware.
    pub crates: Crates,
    pub parts: BTreeMap<String, Part>,
}

/// The firmware, which is always there.
#[derive(Serialize, Deserialize)]
pub struct Image {
    pub flash: u64,
    /// Memory that is taken from the start on.
    pub memory: u64,
    pub stack: Layers,
    /// How much stack there is.
    pub room: u64,
    /// The stack that the card has for itself: the deepest way through it with the interrupts on top, and how much there
    /// is. Without a panic, which is not worth keeping so much for: where one finds no room, the record of the crash says
    /// that the stack ran over, and still who called whom.
    #[serde(default)]
    pub card: (Depth, u64),
    /// The same for the stack of the errands, with the deepest of all that plain code waits for.
    #[serde(default)]
    pub errands: (Depth, u64),
    /// The same for the work with the least to spare on a stack of its own.
    #[serde(default)]
    pub own: Option<(Depth, u64)>,
    /// How much there is for what comes and goes.
    pub arena: u64,
    /// The most that an `async` function or block keeps while it waits.
    pub future: u64,
    /// Whether it can write a text between quotes.
    #[serde(default)]
    pub quotes: bool,
    /// The places in its source that it can say.
    pub places: Vec<String>,
}

/// What is on the stack at the worst moment, the lowest first. That is while the tasks run, or before they do.
#[derive(Serialize, Deserialize)]
pub struct Layers {
    /// The start, which ends before any task runs.
    pub start: Depth,
    /// The part of it that no interrupt comes on top of.
    pub alone: Depth,
    /// What `main` still has while they run.
    pub main: Depth,
    /// With the interrupt that it runs in.
    pub task: Depth,
    /// Which function the deepest task is.
    pub task_name: String,
    pub interrupts: Depth,
    pub panic: Depth,
}

/// A part that comes from the card.
#[derive(Serialize, Deserialize)]
pub struct Part {
    /// What the loader needs for its code, its tables and its data.
    pub memory: u64,
    /// On top of who calls it.
    pub stack: Depth,
    /// What a work of it takes besides, while it goes on.
    pub work: u64,
    /// As of the firmware.
    #[serde(default)]
    pub own: Option<(Depth, u64)>,
    pub places: Vec<String>,
}

/// What was just built.
pub struct Programs {
    workspace: Workspace,
    parts: Parts,
}

impl Layers {
    pub fn all(&self) -> Depth {
        self.panic.on(self.interrupts.on(self.task.on(self.main).or(self.start)).or(self.alone))
    }
}

/// The ways through a program that end up deepest in its stack, the deepest first.
pub struct Ways {
    /// None for a program that does not say what is over when its tasks run, as an example does not.
    pub stack: Option<Depth>,
    /// None for a part, which is on the stack of the firmware.
    pub room: Option<u64>,
    /// Of the stack of the card, and how much there is. None for a part.
    pub card: Option<(Depth, u64)>,
    /// The same of the stack of the errands.
    pub errands: Option<(Depth, u64)>,
    /// The same of the stack that some work has in its own memory. Of a part it is without the firmware and its interrupts.
    pub own: Option<(Depth, u64)>,
    pub groups: Vec<(&'static str, Vec<Way>)>,
}

/// Each function on the way, with what it takes.
pub struct Way {
    pub bytes: u64,
    pub steps: Vec<(String, u64)>,
}

impl Programs {
    /// These are the builds of `cargo firmware` and `cargo modules`, so after them there is nothing to build.
    pub fn build() -> Result<Self, Box<dyn Error>> {
        let workspace = Workspace::find()?;
        run(workspace.firmware().arg("--target-dir").arg(workspace.root.join("target")))?;
        let parts = workspace.parts()?;
        Ok(Self { workspace, parts })
    }

    pub fn crates_of(&self, part: &str) -> Result<Crates, Box<dyn Error>> {
        let mut parts = self.parts.all.iter();
        let Some(found) = parts.find(|one| one.stem() == part && one.program.is_some()) else {
            let names: Vec<_> =
                self.parts.all.iter().filter(|one| one.program.is_some()).map(|part| part.stem()).collect();
            return Err(format!("there is no part {part}, only {}", names.join(", ")).into());
        };
        Ok(crates(&self.read(&self.workspace.described(found)?)?))
    }

    fn firmware(&self) -> Result<Program, Box<dyn Error>> {
        self.read(&self.workspace.root.join("target").join(TARGET).join("release/oxiflipper"))
    }

    fn read(&self, path: &Path) -> Result<Program, Box<dyn Error>> {
        Program::read(&fs::read(path)?, &self.workspace.root)
    }
}

impl Ways {
    /// Of the firmware, or of another program for the chip that is there already, such as a part in `target/modules/at-0`.
    pub fn of(other: Option<&Path>) -> Result<Self, Box<dyn Error>> {
        let root = Workspace::find()?.root;
        let program = match other {
            Some(file) => Program::read(&fs::read(file)?, &root)?,
            None => Programs::build()?.firmware()?,
        };
        let named = |way: &[(u64, u64)]| Way {
            bytes: taken(way),
            steps: way.iter().map(|(at, bytes)| (program.name_of(*at), *bytes)).collect(),
        };
        let all = |stack: &Stack, addresses: &[u64]| {
            addresses.iter().take(DEEPEST).map(|address| named(&stack.way(*address))).collect()
        };
        if program.free.is_none() {
            let stack = Stack::of(&program, is_panic);
            // The firmware calls a part through a pointer.
            let mut doors: Vec<u64> = program.functions.iter().map(|function| function.address).collect();
            doors.retain(|address| !stack.is_called(*address));
            doors.sort_by_key(|address| Reverse(stack.from(*address).bytes));
            return Ok(Self {
                stack: None,
                room: None,
                card: None,
                errands: None,
                own: own(&program, &stack, |depth| depth),
                groups: vec![("Into the part", all(&stack, &doors))],
            });
        }
        let stacks = Stacks::of(&program)?;
        Ok(Self {
            stack: has_start(&program).then(|| stacks.layers(&program).all()),
            room: Some(room(&program)?),
            card: Some(stacks.card(&program)),
            errands: Some(stacks.errands(&program)),
            own: stacks.own(&program, &program, &stacks.running),
            groups: vec![
                ("Before any task runs", all(&stacks.starting, &[stacks.main])),
                ("The same without interrupts", all(&stacks.alone, &[stacks.main])),
                ("Below the tasks", all(&stacks.running, &[stacks.main, stacks.tasks])),
                ("The deepest tasks", all(&stacks.running, &stacks.deepest_tasks)),
                ("The deepest interrupts", all(&stacks.running, &stacks.deepest_interrupts)),
                ("The deepest calls of the card, on its own stack", all(&stacks.running, &stacks.deepest_on_card)),
                ("The deepest errands, on their stack", all(&stacks.running, &stacks.deepest_errands)),
                ("The deepest work on a stack of its own", all(&stacks.running, &stacks.deepest_on_own)),
                ("The deepest that plain code waits for", all(&stacks.running, &stacks.deepest_waits)),
                ("The same for a disk image", stacks.deepest_of_images.iter().map(|way| named(way)).collect()),
            ],
        })
    }
}

impl Measure {
    pub fn of(programs: &Programs) -> Result<Self, Box<dyn Error>> {
        let firmware = programs.firmware()?;
        let stacks = Stacks::of(&firmware)?;
        let mut parts = BTreeMap::new();
        for part in &programs.parts.all {
            // A library for scripts goes in the memory of the script, and has no program.
            let Some(path) = &part.program else { continue };
            let program = programs.read(path)?;
            let stack = Stack::of(&program, is_panic);
            let deepest = Depth::deepest(program.functions.iter().map(|function| stack.from(function.address)));
            let (memory, own) = (part.image as u64 + u64::from(part.zeros), stacks.own(&firmware, &program, &stack));
            let part_of = Part { memory, stack: deepest, work: part.work.into(), own, places: program.places };
            parts.insert(part.stem().to_owned(), part_of);
        }
        Ok(Self { image: image(&firmware)?, crates: crates(&firmware), parts })
    }
}

fn image(program: &Program) -> Result<Image, Box<dyn Error>> {
    if !has_start(program) {
        return Err("the firmware has no start that is over when the tasks run".into());
    }
    let arena = program.arena.as_ref().ok_or("the firmware does not say where its arena is")?;
    let stacks = Stacks::of(program)?;
    Ok(Image {
        flash: program.flash,
        memory: free(program)?.start.saturating_sub(MEMORY),
        stack: stacks.layers(program),
        room: room(program)?,
        card: stacks.card(program),
        errands: stacks.errands(program),
        own: stacks.own(program, program, &stacks.running),
        arena: arena.end.saturating_sub(arena.start),
        future: program.largest_future,
        quotes: program.functions.iter().any(|function| function.name.contains(QUOTES)),
        places: program.places.clone(),
    })
}

fn free(program: &Program) -> Result<Range<u64>, &'static str> {
    program.free.clone().ok_or("the firmware does not say where its stack is")
}

/// How much stack there is.
fn room(program: &Program) -> Result<u64, Box<dyn Error>> {
    let free = free(program)?;
    Ok(free.end.saturating_sub(guard(free.start.try_into()?).end.into()))
}

fn crates(program: &Program) -> Crates {
    let mut crates = Crates::new();
    for function in &program.functions {
        *crates.entry(owner(function.file.as_deref())).or_default() += function.size;
    }
    crates
}

/// The folder of the crate that has this file, or where else it is from.
pub fn owner(file: Option<&str>) -> String {
    let own = file.filter(|file| !file.starts_with('/') && !file.starts_with("target/"));
    match (own.and_then(|file| file.split_once("/src/")), file) {
        // A package in firmware/parts has its source in another folder, so some have `..` in them.
        (Some((folder, _)), _) => folder.split('/').fold(String::new(), |above, name| match (name, &*above) {
            ("..", _) => above.rsplit_once('/').map_or("", |(above, _)| above).to_owned(),
            (_, "") => name.to_owned(),
            _ => format!("{above}/{name}"),
        }),
        // The compiler describes no helper of its own.
        (None, Some(file)) if file.contains("/.cargo/") || file.starts_with("target/") => {
            "other people's crates".into()
        }
        _ => "Rust itself".to_owned(),
    }
}

/// Nothing comes back from these, and the second has a stack of its own: see `firmware/src/crash.rs`.
fn is_end(function: &Function) -> bool {
    is_panic(function) || function.name == "DefaultHandler"
}

fn has_start(program: &Program) -> bool {
    program.functions.iter().any(is_start)
}

fn is_start(function: &Function) -> bool {
    function.name.ends_with(START)
}

fn is_alone(function: &Function) -> bool {
    function.name.ends_with(ALONE)
}

fn is_panic(function: &Function) -> bool {
    ["core::panicking::panic_fmt", "rust_begin_unwind"].iter().any(|name| function.name.ends_with(name))
}

/// How many bytes of stack this has, when it is work on one of its own.
fn has_own(name: &str) -> Option<u64> {
    let words = OWN.iter().find_map(|own| name.split_once(own)).filter(|_| name.contains("::run::<"))?.1;
    Some((words.split_once('>')?.0.parse::<u64>().ok()? * 4).saturating_sub(BEFORE_OWN + GUARD))
}

/// The work with the least to spare on a stack of its own: how deep it gets with all that `and` puts on it, and how much
/// there is.
fn own(program: &Program, stack: &Stack, and: impl Fn(Depth) -> Depth) -> Option<(Depth, u64)> {
    let named = program.functions.iter().filter_map(|function| Some((function.address, has_own(&function.name)?)));
    let all = named.map(|(address, most)| (and(stack.from(address)), most));
    all.max_by_key(|(takes, most)| takes.bytes as i64 - *most as i64)
}

fn taken(way: &[(u64, u64)]) -> u64 {
    way.iter().map(|(_, bytes)| bytes).sum()
}

/// For each place where an image goes on to the card the deepest way there, and on through the card. The deepest first.
fn of_images(program: &Program, stack: &Stack, calls: &[u64]) -> Vec<Vec<(u64, u64)>> {
    let find = |kind: &str, what: &str| {
        let ends = format!(" as {kind}>::{what}");
        let is_it = |function: &&Function| function.name.contains("::image::") && function.name.ends_with(&ends);
        program.functions.iter().find(is_it).map(|function| function.address)
    };
    let of_card = program.functions.iter().filter(|function| function.name.starts_with(CARD_ALONE));
    let of_card: Vec<_> = of_card.map(|function| function.address).collect();
    let way = |(image, card): &(&str, &str)| {
        let at = find("oxiflipper_storage::blocks::Blocks", image)?;
        let card = find("oxiflipper_ports::card::image::Lender", card)?;
        let way = calls.iter().filter_map(|call| stack.between(*call, at, &of_card)).max_by_key(|way| taken(way))?;
        Some([way, stack.way(card)].concat())
    };
    let mut ways: Vec<_> = IMAGE.iter().filter_map(way).collect();
    ways.sort_by_key(|way| Reverse(taken(way)));
    ways
}

/// Who is on the stack of the firmware, by address.
struct Stacks {
    /// With what can be called before the tasks run.
    starting: Stack,
    /// With what is called there while no interrupt comes.
    alone: Stack,
    /// Without what is over when they do.
    running: Stack,
    main: u64,
    tasks: u64,
    /// The deepest first.
    deepest_tasks: Vec<u64>,
    /// The ones that can be on top of a task, the deepest first.
    deepest_interrupts: Vec<u64>,
    /// What is on the stack of the card and not on this one, the deepest first.
    deepest_on_card: Vec<u64>,
    /// The same for the stack of the errands.
    deepest_errands: Vec<u64>,
    /// The same for what has a stack of its own.
    deepest_on_own: Vec<u64>,
    deepest_waits: Vec<u64>,
    /// The ways of those that are about a disk image, with a call of the card on top.
    deepest_of_images: Vec<Vec<(u64, u64)>>,
}

impl Stacks {
    fn of(program: &Program) -> Result<Self, Box<dyn Error>> {
        let tasks = program.functions.iter().find(|function| function.name == TASKS);
        let tasks = tasks.ok_or_else(|| format!("the firmware has no interrupt {TASKS} for its tasks"))?.address;
        let is_over = |function: &Function| is_start(function) || is_alone(function);
        let running = Stack::of(program, |function| is_end(function) || is_over(function));
        // The executor calls a task through a pointer, so a task is what nobody calls by its address.
        let is_task = |function: &&Function| {
            let is_called = running.is_called(function.address) || program.handlers.contains(&function.address);
            !is_called && !is_end(function) && !is_over(function)
        };
        let is_interrupt = |function: &&Function| {
            let is_handler = program.handlers.iter().skip(FIRST_HANDLER).any(|address| *address == function.address);
            is_handler && !is_end(function) && function.address != tasks
        };
        let sorted = |mut addresses: Vec<u64>| {
            addresses.sort_by_key(|address| Reverse(running.from(*address).bytes));
            addresses
        };
        let waits = program.functions.iter().find(|function| function.name.ends_with(WAITS)).map(|one| one.address);
        let (deepest_on_card, others) = program
            .functions
            .iter()
            .filter(is_task)
            .map(|task| task.address)
            .partition::<Vec<_>, _>(|task| waits.is_some_and(|waits| running.between(*task, waits, &[]).is_some()));
        let is_named = |address: &u64, part: &str| program.name_of(*address).contains(part);
        let (errands, others) = others.into_iter().partition::<Vec<_>, _>(|one| is_named(one, ERRAND));
        let is_on_own = |one: &u64| running.way(*one).iter().any(|(at, _)| has_own(&program.name_of(*at)).is_some());
        let (on_own, others) = others.into_iter().partition::<Vec<_>, _>(is_on_own);
        let (waits, tasks_alone) = others.into_iter().partition::<Vec<_>, _>(|one| is_named(one, WAITED_FOR));
        let (deepest_on_card, deepest_tasks) = (sorted(deepest_on_card), sorted(tasks_alone));
        let (deepest_errands, deepest_waits) = (sorted(errands), sorted(waits));
        let deepest_on_own = sorted(on_own);
        let deepest_of_images = of_images(program, &running, &deepest_on_card);
        let deepest_interrupts = sorted(program.functions.iter().filter(is_interrupt).map(|one| one.address).collect());
        let main = program.handlers.first().copied().unwrap_or_default();
        let starting = Stack::of(program, |function| is_end(function) || is_alone(function));
        let alone = Stack::of(program, |function| is_end(function) || is_start(function));
        Ok(Self {
            starting,
            alone,
            running,
            main,
            tasks,
            deepest_tasks,
            deepest_interrupts,
            deepest_on_card,
            deepest_errands,
            deepest_on_own,
            deepest_waits,
            deepest_of_images,
        })
    }

    fn layers(&self, program: &Program) -> Layers {
        let deepest = self.deepest_tasks.first().copied().unwrap_or_default();
        Layers {
            start: self.starting.from(self.main),
            alone: self.alone.from(self.main),
            main: self.running.from(self.main),
            task: self.running.from(deepest).on(self.running.from(self.tasks)).on(ENTRY),
            task_name: program.name_of(deepest),
            interrupts: self.interrupts(),
            panic: self.panic(program),
        }
    }

    /// The deepest that the stack of the card gets, and all of it.
    fn card(&self, program: &Program) -> (Depth, u64) {
        let enter = program.functions.iter().find(|function| function.name.ends_with(CARD));
        let stack = program.values.iter().find(|value| value.name.ends_with(CARD_STACK));
        let Some((enter, stack)) = enter.zip(stack) else { return (Depth::default(), 0) };
        let call = self.deepest_on_card.first().map(|address| self.running.from(*address)).unwrap_or_default();
        let image = self.deepest_of_images.first().map(|way| taken(way)).unwrap_or_default();
        let call = call.or(Depth { bytes: image, is_open: true });
        (self.interrupts().on(call).on(self.running.from(enter.address)), stack.size)
    }

    fn errands(&self, program: &Program) -> (Depth, u64) {
        let stack = program.values.iter().find(|value| value.name.ends_with(ERRAND_STACK));
        let errand = self.deepest_errands.first().map(|address| self.running.from(*address)).unwrap_or_default();
        stack.map_or((Depth::default(), 0), |stack| (self.standing(program, errand), stack.size - GUARD))
    }

    /// For a part, `program` is the firmware that it is loaded by.
    fn own(&self, program: &Program, of: &Program, stack: &Stack) -> Option<(Depth, u64)> {
        own(of, stack, |work| self.standing(program, work))
    }

    /// Plain code at its deepest, standing at the deepest that any waits for, as if one did both, with the interrupts.
    fn standing(&self, program: &Program, work: Depth) -> Depth {
        let ways = |name: &str| {
            let named = program.functions.iter().filter(|function| function.name.ends_with(name));
            Depth::deepest(named.map(|function| self.running.from(function.address)))
        };
        let work = ON_THE_WAY.iter().fold(work, |work, name| ways(name).on(work));
        let waits = self.deepest_waits.first().map(|address| self.running.from(*address)).unwrap_or_default();
        self.interrupts().on(waits.on(work)).on(ways(ERRANDS))
    }

    fn interrupts(&self) -> Depth {
        let interrupts = self.deepest_interrupts.iter().take(URGENCIES);
        interrupts.map(|address| self.running.from(*address).on(ENTRY)).fold(Depth::default(), |all, one| one.on(all))
    }

    fn panic(&self, program: &Program) -> Depth {
        let panics = program.functions.iter().filter(|function| is_panic(function));
        Depth::deepest(panics.map(|function| self.running.from(function.address)))
    }
}
