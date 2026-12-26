# Sandbox

An app that somebody else wrote runs on the device without being trusted. It cannot reach the firmware, the chip or any file outside of one folder, it cannot keep the device from answering, and the person can always leave it. This page is about how that holds, and what it asks of whoever touches it. [External apps](apps.md) is about writing one.

It runs in the [emulator](emulator.md), and was never tried on a device. The firmware that a person gets opens no app yet: nothing there starts one, and the list of apps is not there. [What the emulator proves](#what-the-emulator-proves) says what to try first.

| | A [module](modules.md) | An app |
| --- | --- | --- |
| Whose | Ours, of the same build | Anybody's, built at any time |
| Runs with | Every right of the firmware | None |
| Reaches the firmware by | Rust types and `dyn` | Bytes, copied and checked |
| When it goes wrong | The device stops | The app ends |

## How to use it

```sh
cargo apps                            # makes the packages, in target/apps, and prints what each takes
cargo apps --example app_test         # also a firmware with the packages in it, for the trial
scripts/app-test/run.py target/thumbv7em-none-eabihf/release/examples/app_test EMULATOR
```

An app becomes a package with one file in [`firmware/apps/src/bin`](../../firmware/apps/src/bin), which names its type and how much stack it gets. [`oxiflipper-calls`](../../crates/calls/src/lib.rs) is what crosses, [`oxiflipper-sandbox`](../../crates/sandbox/src/lib.rs) is all that the firmware decides and is tested on a computer, and [`cage.rs`](../../firmware/src/cage.rs) is the chip.

## How it is kept in

**An app has the thread mode of the core, without privileges.** All of our tasks run in interrupts, so they all come before it. An app that never ends takes time from nobody but itself, and the firmware needs no way to share time: it has all of it whenever it wants.

**The memory protection gives it two pieces of the arena,** and nothing else. It runs and reads its code, and reads and writes its data, and no byte is both. Each piece starts and ends at a multiple of a sixteenth of its size, rounded up to a power of two, and then three regions cover it to the byte. So an app takes six of the eight regions of the chip. The other two are left for the firmware, which does not use them yet.

**Its stack is the lowest of its data,** right above its code. When it is full it runs into memory that cannot be written, and not into the app's own data.

**It comes in by the return of an exception and leaves by one:** by its own `svc`, by a fault, or by `PendSV` when the firmware stops waiting for it. In each case the firmware goes on in the same place, [`run_next`](../../firmware/src/cage.rs), as if a function had returned. What waits for an app is a future, and to drop it is to stop the app for good. That is all that Back has to do.

**What the core takes back is the firmware's own copy.** When an app comes out, the core leaves its registers on the stack of the app, with where it goes on and its status. The app chooses where that is, and it may be on the desk, right under the answer that it asks for. The core believes that status: with the number of an exception in it, the way in fails as a fault of the firmware, and the device stops. So the firmware copies those 104 bytes before it writes anything, and puts them back as the last thing before the app goes on. What the app loses then is its own answer.

**One app is open at a time,** because there is one memory protection. Whoever opens an app lends it the only [`Seat`](../../firmware/src/cage.rs), so a second one does not compile while the first is there.

**It gets two seconds of its own for each event.** What the firmware or the card takes meanwhile does not count, but each thing that it asks for costs it at least 100 µs, so one that asks forever ends too. That is still up to 20,000 requests for one event, and nobody knows how long a card takes for them, because its driver is not there. Whoever brings it measures that, and limits their number if it is too long. One that always wants to go on at once is called again after 10 ms.

**The firmware draws, and never the app.** After each event an app says its whole screen, and [`Screen`](../../crates/sandbox/src/guest.rs) keeps it. So the screen, the clock, the light and Back work while the app is busy or hangs.

**Our own modules get none of this.** Around a module that is trusted the protection could only find mistakes of ours, such as a write into its code. For that its code and its data would each have to start and end where a region can, which costs up to an eighth more memory, and it would take the regions that an open app needs.

## The calls

There are three, and all are `svc 0` with a number in `r0` and a length in `r1`:

| | |
| --- | --- |
| `Next` | It did what it was called for, and says what it did and its screen. It gets the next event. |
| `Ask` | It needs something that only the firmware has, such as a file. It gets the answer. |
| `Fail` | It cannot go on, and says where in its source. |

The plan was five. What an app can ask for grows with every area, and a call for each kind would grow with it. As messages inside of `Ask` they all have one way in, which copies and checks, and one version. Time, the clock of the person, random numbers, the language, the units, the name of the device and the keys come with the event, so no call asks for them.

**Sound goes both ways.** Notes, a stream and silence are requests, which whoever has the speaker answers. The samples of a stream are the other way round: the firmware tells the app `Samples`, a little before they are needed, and the answer is no screen. The strokes of an app that types on a computer come the same way, with `Strokes`. Light, vibration, random bytes and what the dolphin hears are requests too. All of it shares the one desk, so while a call of `Files` gives or takes something piece by piece, nothing else gets anything from in there.

**A password is wiped on both sides of the desk.** The app's side clears the desk and its own copy as soon as the app has heard an `Answer::Secret`, and random bytes and the app's own key leave the desk as they are taken.

**A key inside the chip does not cross.** An app gives up to 16 blocks at a time with the number of the slot, and gets them back locked or opened by whoever is [`Slots`](../../crates/sandbox/src/secrets.rs). The firmware refuses every slot that is not for apps before that. The app's [own key](#the-key-of-an-app) does cross, because the app does the work with it.

**No address crosses.** What crosses is a row of bytes on the desk, a piece of 4 KB of the app's own data whose place the firmware knows from the package. An app only says how many bytes of it count. So there is no pointer to check, and a length is compared with the size of the desk.

**Everything is copied first and looked at afterwards.** What is in the copy counts, whatever the app does with its memory in between. Today it cannot do anything then, because it does not run while the firmware looks. The rule holds without that, and `what_changes_after_it_was_copied_changes_nothing` in [`tests/guest.rs`](../../crates/sandbox/tests/guest.rs) has a cage that changes the desk behind the firmware's back.

**A message has a form of its own,** and not that of a Rust type, because two builds do not agree on how a type lies in memory. A value that has no meaning, a text that is not UTF-8, a count that says more than is there, or a byte too many ends the app. What is right in form can still cost too much, so there are limits where a number says how much work it is. For `Reached` a test with random bytes found that an app could ask the firmware to turn two billion pages. A question for bytes or for a number has to have an answer that a person can give, because the keyboards count on it.

**The version goes up with every change** of a message, and is in the package. A firmware runs what is as old as `OLDEST` or newer, and says of an app that came after it that it needs a newer Oxiflipper. A test in [`tests.rs`](../../crates/calls/src/tests.rs) has the bytes of version 1. When they change, that is a new version, and the old one still has to be read. That begins with the first release: until then nobody has an app, and all that is there is version 1.

## What an app may do

**Without asking: a screen, and files in one folder of its own** in `/ext/apps_data`, and the one file that the person chose last, only to read: what they opened the app with, or took from the list of the whole card. A name that leads anywhere else has nothing behind it. **But the package itself says which folder that is,** so one can name the folder of another app, and read and change what is there. Nothing stops that yet. Whoever writes the list of apps has to settle whose a folder is before the first app opens from it, by [the same question](#the-key-of-an-app) that settles whose a key is. [`Right`](../../crates/kit/src/rights.rs) is what it can ask for besides that. The files answer to theirs: [`Home`](../../crates/sandbox/src/files.rs) lists and reads the rest of the card with `AllFiles`, and changes it with `Write`. Whoever answers [`Device::fact`](../../crates/kit/src/device.rs) checks `Identity`. To the others nothing answers yet. In a package [`NoHardware`](../../crates/kit/src/hardware/none.rs) says of every radio, card, pin and cable that it is not possible. Each call of [`Hardware`](../../crates/kit/src/hardware.rs) needs a request of its own, and whoever answers it checks the right there.

**There is no right to send.** An app that listens to a radio says so with a right, and one that sends gets a key of the person for each signal. The firmware makes the event of a key, so it knows whether the person just pressed one, on which screen, and that it is not used up. The answer to a request to send has to go by that, and a setting for one yes for a session belongs in the same place. An app that says that it is sending is not believed either: the light for that only comes from whoever sends.

**What a person allowed is one file,** by its hash, with the rights that they gave. It is compared again while the app is loaded, and not a byte of it runs before all of them are right. A new version of an app is another file and another question.

## The key of an app

**[`Device::own_key`](../../crates/kit/src/device.rs) is a sum of a secret of the device and the first file of this app that the person allowed.** The secret is 32 random bytes in the [store](update.md#the-store), made at the first start and never again until the person deletes everything. While the chip has no random numbers there is no secret, and no app gets a key from a weak one. It is only used once it is written, so a battery that comes out takes no key along. It is never on the card or in the log, no area can ask the store for it, and the record of a crash leaves the registers out while somebody works with it. [`app_secrets.rs`](../../firmware/src/ports/app_secrets.rs) has all of that.

**A name, an id and a folder give nobody a key.** Anybody can write those of another app into a package. What nobody can write there is the hash of another file, so [`Checked::allow`](../../crates/sandbox/src/package.rs) starts a new app, with a key of its own, unless it is given what the person allowed before. An update is another file too, and only the person can say that it is one. So whoever writes the list of apps asks that:

- **When:** the person opens a file that they never allowed, and it has the id or the folder of an app that they did.
- **What:** "Is this a newer Locker?", and under it "It gets the files and the key of the one you have. Say no if it came from somewhere else". In Portuguese, "É uma versão nova do Locker?" and "Ela recebe os arquivos e a chave da que você tem. Diga não se veio de outro lugar".
- **The answers:** "Newer version" and "Another app", and the second one is selected. Only the first one gives what was allowed before to `allow`. After the second one the file is an app like any other, with another key, and it does not get the folder either.

What it protects from:

- **Whoever has only the card,** or a copy of it, reads nothing that was locked. The same card in another Flipper opens nothing either.
- **Another package with the same name, id and folder** gets another key, and so does each app that is not the one that locked it.
- **What was there before the person deleted everything** opens for nobody. An app learns that its key is another one from a [`KeyMark`](../../crates/kit/src/secrets.rs), and says it in one sentence that is the same in all apps, instead of calling a password wrong.

What it does not protect from:

- **A yes to the wrong file.** Nobody signs apps yet, so the device cannot tell the person who made one. Whoever talks them into "Newer version" gets the key.
- **Whoever reads the flash of the device.** The secret lies there as plain bytes, like [all of the store](update.md#the-store).
- **The app itself.** It has its key in its own memory and can save it on the card, or say it. It is right to wipe it after use.
- **Who only destroys.** With the card in their hand, or with `Write`, they can delete a locked file, or put an older one back.

**When the list of what the person allowed is lost, an updated app gets another key,** because nobody knows its first file anymore. If they allow that first file again and then the newer one as its update, the old key is back. If the list has to lie on the card, `AppSecrets::list_key` is a key for a sum over it, which no app gets.

## The package

A file `.oxi`, of numbers with the lowest byte first:

| Bytes | What |
| --- | --- |
| 8 | `OXIAPP`, a 0, and the version of the file format |
| 2, 2 | The version of the calls, and the length of the card |
| 4 each | The code, the stack, the data that starts with a value, the data that starts as zeros, with the room that the app asked for, and the moves |
| 32 | The SHA-256 of all that is before it and after it, to the end of the moves |
| | The card, the code, the data and the [moves](modules.md#how-it-is-moved-to-where-there-is-room) |

**The card is what the list of apps shows:** the names and the purpose in both languages, the icon, the version, who made it and after whose app, the license, the folder and the rights. It can be read without the rest of the file, and is worth nothing until the rest was read. A name has at most 30 letters, so that it can be read whole in a question.

**The hash says that the file is whole, and not who made it.** Anybody can make a whole one. Nobody signs apps yet, so every maker is unknown, and it is up to the person to open one after a question. What follows the moves is not looked at, which leaves the place for a signature.

**The packer proves its own work,** as the one for modules does: it links an app twice at different places and compares.

## How it can end

[`Refusal`](../../crates/sandbox/src/package.rs) is why a package does not open: it is no app, an app for another firmware, for a newer or an older Oxiflipper, cut, changed, not the one that was allowed, too large for the memory that is free, or the card could not be read. [`End`](../../crates/sandbox/src/guest.rs) is why an open app is over: it hung, it did what the chip does not allow, it said nonsense, it gave up by itself, or somebody stopped it. In all of them its memory is free at once and the next app can open. What it did not save is lost, and a save that was not finished leaves the file from before.

## What the emulator proves

QEMU has the memory protection of this core, with its regions and their eighths, the levels of privilege, and the faults with their addresses. [`app_test`](../../firmware/examples/app_test.rs) runs four real apps there, step by step beside the same app without a cage, and their pictures are the same. Then [one app](../../firmware/apps/examples/hostile.rs) tries every way out that we know, and after each the next one runs. Before all of that the trial crashes by itself: alone, while an app is open, while one runs, with a task that hangs beside one, and while DMA writes over the arena. The start after each has the right record.

[`app_secrets_test`](../../firmware/examples/app_secrets_test.rs) has the key of an app: a package from the card locks a file and opens it, also after the power went. Another one that says the same of itself, down to its folder, gets another key, and the same one when the person says that it is newer. A key in slot 12 opens a block that OpenSSL locked, and no other slot does anything. After everything was deleted the app hears that its key is another one, and the old secret is nowhere in the store. The secret is never on the card.

What it cannot say, from the ARMv7-M Architecture Reference Manual (DDI 0403E.e) where it says **Read**:

- **Nobody without privileges reads the core's own registers,** wherever the regions are: these addresses never go through the memory protection, and give a bus error (**Read**, B3.2 and B3.5). There are two exceptions. The bits that would open the first, a register that starts an interrupt, are off, and nothing turns them on. The other is where a debug probe listens.
- **An app cannot turn off interrupts or give itself privileges.** The core ignores it when it tries (**Read**, B1.4). We saw the same in the emulator.
- **A stack that is full when an interrupt comes** is the one case that depends on the chip. The fault can come before the interrupt or inside of it, and the manual leaves that to whoever makes the core (**Read**, B1.5). QEMU does the first, and there only the app ends. In the second case it would look like a fault of the firmware, and the device would start again. No app gets anything out of either. **Assumed**, and the first thing to try on a device: `/fill the stack` and `/bad stack` of the trial.
- **The registers for floats go to the stack at once,** and not when somebody needs them, which is how the core starts. Otherwise a fault that belongs to the app could come while the firmware works. It costs each interrupt that comes while an app calculates with floats some more cycles, which nobody measured.
- **How long anything takes.** The emulator counts instructions: about 780 for a call and its answer.

## What it costs

Read from what the linker made, and for Momentum from the `firmware.elf` and the `.fap` files of `mntm-012`. An app has the stack in its memory there too, which is 2,048 bytes in all four.

| | Oxiflipper | Momentum |
| --- | --- | --- |
| Flash, to load and run apps | 13,122 bytes | 7,036 bytes |
| Flash, for the table of functions that apps call | None | 25,392 bytes |
| RAM, always | 249 bytes | 5 bytes |
| RAM, while an app is open | 4 KB for its screen, 2,320 bytes for the task that waits for it | Not measured |

| | File | Memory | Momentum's file | Momentum's memory, without what it takes from the heap |
| --- | --- | --- | --- | --- |
| Counter | 13,155 | 22,528 | 3,792 | 2,887 |
| Tetris | 40,281 | 52,224 | 7,000 | 4,663 |
| QR Code | 45,891 | 71,680 | 15,512 | 10,665 |
| Barcode | 62,598 | 81,920 | 36,576 | 16,667 |

**An app of ours is much larger, and that is the price of the wall.** Momentum's apps can call more than 2,600 functions of the firmware directly, with nothing between them. Ours bring their own copy of what they use of `kit` and `design`, both languages, a desk, and a stack that is large enough for the deepest call. The arena has 136 KB, so one app fits at a time, with room for a module beside most of them.

**A hard screen keeps everything else waiting for up to 17 ms.** The firmware draws it in one go, in a task, and a text is laid out once for each picture. What each kind of screen takes, with ordinary texts and with the hardest that we found, is in [Interface](../design/interface.md#how-long-a-picture-takes). The trial has two of the hardest beside a task that wants its turn every 10 ms, and fails when that waits longer than 30 ms, with these 10 in it. This counts instructions too, and a real core waits for its flash as well.
