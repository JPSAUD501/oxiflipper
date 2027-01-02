# Waiting

Everything here waits: for a key, the card, a radio, a person. There are two ways to write that down, and each thing has one that fits it.

**What waits for several things at once is a future.** A radio driver, a job that listens for a card and for Back, a screen that hears what comes: `select` says it, an interrupt wakes it, and dropping it ends it at once. That is what Embassy is for.

**What goes step after step is plain code on a stack.** It opens a file, reads it, writes another one, and there is never more than one thing to wait for. As `async` functions that call each other, the code of each of them is there as often as somebody waits for it, and the memory of the deepest one in the place of each. As plain functions, putting a part back went from 10,864 bytes to less than half (January 2027). Such code gets a [`Stand`](../../crates/ports/src/here.rs). It waits with `here.wait(future)`, and asks the card with [`PlainFiles`](../../crates/ports/src/card/plain.rs), whose calls look like those of any file. Who has the card itself, such as what reads a part, does [several calls in one go](../../firmware/src/from_card.rs), on the stack of the card. While it waits, all other tasks go on.

```rust
let after = errand(|here| put_back(PlainFiles::new(card, here))).await?;
```

## Which stack

| | Where it is | For what |
| --- | --- | --- |
| [`errand`](../../firmware/src/errand.rs) | 4 KB that are always there, one for the whole firmware | What is over in about 100 ms: a list, what was kept, a small file |
| [`OwnStack`](../../firmware/modules/src/known.rs) | In the memory of the work of a part | What takes long, or asks a person: an installation, a copy of the settings |
| [`Own`](../../firmware/src/stand.rs) | In the memory of whoever waits for it | The same for a [piece](pieces.md) |

Nobody makes another one that is always there. What it takes at its deepest it would take for good, also while it does nothing.

- **Who asks first goes first.** An errand waits until those before it are over. So no errand sleeps, and none waits for a person.
- **An errand never asks for another one,** and nobody asks for one while they have the turn of something that an errand may want too, such as the card. Each would wait for the other for good.
- **A crate does not know which one it is on.** It takes a `Stand`, or `&impl Errands` when some of it is a future. In a test, [`standing`](../../crates/pretend/src/standing.rs) is a stack of the computer.
- **Interrupts that are more urgent use the stack that runs,** so about 1,300 bytes of each are theirs. Below it are 32 bytes that the chip lets nobody touch, and code that touches them stops the device. They are no reason to guess a size: a function with more than 32 bytes of its own can step right over them, and then it spoils what lies below. So `cargo budget` adds up the deepest way on each of these stacks, and fails when one is too small. What goes through a `dyn` of our own is not in the sum.
- **What is large has one place.** Whoever reads a description or an archive hands on `&mut`, and a step that needs a lot is a function of its own with `#[inline(never)]`. Its bytes are gone when it is over. Otherwise the compiler puts all the steps in one frame, each with its own copy: the installation took 14 KB so, and takes 7.

## Giving up

Plain code cannot be dropped halfway: what it has open would stay open. So giving up is a value. When the job is told to stop, or whoever waited is gone, the wait that goes on right now says `Stopped`, and so does each one after it. The code goes back up with `?`, and what has to be tidied up is tidied up on the way. That happens at once, before anything that it borrowed is gone.

What must not be left half done, such as settings that are brought back, waits with a `Stop` of its own that nobody pulls. It only ends early when the card is gone.
