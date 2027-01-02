# Sandbox

An app that somebody else wrote runs on the device without being trusted. It cannot reach the firmware, the chip or any file outside of one folder, it cannot keep the device from answering, and the person can always leave it. This page is about how that holds, and what it asks of whoever touches it. [External apps](apps.md) is about writing one.

It runs in the [emulator](emulator.md), and was never tried on a device. The firmware that a person gets opens no app yet: what runs one from the card is there, and the task and the screens that ask for it are not. [What the emulator proves](#what-the-emulator-proves) says what to try first.

| | A [module](modules.md) | An app |
| --- | --- | --- |
| Whose | Ours, of the same build | Anybody's, built at any time |
| Runs with | Every right of the firmware | None |
| Reaches the firmware by | Rust types and `dyn` | Bytes, copied and checked |
| When it goes wrong | The device stops | The app ends |

## How to use it

```sh
cargo apps                            # makes the packages, in target/apps, and prints what each takes
cargo apps counter tetris             # only these
cargo apps --example app_test         # also a firmware with the packages in it, for the trial
scripts/app-test/run.py target/thumbv7em-none-eabihf/release/examples/app_test EMULATOR
# opens them from a card, in the real shell, with the light and the speaker
OXIFLIPPER_LARGE_EXAMPLE=1 cargo apps --example mods_test
scripts/mods-test/run.py target/thumbv7em-none-eabihf/release/examples/mods_test EMULATOR
```

Every app of the list in [`crates/apps`](../../crates/apps/src/lib.rs) becomes a package. All of them are built once, as one library, and each is linked from there by its name. An app [outside of this repository](apps.md#one-of-your-own) is packed the same way. [`oxiflipper-calls`](../../crates/calls/src/lib.rs) is what crosses, [`oxiflipper-sandbox`](../../crates/sandbox/src/lib.rs) is all that the firmware decides and is tested on a computer, [`cage.rs`](../../firmware/src/cage.rs) is the wall in the chip, and [`app.rs`](../../firmware/src/platform/app.rs) gives an open app its memory, its light and its sound.

## How it is kept in

**An app has the thread mode of the core, without privileges.** All of our tasks run in interrupts, so they all come before it. An app that never ends takes time from nobody but itself, and the firmware needs no way to share time: it has all of it whenever it wants.

**The memory protection gives it two pieces of the arena,** and nothing else. It runs and reads its code, and reads and writes its data, and no byte is both. Each piece starts and ends at a multiple of a sixteenth of its size, rounded up to a power of two, and then three regions cover it to the byte. So an app takes six of the eight regions of the chip, and the firmware has [the other two](modules.md#memory). For the code of a large app that multiple is 8 KB. What is too much of it is not lost: the data begins there already, at a multiple of its own, and its regions have the higher numbers, which count where two have the same byte (**Read** in the ARMv7-M Architecture Reference Manual, B3.5.3).

**Its stack is the lowest of its data,** right above its code. When it is full it runs into memory that cannot be written, and not into the app's own data.

**It comes in by the return of an exception and leaves by one:** by its own `svc`, by a fault, or by `PendSV` when the firmware stops waiting for it. In each case the firmware goes on in the same place, [`run_next`](../../firmware/src/cage.rs), as if a function had returned. What waits for an app is a future, and to drop it is to stop the app for good. That is all that Back has to do.

**What the core takes back is the firmware's own copy.** When an app comes out, the core leaves its registers on the stack of the app, with where it goes on and its status. The app chooses where that is, and it may be on the desk, right under the answer that it asks for. The core believes that status: with the number of an exception in it, the way in fails as a fault of the firmware, and the device stops. So the firmware copies those 104 bytes before it writes anything, and puts them back as the last thing before the app goes on. What the app loses then is its own answer.

**One app is open at a time,** because there is one memory protection. [`Host`](../../firmware/src/platform/app.rs) has the only [`Seat`](../../firmware/src/cage.rs), and [`Keeper`](../../crates/sandbox/src/shelf/mod.rs) closes the app that is there before it opens the next one.

**It gets two seconds of its own for each event.** What the firmware or the card takes meanwhile does not count, but each thing that it asks for costs it at least 100 µs, so one that asks forever ends too. That is still up to 20,000 requests for one event, and as many reads take 35 seconds in the emulator, whose card is faster than a real one. Their number has no limit of its own, because nobody waits for them: the screen, the panel and the other tasks go on, and the app is closed two seconds after somebody asks for it. On the pins one request can take up to 3 s, and Back ends it at any moment. One that always wants to go on at once is called again after 10 ms, and what it hears meanwhile does not put that off.

**The firmware draws, and never the app.** After each event an app says its whole screen, and [`Screen`](../../crates/sandbox/src/guest.rs) keeps it. So the screen, the clock, the light and Back work while the app is busy or hangs.

**Our own modules get none of this.** Around a module that is trusted the protection could only find mistakes of ours, such as a write into its code. For that its code and its data would each have to start and end where a region can, which costs up to an eighth more memory, and it would take the regions that an open app needs.

## The calls

There are four, and all are `svc 0` with a number in `r0` and mostly a length in `r1`:

| | |
| --- | --- |
| `Next` | It did what it was called for, and says what it did and its screen. It gets the next event. |
| `Ask` | It needs something that only the firmware has, such as a file. It gets the answer. |
| `Fail` | It noticed a mistake of its own, and says at which address in its code, in the place of the length. |
| `TooMuch` | Its screen is more than the desk has room for. |

The plan was five. What an app can ask for grows with every area, and a call for each kind would grow with it. As messages inside of `Ask` they all have one way in, which copies and checks, and one version. Time, the clock of the person, random numbers, the language, the units, the name of the device and the keys come with the event, so no call asks for them.

**An app that ends says so in what it did,** and is not called again: it left, or it wants a file open next. The firmware knows which event it gave, so a wish to open something counts only after a key, Back or an answer. After anything else the app is closed, and nothing opens. [`Home::whole`](../../crates/sandbox/src/files.rs) turns the name into a place on the card, and refuses a file that the app itself may not read.

**A line of the log is what the app says, between what the firmware says.** The time and the name are the firmware's, and whatever is no letter, such as the end of a line, becomes a space, so an app cannot write a line in the name of another. An app that ended in another way than by itself leaves an error there, with the reason and, when it failed by itself, the address in its code. A package has no names of functions, so `cargo crash target/apps/at-0/NAME ADDRESS` says which function that is, with the program that the package was made of.

**Sound goes both ways.** Notes, a stream and silence are requests, which whoever has the speaker answers. The samples of a stream are the other way round: the firmware tells the app `Samples`, a little before they are needed, and the answer is no screen. The strokes of an app that types on a computer come the same way, with `Strokes`, and the pulses of a signal that an app makes while it goes out with `Pulses`. Light, vibration, random bytes and what the dolphin hears are requests too. What comes by a radio or a cable is an event, `News`, with at most 512 bytes, or 1,024 from a program that leads the app or a line in the terminal, which the app's side copies off the desk first, because the app may answer at once. Only a signal of infrared that no protocol knows is longer, so an app with the right to the radio needs 4 KB more of its stack. All of it shares the one desk, so while a call of `Files` gives or takes something piece by piece, nothing else gets anything from in there.

**A password is wiped on both sides of the desk.** The app's side clears the desk and its own copy as soon as the app has heard an `Answer::Secret`, and random bytes and the app's own key leave the desk as they are taken.

**A key inside the chip does not cross.** An app gives up to 16 blocks at a time with the number of the slot, and gets them back locked or opened by whoever is [`Slots`](../../crates/sandbox/src/secrets.rs). The firmware refuses every slot that is not for apps before that. The app's [own key](#the-key-of-an-app) does cross, because the app does the work with it.

**No address crosses.** What crosses is a row of bytes on the desk, a piece of 4 KB of the app's own data whose place the firmware knows from the package. An app only says how many bytes of it count. So there is no pointer to check, and a length is compared with the size of the desk.

**Everything is copied first and looked at afterwards.** What is in the copy counts, whatever the app does with its memory in between. Today it cannot do anything then, because it does not run while the firmware looks. The rule holds without that, and `what_changes_after_it_was_copied_changes_nothing` in [`tests/guest.rs`](../../crates/sandbox/tests/guest.rs) has a cage that changes the desk behind the firmware's back.

**A message has a form of its own,** and not that of a Rust type, because two builds do not agree on how a type lies in memory. A value that has no meaning, a text that is not UTF-8, a count that says more than is there, or a byte too many ends the app. What is right in form can still cost too much, so there are limits where a number says how much work it is. For `Reached` a test with random bytes found that an app could ask the firmware to turn two billion pages. A question for bytes or for a number has to have an answer that a person can give, because the keyboards count on it.

**What only some apps need goes after a message, and not in it.** The code that reads or writes an enum has all of its cases, whether the app uses them or not. With the news of the hardware and the calls of the cable among them, a counter took 2.7 KB more and a game 6.5 KB. So `Event::News` and `Request::Computer` only say which part of the hardware what comes next on the desk is about, and an app without a right for that part has none of that code. A news that an app does not know, because the firmware is newer, is no news to it.

**The version goes up with every change** of a message, and is in the package. A firmware runs what is as old as `OLDEST` or newer, and says of an app that came after it that it needs a newer Oxiflipper. A test in [`tests.rs`](../../crates/calls/src/tests.rs) has the bytes of version 1. When they change, that is a new version, and the old one still has to be read. That begins with the first release: until then nobody has an app, and all that is there is version 1.

## What an app may do

**Without asking: a screen, and files in one folder of its own** in `/ext/apps_data`, and the one file that the person chose last, only to read: what they opened the app with, or took from the list of the whole card. A name that leads anywhere else has nothing behind it. **No right opens the files of pairings,** neither the folder `.int` nor what Momentum names `.bt.keys` or `.bt_hid.keys`, because who has them can say that they are the person's phone. [`Right`](../../crates/kit/src/rights.rs) is what it can ask for besides that. The files answer to theirs: [`Home`](../../crates/sandbox/src/files.rs) lists and reads the rest of the card with `AllFiles`, and changes it with `Write`. Whoever answers [`Device::fact`](../../crates/kit/src/device.rs) checks `Identity`. The calls of [`Hardware`](../../crates/kit/src/hardware.rs) cross as a value for each part of it, such as [`NfcRequest`](../../crates/calls/src/nfc.rs), [`Wired`](../../crates/calls/src/wires.rs) or [`Computer`](../../crates/calls/src/computer.rs), and what comes by itself crosses as [`Told`](../../crates/calls/src/news.rs). What the app names no right for is refused on its own side already, by [`NoHardware`](../../crates/kit/src/hardware/none.rs), so the code that would ask is not in it.

**The firmware decides, and not the shim in the app.** [`Guard`](../../crates/sandbox/src/guard.rs) sees each request before a driver does. It goes by the rights that the app names and that the person gave, by whether the device is locked, by whether the key that the app is hearing of `sends` on the picture, and `commits` for what is for ever, and by what such a key began before. An app talks to a card of 13.56 MHz in frames, so the firmware reads them: [`KnownTag`](../../protocols/nfc/src/weight.rs) knows of each kind of card which ones only look, which change something, and the few that nobody can take back, such as a lock, a new password or the end of a card. A frame that only looks takes no key, and one that nobody knows counts as a change. What goes to a blank of 125 kHz is gaps, and [`Gaps`](../../protocols/rfid/src/gaps.rs) finds the locks of a T5577 and of an EM4305 in them. What an app says to a contact key is bits, and [`Changes`](../../protocols/ibutton/src/changes.rs) knows from the reset on whether they could write. What the key does it reads from the last screen of the app itself, which it draws once more for that. What the hardware can never do stops there as well, so a driver only gets what is possible. It never sees the name that an app has for a file either, only where that is on the card, after the same check as for any file. Each of them is a [`Drivers`](../../crates/sandbox/src/drivers.rs). There is one for [Bluetooth](../../crates/app-bluetooth/src/lib.rs), one for the [cards and keys](../../crates/app-cards/src/lib.rs), one for the [pins](../../firmware/src/ports/app_wires.rs), one for each side of the [cards of 13.56 MHz](../../crates/app-nfc/src/lib.rs), and several for the [light and the radio](signals.md). Each gives back all that the app has when it is dropped, and [`Can`](../../crates/sandbox/src/drivers.rs) says which of them a wish of the app is for. [`Seldom`](../../firmware/src/platform/seldom.rs) joins none of them yet, so in a package on the device all of it is refused.

**A long thing crosses in pieces.** A row of pulses or bits is longer than the desk between the two sides. The app sends it 512 bytes at a time, each with whether more follow, and the driver begins only with the last one. An app that leaves its row unfinished began nothing.

**An app has no code for hardware that it never names.** Both messages carry what they are about as a [`Rest`](../../crates/calls/src/hardware.rs), which nobody reads who does not want it. As plain cases of `Request` and `Event` they put up to 7 KB in the package of an app that has no right to any. Whatever else crosses for one part of the hardware does it the same way.

**The flash has no driver that only an app uses.** Between the app and a driver is a [`Window`](../../crates/sandbox/src/window.rs). What answers the app passes a request for the hardware through it as the bytes that it is, and knows only which part it is about. On the other side [`serve`](../../crates/sandbox/src/serve.rs) reads it, asks the `Guard`, and gives it to the driver. So the reading, the rules and the driver are in one place, which comes from the card as a [piece](pieces.md) when the app first asks for that part, with [`Window::lacks`](../../crates/sandbox/src/window.rs), and is there until the app closes. The app waits for it that once. What the person does goes another way, which needs none of it: Back, the lock and a key that comes up are in the window at once, and the driver ends then what it has to. For a part that nobody would bring the answer is `NotPossible`. When its file is not on the card the answer is `Missing(Driver)`, and when what is open leaves no room for it `Missing(Memory)`, and the app may ask again. What an app uses it then does not have as memory of its own: with what the driver keeps, that is at least 22 KB for Bluetooth, 34 KB for the cable, 49 KB for cards of 13.56 MHz, 57 KB for those of 125 kHz and the contact keys, 59 KB for the pins and 92 KB for the radio and the light, out of about 120 KB for both. Of the apps that we ship only one names such a right today.

**An app that explains a card is not open.** The firmware loads it, tells it `Explain` and nothing before that, and the answer is a few facts and no screen. The file with the card is the one that it may read, every request to the hardware is refused, and it is over with the answer. Only what the person allowed before is asked, and it needs the memory of an open app, so while one is open nobody is asked. [`explain.rs`](../../crates/sandbox/src/shelf/explain.rs) goes through them.

**There is no right to send.** An app that listens to a radio says so with a right, and one that sends gets a key of the person for each signal. The firmware makes the event of a key, so it knows whether the person just pressed one, on which screen, and that it is not used up. The answer to a request to send goes by that. What the driver did not take uses no key, a key that repeats or comes up is still the same one, and a second signal, or a second lock that is for ever, waits for another. An app that wants more says so with `keep_sending`, which the same key may give. A setting for one yes for a session belongs in the same place. An app that says that it is sending is not believed either: the light for that only comes from whoever sends.

**A folder belongs to the first app that the person allowed with it.** The package says which folder it wants, and anybody can write the name of another app's there. So the device keeps whose each folder is, by the file that the person allowed, and any other file that wants it gets the same name with a number behind it, also when it has the same `id`. Only the person hands it on, when they say that a file is a [newer version](#the-key-of-an-app) of the first. It stays the folder of the first until that one is deleted for good with its files, because one from the trash comes back to them. In the same way an app only takes over old files from the few places where Momentum's apps left them, which are in [`old.rs`](../../crates/sandbox/src/shelf/old.rs), and not from any place that its package names.

**What a person allowed is one file,** by its hash, with the rights that they gave. It is compared again while the app is loaded, and not a byte of it runs before all of them are right. A new version of an app is another file and another question, and what the person allowed the one from before stays written until they answer it.

**The device keeps what was allowed on the card, under a seal.** `/ext/.mods/allowed` has a line for each folder, with the app that it belongs to, and a hash over them with a key that is made from the [secret of the device](#the-key-of-an-app), and that no app gets. An app with `Write`, or a program on a computer, can change the file, and then it is as if there was none and the person is asked again.

**An older file with a good seal is refused too.** The seal alone would let somebody put back the file from before the person took a right away. So the file has a number and says how often it was written, and the device keeps the same two [on itself](../../crates/sandbox/src/shelf/tally.rs). One that was written less often than the device knows is as if there was none. The device keeps them for four cards, and on a fifth the one that it knows longest is asked again. The file is written first and the count after it, so when the power goes in between, the file is the newer one and counts.

## The apps on the card

[`shelf`](../../crates/sandbox/src/shelf/mod.rs) answers whoever asks about apps, behind the port [`Shelf`](../../crates/ports/src/mods.rs).

**The list is a file, made again only when `apps` changed.** To make it the start of every package has to be read, which nobody waits for twice. So `/ext/.mods/list` has a line of one length for each, in the order of their names, and a hash of all paths, sizes and dates in `/ext/apps`. It has at most 512, and two files with one `id` are one app, the newer of them.

**Only what closes an app and what runs it is always there.** Whatever is looked up or done while none is open is an [`Errand`](../../crates/sandbox/src/shelf/errand.rs): the list, the page of an app, what the person says of it, to install and to delete, and what is read of an app before it opens. Its code comes from the card as a [piece](pieces.md), and goes before the app gets the memory. There are three, so that the one for the list and for what opens, which a person waits for each time, is small: another one has the deeds, and the last makes the list again, which needs 30 KB of its own beside it. The apps are on the same card, so there is no case in which one is there and the other is not.

**A newer version is placed before the one from before goes to the trash.** So there is one whatever goes wrong, and nothing has to be brought back. Where both want the same path, the new one has another name until the old one is gone.

**One question at a time, and an order between them.** The screen comes first, and a program that asks while an app is open hears that it is busy. When the screen asks for something else, the person has left the app, so it closes and then the question is answered. Installing, deleting and putting back are done or not done: before the first change they can be stopped, and after it they go to their end.

**What an open app asks of the card goes in the order in which a person misses it:** what they answered, then their keys, then what the app only wanted to be told. The list of files for a question comes between those, so an app that reads without end keeps nobody from choosing a file.

**The shell is between the person and the app.** [`Beside`](../../crates/sandbox/src/beside.rs) puts an open app over the screen that opened it. Behind the quick panel and the lock it goes on without the light, the sound, the motor and the keys, and "Close" in the panel ends it. It gets two seconds to save then, and is over after them whatever it does. When it does not answer Back for half a second, the next Back ends it. When it breaks, only it ends, and whoever opened it hears `Refusal::Broke` and has the sentence.

## The key of an app

**[`Device::own_key`](../../crates/kit/src/device.rs) is a sum of a secret of the device and the first file of this app that the person allowed.** The secret is 32 random bytes in the [store](update.md#the-store), made at the first start and never again until the person deletes everything. While the chip has no random numbers there is no secret, and no app gets a key from a weak one. It is only used once it is written, so a battery that comes out takes no key along. It is never on the card or in the log, no area can ask the store for it, and the record of a crash leaves the registers out while somebody works with it. [`app_secrets.rs`](../../firmware/src/ports/app_secrets.rs) has all of that.

**A name, an id and a folder give nobody a key.** Anybody can write those of another app into a package. What nobody can write there is the hash of another file, so [`Checked::allow`](../../crates/sandbox/src/package.rs) starts a new app, with a key of its own, unless it is given what the person allowed before. An update is another file too, and only the person can say that it is one. So [the area of the mods](../../areas/mods/src/lib.rs) asks that:

- **When:** the person opens a file that they never allowed, and it has the id or the folder of an app that they did.
- **What:** whether it is a newer version of that one, by the name that it had when the person allowed it, and that it gets the files and the key.
- **The answers:** "Another" and "Newer one", and the first one is selected. Only the second one gives what was allowed before to `allow`, and only a key of the device says it. After the first one the file is an app like any other, with the question whether it may open, another key and another folder.
- **Installing does not answer it.** A program that installs an app says that it may open, and not that it is a newer version of another one. So such a file is asked about when it opens.

What it protects from:

- **Whoever has only the card,** or a copy of it, reads nothing that was locked. The same card in another Flipper opens nothing either.
- **Another package with the same name, id and folder** gets another key, and so does each app that is not the one that locked it.
- **What was there before the person deleted everything** opens for nobody. An app learns that its key is another one from a [`KeyMark`](../../crates/kit/src/secrets.rs), and says it in one sentence that is the same in all apps, instead of calling a password wrong.

What it does not protect from:

- **A yes to the wrong file.** Nobody signs apps yet, so the device cannot tell the person who made one. Whoever talks them into "Newer one" gets the key.
- **Whoever reads the flash of the device.** The secret lies there as plain bytes, like [all of the store](update.md#the-store).
- **The app itself.** It has its key in its own memory and can save it on the card, or say it. It is right to wipe it after use.
- **Who only destroys.** With the card in their hand, or with `Write`, they can delete a locked file, or put an older one back.

**When the list of what the person allowed is lost, an updated app gets another key,** because nobody knows its first file anymore. If they allow that first file again and then the newer one as its update, the old key is back.

## The package

A file `.oxi`, of numbers with the lowest byte first:

| Bytes | What |
| --- | --- |
| 8 | `OXIAPP`, a 0, and the version of the file format |
| 2, 2 | The version of the calls, and the length of the card |
| 4 each | The code, the stack, the data that starts with a value, the data that starts as zeros, with the room that the app asked for, the moves, and the list of files |
| 32 | The SHA-256 of all that is before it and after it, to the end of the list |
| | The card, the code, the data and the [moves](modules.md#how-it-is-moved-to-where-there-is-room) |
| | The list of files, when there are any: 4 bytes with how many bytes they have together, their SHA-256, and for each its name, after 2 bytes with the length of that, and 4 bytes with its size |
| | What is in the files, one after the other |

**The card is what the list of apps shows:** the names and the purpose in both languages, the icon, the version, who made it and after whose app, the license, the folder and the rights, and which cards it can explain. It can be read without the rest of the file, and is worth nothing until the rest was read. A name has at most 30 letters, so that it can be read whole in a question.

**The hash says that the file is whole, and not who made it.** Anybody can make a whole one. Nobody signs apps yet, so every maker is unknown, and it is up to the person to open one after a question. What follows the files is not looked at, which leaves the place for a signature.

**The files that come with an app are looked at once, and the program each time.** An app can bring a megabyte, which nobody wants to wait for at every start. So the first look, before the person is asked, reads all of it. A start reads the program and the list, with the hash of the files in it. Files that somebody changed on the card after that give the app other data, and no other code. An app has to take what it reads as it does any file.

**The packer proves its own work,** as the one for modules does: it links an app twice at different places and compares.

## How it can end

[`Refusal`](../../crates/sandbox/src/package.rs) is why a package does not open: it is no app, an app for another firmware, for a newer or an older Oxiflipper, cut, changed, not the one that was allowed, too large for the memory that is free, or the card could not be read. [`End`](../../crates/sandbox/src/guest.rs) is why an open app is over: it hung, it did what the chip does not allow, it said nonsense, it gave up by itself, or somebody stopped it. In all of them its memory is free at once and the next app can open. What it did not save is lost, and a save that was not finished leaves the file from before.

## What the emulator proves

QEMU has the memory protection of this core, with its regions and their eighths, the levels of privilege, and the faults with their addresses. [`app_test`](../../firmware/examples/app_test.rs) runs four real apps there, step by step beside the same app without a cage, and their pictures are the same. Then [one app](../../firmware/apps/examples/hostile.rs) tries every way out that we know, and after each the next one runs. Before all of that the trial crashes by itself: alone, while an app is open, while one runs, with a task that hangs beside one, and while DMA writes over the arena. The start after each has the right record.

[`mods_test`](../../firmware/examples/mods_test.rs) opens the apps from a card, as the device will: from the list, after a yes, in the real shell, with keys. There an app has the light, the motor and the speaker, loses them to the panel and gets only the steady light back. It cannot read, list or change what is in the folder of another. One that panics or hangs ends alone, with its error, and the panel closes one that hangs. One reads 20,000 times. One leads to a file and wants to come back, hears that the clock was set, logs, and measures its own work. The same one explains a card without opening. After all of that every byte of the arena is free, the list is the same and the next app opens. With five apps on the card the list takes 49 ms to make, and Counter 75 ms from the question to its first screen, with a card that answers at once.

[`app_secrets_test`](../../firmware/examples/app_secrets_test.rs) has the key of an app: a package from the card locks a file and opens it, also after the power went. Another one that says the same of itself, down to its folder, gets another key, and the same one when the person says that it is newer. A key in slot 12 opens a block that OpenSSL locked, and no other slot does anything. After everything was deleted the app hears that its key is another one, and the old secret is nowhere in the store. The secret is never on the card.

[`app-cards-test`](../../scripts/app-cards-test/run.py) opens three packages from a card there. [One](../../firmware/apps/examples/cards.rs) reads, writes a blank and is a card, and [another](../../firmware/apps/examples/contacts.rs) does the same with a contact key and a chip, while the trial plays the other side. [The last](../../firmware/apps/examples/hostile_cards.rs) wants each of that without its key or its right, and then hangs, or floods the firmware with calls, while something is sent.

[`wires_test`](../../firmware/examples/wires_test.rs) has two more packages, for the pins: [one](../../firmware/apps/examples/wires.rs) uses each pin and bus against chips of the emulator, and is dropped halfway through each. [The other](../../firmware/apps/examples/greedy.rs) writes its requests by hand and asks for what no app may. [Its trial](../../scripts/wires-test/run.py) also measures how long others wait for a turn meanwhile.

What it cannot say, from the ARMv7-M Architecture Reference Manual (DDI 0403E.e) where it says **Read**:

- **Nobody without privileges reads the core's own registers,** wherever the regions are: these addresses never go through the memory protection, and give a bus error (**Read**, B3.2 and B3.5). There are two exceptions. The bits that would open the first, a register that starts an interrupt, are off, and nothing turns them on. The other is where a debug probe listens.
- **An app cannot turn off interrupts or give itself privileges.** The core ignores it when it tries (**Read**, B1.4). We saw the same in the emulator.
- **A stack that is full when an interrupt comes** is the one case that depends on the chip. The fault can come before the interrupt or inside of it, and the manual leaves that to whoever makes the core (**Read**, B1.5). QEMU does the first, and there only the app ends. In the second case it would look like a fault of the firmware, and the device would start again. No app gets anything out of either. **Assumed**, and the first thing to try on a device: `/fill the stack` and `/bad stack` of the trial.
- **The registers for floats go to the stack at once,** and not when somebody needs them, which is how the core starts. Otherwise a fault that belongs to the app could come while the firmware works. It costs each interrupt that comes while an app calculates with floats some more cycles, which nobody measured.
- **How long anything takes.** The emulator counts instructions: about 780 for a call and its answer.

## How much memory an app gets

**While an app is open, the code of the screens is not in memory.** The part with the list of apps and its work take about as much as a middle app, and the two do not fit in the arena together. So that part ends once it knows that the app may open, the firmware opens the app, and before the app gets its memory [`Passage`](../../crates/sandbox/src/passage.rs) asks the shell for that of the screens. What their areas know stays. When the app is gone, the code of the screen that is on comes back first, and then that screen hears how the app ended, so nothing of it is lost when the card is out just then. What the person opens meanwhile, from the quick panel, closes the app when there is no room for both. A program is told that there is none, unless it was a program that opened the app and nobody touched it since.

**All that an app needs is in memory while it is open:** its code, its constants, what it keeps, the room that it asked for, its stack and its desk. Together that is at most 112 KB, so that a module of the firmware fits beside it. `cargo apps` prints what each takes and fails when one takes more. The few that do are in a list in [`apps.rs`](../../tools/modules/src/bin/apps.rs) with how much they may take, and that list only gets shorter.

**Nobody says how much stack an app gets.** [`packages.rs`](../../tools/modules/src/packages.rs) counts it in the instructions: the deepest way from the start, twice the deepest function that is only called through a pointer, what a panic takes, and 1,024 bytes over that. In a run of the scenes of all apps on an emulated core none came closer than 752 bytes to the count without those 1,024.

**What makes an app large is seldom its own.** These cost the most, and none is to be seen in the source:

- **A state that is made as a value.** The compiler copies what `App::open` returns over the stack two or three times. An app that keeps more than a few hundred bytes has [`App::CLOSED`](../../crates/kit/src/app.rs) and `App::begin` instead, and begins in the place where it stays.
- **A part of a text by its place,** such as `&text[3..]`. The panic for a wrong place quotes the text, and that brings 6 KB of code and tables. `text.get(3..)` brings nothing.
- **A float that is read or written as text,** which brings 20 KB of the standard library.
- **Hardware that it has the right to and does not use,** such as the cable and Bluetooth in an app that only types with `Ask::Type`. It names that in `App::UNUSED`, and then nothing of it is in its program.
- **Texts and tables that are needed one at a time.** In [`App::FILES`](apps.md) they stay on the card until then.

## What it costs

Read from what the linker made, and for Momentum from the `firmware.elf` and the `.fap` files of `mntm-012`. An app has the stack in its memory there too, which is 2,048 bytes in all four.

| | Oxiflipper | Momentum |
| --- | --- | --- |
| Flash, to load and run apps | 13,122 bytes | 7,036 bytes |
| Flash, for that with what an app asks for, without drivers and without the shell of the screens | 88 KB | Not measured |
| On the card, for the list, the rights, to install and to delete | 86 KB, in three files | Not measured |
| Flash, for the table of functions that apps call | None | 25,392 bytes |
| RAM, always | 2.3 KB, of which 1,820 bytes are the questions of the two who can ask | 5 bytes |
| RAM, while an app is open | 14 KB of the arena: 7,808 bytes for its screen, its questions and what goes through the window, 4,656 for the task that waits for it, 512 for its sound, 1,112 for its messages | Not measured |
| RAM, while the person chooses a file for it | 9 KB more | Not measured |
| RAM, while it plays samples | 5 KB more | Not measured |
| RAM, while cards and keys are there for it | 16 KB for pulses and the largest key, and 3,792 bytes | Not measured |
| RAM, while the list is made | 33 KB of the arena, to put it in order | Not measured |

| | File | Memory | Momentum's file | Momentum's memory, without what it takes from the heap |
| --- | --- | --- | --- | --- |
| Counter | 34,972 | 48,128 | 3,792 | 2,887 |
| Tetris | 47,572 | 62,464 | 7,000 | 4,663 |
| QR Code | 60,222 | 79,872 | 15,512 | 10,665 |
| Barcode | 71,089 | 94,208 | 36,576 | 16,667 |

**An app of ours is much larger, and that is the price of the wall.** Momentum's apps can call more than 2,600 functions of the firmware directly, with nothing between them. Ours bring their own copy of what they use of `kit` and `design`, both languages, a desk, and a stack that is large enough for the deepest call. The arena has 136 KB, so one app fits at a time, with room for a module beside most of them.

**The stack of the tasks is what is short.** All of them share 14 KB, and the compiler puts what a future waits for into whoever waits, with the room of all kinds of work at once. [`apart`](../../crates/sandbox/src/apart.rs) keeps such work in calls of its own. The deepest way through an app takes 12.7 KB, read from the instructions. Whoever adds a kind of work that waits for the card puts it apart, too.

**The stack of whoever opens an app has to be deep.** What waits for the app takes 7,904 bytes of it at a time with cards and keys, and drawing the screen up to 6,868 on top when it is the same task that draws. The app itself needs up to 4,512 bytes of its own while it hears 128 pulses at once, so one that listens declares 4,096, to which the packer adds the rest.

**A hard screen keeps everything else waiting for up to 20 ms.** The firmware draws it in one go, in a task, and a text is laid out once for each picture. What each kind of screen takes, with ordinary texts and with the hardest that we found, is in [Interface](../design/interface.md#how-long-a-picture-takes). The trial has two of the hardest beside a task that wants its turn every 10 ms, and fails when that waits longer than 30 ms, with these 10 in it. This counts instructions too, and a real core waits for its flash as well.
