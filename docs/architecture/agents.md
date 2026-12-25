# Agents, phones and computers

How a program outside the device talks to it, and what it may do. `crates/protocol` has the messages and their framing, `crates/link` decides who acts and in which order, and `crates/client` is the other end, for a program on a computer. The first two are state machines: bytes and time go in, bytes and orders come out.

The firmware does not use them yet, and nothing here was tried on a device or against a real app. What is said of upstream was **Read** in Momentum at `mntm-012` and in the definitions that it pins.

## One protocol, and ours inside it

**We speak the protocol that every Flipper speaks.** The phone apps, qFlipper and the web tools send `PB.Main`, a protobuf message with its length in front, over USB and over Bluetooth. They have to find nothing missing, so all of its messages are here.

**Ours travel in the same envelope, under the number 300.** A second protocol would need its own way to start, its own framing and its own bugs. What the old one does well, such as files, the clock and the pins, is not said again in ours. Ours has what it lacks: requests that overlap, work that goes on after its answer, events, the screen as data, and errors that say what to do next.

The number has to stay free in every firmware that a program may meet. In December 2026 the highest one in use was 100, over all branches and the history of the official definitions, Momentum's, Unleashed's and RogueMaster's, and the public forks of the official ones. One fork could not be read.

**A program looks before it speaks.** On another firmware an unknown message ends the session (**Read**). So `device_info` starts with `oxiflipper_protocol`, and a program sends ours only after it saw that.

**The definitions are written down again.** Neither the official repository of the `.proto` files nor Momentum's has a license. The names, the numbers and the types are what makes two programs understand each other, and that is all that ours take from them. The bytes in `crates/protocol/tests/old_messages.txt` come from Momentum's own definitions, so a number that we got wrong fails there.

## One source for every type

The `.proto` files say it all: the messages, how large each text can be, and for each operation what it does to the world and for how long. `cargo protocol` makes from them the types of the device, those of a computer and a JSON Schema for each operation, which is what an agent gets as the description of a tool. It refuses an operation with no effect, a text with no size and an answer that does not match its request. CI fails when what is committed is not what the definitions give.

**The types of the device come from a generator of ours.** Flash is the scarcest thing we have, and upstream does all of its RPC, handlers too, in 25,591 bytes. These are the same messages in each, for the chip, with the firmware's own settings, on top of a program with none:

| | Code and tables | A message in memory |
| --- | --- | --- |
| femtopb 0.9.0 | 145.2 KB | 384 bytes |
| micropb 0.8.0 | 44.5 KB | 6,584 bytes |
| Ours | 16.2 KB | 48 bytes |

Both write a full reader and writer for every message. Ours has one of each, and a message only adds which fields it has. It also has no code to write what the device only hears, nor to read what it only says, and what it reads stays in the frame that it came in. `crates/link` with all of that takes 43.2 KB, in a test program that calls everything, and 8.8 KB of RAM for two sessions. Optimizing these crates for size alone (`opt-level = "z"`) would take 3.8 KB off.

## Who may act

**The pairing is the consent.** A person pairs an agent once, on the device. From then on it reads, writes, erases and sends without a question. What protects the person is described in [Architecture](overview.md): the display says who acts, and Back stops it.

**The question can be recognized.** The program picks four digits, and both show them, so a yes goes to the program that the person is looking at. A name comes only in plain ASCII, because one letter can look like another. The question stands for a minute. A no is final for that cable or phone until the person plugs it in again or opens the screen of the connection, so an agent in a loop cannot tire them into a yes. The name says which program it is: another one that is paired with the same name takes the place of the first, which loses all that it had, as if the person took its pairing back.

**Taking a pairing back does not close the way.** The program is a stranger from then on. Where the person set that nobody is asked it can go on at once, also with a message that waited, and where they said yes to whoever is there it can with the old ones. Back holds it.

**A paired program proves itself with a secret of 16 random bytes.** A challenge would keep the secret off the wire, but whoever can read the wire on that computer can also read the file with the secret, and a hash costs flash. The device keeps it in the internal memory and never on the card, which anyone can take out.

**An old app cannot say who it is.** So the person is asked once whether to let whoever is on that cable act, when it first does more than read what the device is. That yes lasts until `ask_again`. The setting that never asks, as upstream does, is in `Manners`. A phone that was bonded with the code on the display was accepted by that. An old app that waits for the answer sees a request that takes long. How long each app waits is **Assumed** to be enough.

**A locked device answers only what it is.** Someone who found it could otherwise read it all with a cable. What a program has when the device locks is taken from it, and of what changes from then on it is told nothing: not the screen, which changes with each digit of the passcode, nor the card, nor what others do. It hears that the device locked, and after the unlock the last state of each thing. The session itself stays open, where upstream ends it. The person can allow a way to work while the device is locked, as upstream lets them, and then nothing of this holds for it.

**Two things no program gets on a locked device, whatever the person allowed.** A question goes away when the device locks, and none comes until it is unlocked, or whoever has it in their hand could say yes. The one who asked is told `LOCKED`. And the keys are the device's, also when a program has the display, or the passcode would go to that program. Upstream does the same with the keys (**Read**).

**What a program has goes on after its request was answered.** It can hold a key, draw the display and lead an app, and a key that is held can be what sends. So it acts for as long as it has one of these, however long it says nothing. All of it is taken back in one place, `take_back`: when the person presses Back, when the device locks, when a pairing is taken back or replaced, when a program says that it is another one and when the connection ends. Something counts as given back only once the device did it. A key that two programs press is of the one that pressed it last. Whatever else a program can go on having belongs there too.

**An app is led from the moment that a program asks for it,** and not only once it says that it is ready, or Back in between would stop nothing. It is led when it is started with the arguments `RPC`, as in upstream. Only the program that leads it can press its buttons, load a file or end it. One that is started with other arguments only runs, and is the person's.

**The pins and the 5 V output are not in `take_back` yet.** What a program set stays after Back, the lock and the end of the connection, as in upstream. The link does not know what a pin was before, so whoever writes that area has to bring it, and until then Back does not stop a motor on the header.

**Back holds the program that it stopped.** What it asked for ends, with an answer that says so, what it has is taken back, and it can only read until the person lets it go on, also when it connects again. If Back only ended the job, an agent that tries again would undo it. It is not enough to come back without saying who it is: whoever is not paired is held too, on every way that the program is connected or comes by later. When it is paired again it may act, as the person said yes to that after they stopped it. When several act, each Back stops another one, also while the first takes its time to end. Something like erasing a folder ends as soon as nothing is left half done, so a part of it may be gone. The device keeps this in memory only, so after a restart every program may act again.

**It is not enough to say who it is only afterwards either.** What a program began before it showed its secret becomes that of its pairing. When Back stops one that never showed it, any program that is there or comes the same way can be that one, so all of these are held, and from then on wherever they come by. So that Back can stop more than one. One that comes by another way, and never came by this one since, cannot be known.

**Back stays a key for an old app, which never says what it is.** Someone who uses the phone as a remote control presses Back all the time, and must not be shut out for it. So `Link::stop` stops nothing then, and the shell does what Back does on that screen: it leaves it, and ends what the screen sends. An app that the phone leads is such a screen. When the phone has the display, a short Back goes to it like any other key, and one that is held takes the display from it.

## What happens at the same time

**Old messages wait for each other, and ours do not.** An old program expects its answers in order. Ours overlap, up to four in one session, and a stop is heard while other things run. An old message waits in the only buffer that a session has. So a program sends one of them at a time, or its stop waits behind the second.

**A job answers at once, and then goes on.** One runs at a time, as the radios have one owner, and one that the person started with the keys counts too: it has a number like any other, and a program can look at it and stop it ([Jobs](jobs.md)). The last four are kept with what they found, so a program that lost its connection can ask for the result. When the connection ends, what sends stops, and what reads or writes a tag gets to its end: half a tag is worse than one that nobody waits for. When its pairing goes, or it says that it is another program, any job of it stops. Each job has a longest time.

**An event says what is true now.** Only the last change of each thing is kept. Nothing fills up, and a slow program gets fewer events and not old ones. The picture of the display goes out only when no answer waits.

**What was done is written down before it is done.** The record has who, what and on which file, and whether it failed. The last twelve are in memory, and the firmware can take each one to the card, in the order in which they changed. One that goes wrong after that comes again, with the same number.

**Numbers start again with the device.** Those of jobs, events and the record do, so `hello` says a `boot` that is another one each time. A program that sees another `boot` forgets the numbers that it had.

**Text from outside is marked.** A name on a tag or in a file can be written to give an agent orders. `is_from_outside` goes with every such text on a screen.

## Where we are not like upstream

- An unknown message, or one with a value that makes no sense, gets an error, and the session goes on. Upstream ends it. Bytes that are no message at all still end it, as nobody knows where the next one starts.
- When a write fails halfway, the parts that still come are ignored. Upstream opens the file again, empties it, and answers a second time. It fails too when a part of it is too long or makes no sense: a file with a hole is not a file. A program that stops sending after the error, without a last part, has to take another `command_id` for its next file. With the same one it looks like the rest of the first, and nobody answers it.
- A part of the old protocol that the device does not have yet answers `ERROR_NOT_IMPLEMENTED`, which the apps know. In ours it is `UNSUPPORTED`.

Two things of upstream do not match its own definitions, and whoever writes those areas has to know them: the codes of `UpdateResponse` are one off from 7 on, and an error of a pin comes with no content.

**Bluetooth has a trap.** The value that tells the phone how much it may send replaces the last one, and does not add to it. So it is only told again once everything it was given came. Upstream has room for 1,024 bytes, and that an app takes any other number is **Assumed**.

## The command line

`crates/console` is the shell on the cable, and `crates/device` has the commands and the old messages of what every device has: itself and its files. An area brings its own commands from its own crate.

**The wire is Momentum's, letter by letter.** Programs wait for a blank line and `>: `, take away the echo of what they sent and look for the words of an error. So the tests ask ours what Momentum's own C was asked, in the [oracle](../../tools/oracle/README.md), and compare what comes back. The list of the cases where we chose something else is in [that test](../../crates/device/tests/asked/momentum.rs), with why. The ones that a person or a script can notice:

- `help` is in order and says what each command does, LF runs a line too, and Tab also completes what goes after a command.
- The lines that were typed are still there when the cable comes back.
- Names are UTF-8, in both ways. Upstream prints code page 850 and leaves such files out of its messages.
- A full card says so. Scripts of upstream take it for an error that they do not know.
- `storage migrate` deletes the folders that it emptied, and says when a file has the name of a folder.
- A session that cannot start says why, after the words that programs look for.

**The person is asked here as in the messages.** What the device is needs no answer. The first command that reads a file or changes something asks once for as long as the cable is in, with the same setting that never asks. A script waits for the prompt meanwhile, and after a minute it reads that nobody answered. Back stops a command, and the next ones are refused until the person lets the program go on.

**A file that comes in messages is written beside the old one,** hidden in the root of the card, and gets its name with the last part. So a cable that is pulled out leaves the old file and not half of the new one, and the card needs room for both. `storage write_chunk` cannot do that, as nothing says which one is the last: scripts send a file in pieces that are commands of their own, and check its MD5 at the end.

**What was only read.** No program was run against ours: not qFlipper, not a phone app. What qFlipper waits for was read in its source, at `1d26683f`, and `storage.py` of upstream is played back in a test. The answers about keys, the display and the alert are from our reading of upstream.

## What the shell needs to offer

None of this exists yet, and `screen.*` answers `UNSUPPORTED` until it does.

- **A screen as a tree.** The same `View` that is drawn has to be readable as data: its kind, the title, the rows with what OK does on each, and what Back does. One walk over the `View` for the painter and for the link, or the two will say different things.
- **A name for each screen** that is the same in every language.
- **A revision** that goes up when the screen says something else. An agent chooses a row of a revision, and is refused with `CHANGED` when the person got there first.
- **Which words are not ours,** so that they are marked as from outside.
- **The origin of a key.** A key from a paired agent may do what the person's can, sending too, but it must never answer the question of a pairing, type the passcode or count as someone holding the device.
- **Choosing a row by its place,** without a walk of keys that something can interrupt.
- **The question of a pairing,** with the program, the way it came by and the four digits.
- **Who acts,** on every screen, for as long as `Link::acting` says so.
- **An app that a program leads.** It says when it is ready and when it closed with `Link::app_is`, and gives data with `Link::app_says`, as the phone apps wait for that without asking. `Order::LeaveApp` says that nobody leads it any more, also while it is still starting, and then it stops what it does and closes.
- **Back goes to `Link::stop` first,** then to `Link::key`, and only then is it a key of the screen. One press of Back does one thing: once it stopped a program or took the display, the shell drops what still comes of that press, its release too. If not, it would also stop the next program or leave a screen. The person needs a place to let the program go on, and a list of the pairings to take one back.
