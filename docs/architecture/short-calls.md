# Calls of two bytes

A call is a `bl`, which takes four bytes, and the firmware has tens of thousands. `svc #n` takes two. So the 255 functions that are called most have a number, and a call of one of them is an `svc` with it. The core puts its registers on the stack for that, and [the handler](../../firmware/src/short.rs) changes two of them: LR says where the caller goes on, and the core goes on in the function. That one runs as if `bl` had called it, and returns as always.

`udf #n` is an instruction that no chip has. It is a fault, and gives 253 more numbers in the same way. 512 more are the codes `0xb700` to `0xb8ff`, which are no instructions on this core either. The jump to another function at the end of one, a `b.w`, has numbers of its own, because it leaves LR as it is.

**No source says any of this.** [`cargo firmware`](pieces.md) has the compiler write its work as assembler text too, in which no jump has a length yet. [`tools/cut`](../../tools/cut/src/short.rs) changes the calls there and has the compiler make the object from it again, so every branch, every table and every line of the source fits by itself. It also writes the table of who has which number. Nobody chooses them by hand: whoever saves most gets one.

A program only has short calls when it has their handlers, which come with [`cage.rs`](../../firmware/src/cage.rs). One that was made with `--quick` has none.

## Who keeps long calls

- **What can run while a fault is handled,** which is a crash and all that it leads to. There a short call would stop the core for good.
- **What an interrupt runs,** but for the one of the tasks.
- **What is in the RAM,** because it runs while the flash does not answer, and `Reset`.
- **Who has a loop with `ldrex`,** because every exception ends what that one began.
- **Who is asked for with every picture, every key or every block of a file.** These are in [a list](../../tools/cut/src/quick-callers.txt).

The first four the tool finds in the program itself, through everybody that they lead to.

The list comes from a run. An emulator that counts how often each piece of code ran says who made the most short calls in [the pictures](../../scripts/pictures-test/run.py), on the first screens and with the card, and those who make many with each turn are in it. Whoever changes how we draw runs `pictures-test` before and after, and adds who is missing. A path that is not in the program any more does no harm.

## Common pieces of code

LLVM moves instructions that several functions have in common into one of its own. With a call of four bytes that pays from three or four instructions on, and with one of two bytes earlier. So [the tool](../../tools/cut/src/common.rs) does it once more, and those compete with the functions for the same numbers.

A call changes LR, so one may only go where nobody needs it any more. The tool [goes back from each end of a function](../../tools/cut/src/text.rs) to find that out. LLVM has a second round too, and [it forgets this](../../tools/compiler/src/lib.rs). Nothing that uses LR, moves the stack or is in the middle of an `it` is moved, unless it is the end of the function and goes there by a jump.

## An app gets none of them

An app runs without privileges, and its own way into the firmware is [`svc 0`](sandbox.md#the-calls). It can put any number there, and gets what it got before: for every `svc` the firmware looks at what is in R0, and for anything that is no instruction the app is closed.

**What decides is the stack, and not the number.** An app has one of its own, the firmware another, and the core says in LR from which one an exception came. An app cannot change which of them it uses, because without privileges the core ignores that. This is the first thing that both handlers look at, before they read anything of the caller. `app_test` has an app that tries every number.

An app that breaks while it calls can have its `svc` come late, after it is out. Then the stack is what the firmware itself left there, whose number is 0.

## With the interrupts off

Then an `svc` may not come, and the core makes a fault of it, whose handler does the same work. That one only takes a fault for a short call when the core says nothing else of it, and when the instruction is one. Any other goes on to [`crash.rs`](../../firmware/src/crash.rs) with all that it has always told. `udf 0` and `udf 254` stay faults: whoever wants one writes the first, and the compiler puts the second where nobody ever gets.

An emulator notes every fault, and these too. [`true_fault`](../../scripts/emulator/trial.py) tells them apart for the scripts.

## What they cost

- **Time.** An `svc` takes 17 instructions more than a `bl`, and the others about 30 (**Verified** in an emulator). We count with 50 cycles, which is 0.8 µs (**Assumed**, from the 12 and 10 of an exception in the manual of the core and the two words that come from the flash). Nobody measured it on a device yet.
- **Others wait.** The handlers come before every interrupt, so a radio or a pulse can have to wait for one of them, which is less than that.
- **Stack.** For a moment 32 bytes, or 104 once the task used floats. They are gone when the function begins, so only a call at the deepest place of a stack counts. `cargo budget --stack` counts 104 each time.
- **The way back in a crash.** None: LR and the stack are as after a `bl`, and [whoever looks for callers](../../crates/modules/src/callers.rs) knows that the two bytes before such an address can be a short call.

That the core does all of this as the emulator does is **Read** in the architecture manual of ARMv7-M, DDI 0403E, and not tried on a device. What matters most there: a code of that table which has no instruction is undefined, and a fault with no status is an `svc` that could not come, with the core behind it. A disassembler knows none of this, and says "undefined" of the last 512.

A part that is loaded from the card has no short calls, because it is made before the firmware is. A [piece](pieces.md) has them, and its numbers are those of the one firmware that it belongs to.
