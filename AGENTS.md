# Oxiflipper

Oxiflipper is a firmware for the Flipper Zero, written from scratch in Rust. It takes [Momentum](https://github.com/Next-Flip/Momentum-Firmware) as its reference for what a Flipper can do, and aims to match it or do better, in features and in how it feels to use.

Read these instructions as good defaults. If one fights the task in front of you, say so plainly and get a person's yes before you break it.

## What Oxiflipper holds to

- **Parity in what a person can do, not in code.** Momentum's behavior is the reference. Its architecture is not. A feature is done when someone who used it there finds nothing missing here ([Parity](docs/product/parity.md)).
- **The task comes before the technology.** A person wants to copy a card or open the gate, not to pick a protocol. Each screen says what is happening, what to do next, and nothing else ([Interface](docs/design/interface.md)).
- **It never surprises the hardware.** The device does not transmit, erase or write a card unless the person asked for that, on this screen, just now. An agent that the person paired, on the device, acts for that person, and may transmit, erase and write without a question each time. The display shows that it is acting, and Back stops it at once.
- **It always answers.** A key gets a response at once, whatever the radio is doing. An action that takes time shows that it is running and can be stopped with Back.
- **A person's files are theirs.** Oxiflipper reads and writes the file formats the Flipper already has, so a card works in both firmwares and nobody is locked in.
- **Correct by construction.** Types, exhaustive matches and ownership of the peripherals rule out the mistake where they can. What they cannot rule out is tested against captures.
- **Honest about what it is.** Unofficial, and clear about what does not work yet. Nothing claims to have worked without checking.

### Non-goals

- **Running `.fap` apps made for other firmwares.** That takes thousands of C functions with the shape of the old system. The apps that Momentum ships are rewritten, all of them, on a platform of our own. A person can reopen this decision; a change cannot do it in passing.
- **A line-by-line translation.** C written in Rust keeps the problems of C.
- **Other hardware.** The Flipper Zero, hardware target `f7`, and nothing else.

## Terminology

- **Flipper** or **device**: the Flipper Zero in the person's hand.
- **Upstream**: Momentum, at the revision in [`scripts/reference.sh`](scripts/reference.sh). We read it and never write to it.
- **Radio stack**: ST's closed Bluetooth binary, which runs on the chip's second core.
- **Frame**: one full picture of the display. **Screen**: what the person is looking at.
- **Capture**: a recorded signal or card dump used to test a protocol.
- **Paired agent**: a program that works for the person through a link, such as an assistant on their computer, and that the person accepted on the device.
- **Key**: one of the six buttons, always by its name: Up, Down, Left, Right, OK, Back.

## Ways to hurt someone

1. **Flashing a real device.** Never write to a Flipper unless the person asked for that, for that device, in this task. Theirs may be in daily use with another firmware. Building needs no device.
2. **Writing where there is no way back.** Never write the option bytes, the one-time memory or the secure keys that come with the device. The option bytes hold what lets it be recovered with a key, and the keys cannot be made again ([Hardware](docs/architecture/hardware.md#the-way-back)). The radio stack is only ever written by an update that the person confirmed on that screen, and by nothing at all until the first tests on a device are done.
3. **Transmitting.** A transmission can open a neighbor's gate or break the law where the person lives. No test, demo or script starts one by itself.
4. **Killing by pattern.** Never `pkill -f`, or kill a process you found by matching a name or a path. The machine runs other agents. Kill only a process you started and whose id you kept.
5. **Contacting upstream.** Momentum does not accept contributions made with AI. Open nothing there: no issue, pull request, comment or patch.

## Hit every surface

The most common defect is a change that works where it was tried and is missing everywhere else. Before you call something done, walk this list:

- **Both languages.** English and Brazilian Portuguese, as [`Both`](crates/ui/src/words.rs) of them. A sentence is translated whole, and has to fit whole in portrait too.
- **Both ways to hold it.** Landscape and portrait, with the keys turned to match. A `View` gives both, and the picture proves it.
- **The way back.** Back leaves every screen, and stops what the screen started.
- **Nothing there, too much there, and gone wrong.** An empty list, a list longer than the display, a missing SD card, a card pulled out halfway.
- **Simulator and firmware.** What a person sees lives in `areas` and `crates/ui`, so both get it. An area that is only `begun` is not in the firmware.
- **Files.** What one firmware saves, the other opens.

## Verifying

CI runs these on every pull request. Each works from the root, and none needs a device:

```sh
scripts/ledger.py check                         # the parity ledger is sound
cargo fmt --check
cargo clippy --all-targets -- --deny warnings   # everything but the firmware
cargo test
cargo firmware-lint                             # clippy for the chip
cargo device-lint                               # the same, for the crates that run there: a new one joins the list in .cargo/config.toml
cargo firmware                                  # links only if it fits beside the radio stack
cargo budget                                    # what it takes, and that no part from the card is too large
cargo budget --whole --since firmware/whole.json    # that the finished firmware did not grow
cargo modules --example module_test             # what is loaded from the card, and a firmware that loads it
cargo cut --example theme_test                  # a piece of the firmware that is on the card, and the firmware without it
cargo screens && cargo gallery && cargo brand   # must leave no difference in git
cargo dolphin                                   # the same, for the dolphin that moves and its theme
cargo protocol                                  # the same, for the types made from the .proto files
```

- **A change someone can see** is looked at. Run `cargo screens` and open the images in `docs/screens`, in both languages and both ways to hold it. Add a new screen to the `scenes` of its area. When a piece of the design system changes, run `cargo gallery` and look at [its sheets](docs/design/gallery) whole: a change to one piece reaches every screen.
- **What moves, or answers a key,** is looked at as a [film](crates/simulator/films/README.md). `cargo film gate films` plays a script of keys through the real shell, and says how long each key waited.
- **"It compiles" says nothing about the hardware.** When a change touches a pin, a clock, a bus or a radio and was not tried on a device, say so in the pull request.
- **Size counts.** Say in the pull request how much a new dependency or protocol added to the firmware. `cargo budget` says what each crate takes, and the summary of the CI job says what changed since main.

## Reading upstream

`scripts/reference.sh` puts Momentum's source in `.reference/momentum`, outside git.

1. Find what the person sees and what the hardware needs: timings, tolerances, register values, file fields.
2. Write down what is true of the world, such as the length of a pulse, and not how the C code is organized.
3. Design it here from that. Look for what upstream does badly, and do it better.
4. Prove it with the same captures: what upstream decodes, we decode to the same values.

A number whose reason is not obvious says where it comes from. Upstream is GPL 3.0, as we are, so code that follows its source closely keeps its authors' notice.

## Tests

Test behavior that can break. Proof that a fix works belongs in the pull request, and it is not automatically a test to keep. No new test is a valid outcome.

- **Worth it:** protocols against captures, in both directions; file formats, with files the other firmware wrote; state that depends on order or time.
- **Never test** what the types guarantee, trivial mappers, the wording of a text, that a mock was called, or that something removed stays removed.
- **On the computer.** Logic that needs a device to be tested is in the wrong crate.
- **No sleeping and no retries.** Time comes in as a value.

## Pull requests

- Push or open a pull request only when the person you work for asked for one.
- One problem per pull request, with everything it needs: code, both languages, screens and docs.
- The title has a conventional-commit prefix and says what changed for the person using it: `feat(infrared): a remote learns a whole panel in one go`.
- The body gives the problem in a sentence or two, how it was solved, and what you ran and saw. Say what you could not check, and always whether it ran on a device.

## Documentation

Most code changes need no change to the docs. Agents can read the code. But when a change makes a document wrong, it corrects that text in the same pull request.

- **What belongs.** A decision and its reason, a constraint that spans crates, a trap of the hardware that is hard to see from the source.
- **What does not.** A tour of a feature, a list of fields or functions, a summary of a pull request. What can drift will drift.
- **A decision lives in the page of its topic.** When it changes, rewrite the text. Never append a second account next to the old one.
- **Never present an assumption as a fact.** About hardware, say where it comes from: **Verified** on a device, **Read** in upstream or a datasheet, or **Assumed**.
- Write in English, in plain words. Do not commit plans, scratch notes or research dumps: work to do is an issue.

## Where code lives

- `crates/design` - the design system: letters, icons, every piece of a screen, what a touch of a key means, and the signals of light, vibration and sound. No dependencies but `crates/stays` and `crates/quick`, its innermost loops, which the firmware makes quick and not small.
- `areas/*` - one crate for each thing that a person uses the device for, with its screens, its words, its settings and what a program can ask of it. No hardware ([How to add one](docs/architecture/areas.md)).
- `crates/catalog` - the registry: one line for each area.
- `crates/ui` - what an area is, and the shell they all run in: keys and time go in, frames, signals and work to do come out. It knows no hardware.
- `crates/gallery` - the pieces at work with made-up things, for what no real screen uses yet. When a real screen covers a piece, its made-up one goes.
- `crates/simulator` - draws on a computer, with the same code: `docs/screens`, `docs/design/gallery` and `assets/brand`.
- `protocols/*` - one crate per family of protocols, with its codes and its files. No screens, no hardware, no waiting. `protocols/infrared` is the first, and shows the shape.
- `apps/*` - one crate per external app, on `crates/kit` and nothing of the firmware ([Apps](docs/architecture/apps.md)).
- `crates/*`, the others - what protocols, screens and the firmware share. Each says what it is for at the top of its `lib.rs`.
- `tools/*` - programs for a computer: `oxi`, with which a person or an agent uses a Flipper, and those for whoever works here, such as the oracle, which asks Momentum's own C.
- `firmware` - the device: display, keys, and the program that joins them to the UI. The only crate that knows the chip.
- `scripts` - what is not Rust.

New logic starts in a crate of its own that builds on a computer, and `firmware` gives it the hardware ([Architecture](docs/architecture/overview.md)).

### Read first

| Area | Page |
| --- | --- |
| How the pieces fit, and what was decided | [Architecture](docs/architecture/overview.md) |
| A new area, or a new screen in one | [Areas](docs/architecture/areas.md) |
| Pins, buses, memory, recovery | [Hardware](docs/architecture/hardware.md) |
| What agents, phones and computers can do | [Agents](docs/architecture/agents.md) |
| An external app | [Apps](docs/architecture/apps.md) |
| Any screen, text, sound or light | [Interface](docs/design/interface.md) |
| Name, mark, colors | [Brand](docs/design/brand.md) |
| What to build, and what "done" means | [Parity](docs/product/parity.md) |

## Taste

- **Fix the cause.** No workaround that leaves the underlying problem in place, and no machinery kept only because it is there.
- **Make the wrong state impossible to write.** An enum over flags, a type that owns its pin over a comment that asks for care.
- **`unsafe` only in `firmware`,** in the smallest block, with a `SAFETY` comment that says why it holds. `crates/*` forbid it.
- **No panic in reach of a person.** `unwrap` is denied. An error is a value until someone can act on it, and then it is a sentence. A failure at startup that leaves nothing to show may stop the device.
- **No heap** until something cannot be done without it. Buffers have a size, and running out has an answer.
- **Never block the executor** for longer than a frame. Timing that cannot wait goes to a peripheral or an interrupt.
- **A dependency earns its bytes.** Prefer what Embassy already has.
- **Default to no comment.** Write one for a constraint, a quirk of the hardware or an invariant the code cannot show.
