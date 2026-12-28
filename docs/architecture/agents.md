# Agents, phones and computers

How a program outside the device talks to it, and what it may do. `crates/protocol` has the messages and their framing, and `crates/link` decides who acts and in which order. Both are state machines: bytes and time go in, bytes and orders come out. `crates/client` is the other end, a library for a program on a computer, and `tools/oxi` is that program.

The firmware has them on the cable, in `platform/console.rs`, but does not start them yet, and nothing here was tried on a device or against a real app. The simulated device of `oxi` uses them all. What is said of upstream was **Read** in Momentum at `mntm-012` and in the definitions that it pins.

## One protocol, and ours inside it

**We speak the protocol that every Flipper speaks.** The phone apps, qFlipper and the web tools send `PB.Main`, a protobuf message with its length in front, over USB and over Bluetooth. They have to find nothing missing, so all of its messages are here.

**Ours travel in the same envelope, under the number 300.** A second protocol would need its own way to start, its own framing and its own bugs. What the old one does well, such as files, the clock and the pins, is not said again in ours. Ours has what it lacks: requests that overlap, work that goes on after its answer, events, the screen as data, and errors that say what to do next.

The number has to stay free in every firmware that a program may meet. In December 2026 the highest one in use was 100, over all branches and the history of the official definitions, Momentum's, Unleashed's and RogueMaster's, and the public forks of the official ones. One fork could not be read.

**A program looks before it speaks.** On another firmware an unknown message ends the session (**Read**). So `device_info` starts with `oxiflipper_protocol`, and a program sends ours only after it saw that.

**The definitions are written down again.** Neither the official repository of the `.proto` files nor Momentum's has a license. The names, the numbers and the types are what makes two programs understand each other, and that is all that ours take from them. The bytes in `crates/protocol/tests/old_messages.txt` come from Momentum's own definitions, so a number that we got wrong fails there.

## One source for every type

The `.proto` files say it all: the messages, how large each text can be, and for each operation what it does to the world, for how long, and which tool of a model it belongs to. `cargo protocol` makes from them the types of the device, those of a computer and a JSON Schema for each operation. It refuses an operation with no effect, a text with no size and an answer that does not match its request. CI fails when what is committed is not what the definitions give.

**A new operation is a change to a `.proto` file, and to the device.** `oxi` makes its commands, their help, its tools and its JSON from the definitions when it runs. Each area has a file of its own, so that two people can add to two areas at once, and `oxi.proto` lists every operation.

**What a computer does by itself is defined in the same way,** in `computer.proto`. Saving a file takes a run of old messages, and nobody who asks for it should have to know that. The device never hears of these, and no code for them goes to it.

**What no device does yet says so.** An operation is marked `is_planned` until a firmware does it. Until then no tool and no help offers it, and the simulated device answers `UNSUPPORTED`, unless it was started with `--planned`. Whoever builds it takes the mark away and gives its area to the simulated device, and a test fails when only one of the two happened.

**The types of the device come from a generator of ours.** Flash is the scarcest thing we have, and upstream does all of its RPC, handlers too, in 25,591 bytes. These are the same messages in each, for the chip, with the firmware's own settings, on top of a program with none:

| | Code and tables | A message in memory |
| --- | --- | --- |
| femtopb 0.9.0 | 145.2 KB | 384 bytes |
| micropb 0.8.0 | 44.5 KB | 6,584 bytes |
| Ours | 16.3 KB | 48 bytes |

Both write a full reader and writer for every message. Ours has one of each, and a message only adds which fields it has. It also has no code to write what the device only hears, nor to read what it only says, and what it reads stays in the frame that it came in. `crates/link` with all of that takes 45.7 KB, in a test program that calls everything, and 12.2 KB of RAM for two sessions. Optimizing these crates for size alone (`opt-level = "z"`) would take 4.1 KB off.

**A link is made in the memory where it stays.** Whoever has the memory gives a `Room`, and `Link::new` makes each part in its place there. A link that is given back by value takes 15 KB of stack while it is made. This way it takes less than 1 KB, by the frames in the code for the chip.

## Who may act

**The pairing is the consent.** A person pairs an agent once, on the device. From then on it reads, writes, erases and sends without a question. What protects the person is described in [Architecture](overview.md): the display says who acts, and Back stops it.

**The question can be recognized.** The program picks four digits, and both show them, so a yes goes to the program that the person is looking at. A name comes only in plain ASCII, because one letter can look like another. The question stands for a minute. A no is final for that cable or phone until the person plugs it in again or opens the screen of the connection, so an agent in a loop cannot tire them into a yes. The name says which program it is: another one that is paired with the same name takes the place of the first, which loses all that it had, as if the person took its pairing back.

**Taking a pairing back does not close the way.** The program is a stranger from then on. Where the person set that nobody is asked it can go on at once, also with a message that waited, and where they said yes to whoever is there it can with the old ones. When Back stopped it just before, that still counts for it.

**A paired program proves itself with a secret of 16 random bytes.** A challenge would keep the secret off the wire, but whoever can read the wire on that computer can also read the file with the secret, and a hash costs flash. The device keeps it in the internal memory and never on the card, which anyone can take out. It is there [as plain bytes](update.md#the-store), so whoever reads the flash of the device can act as that program.

**An old app cannot say who it is.** So the person is asked once whether to let whoever is on that cable act, when it first does more than read what the device is. That yes lasts until `ask_again`. The setting that never asks, as upstream does, is in `Manners`. A phone that was bonded with the code on the display was accepted by that. An old app that waits for the answer sees a request that takes long. How long each app waits is **Assumed** to be enough.

**A locked device answers only what it is.** Someone who found it could otherwise read it all with a cable. What a program has when the device locks is taken from it, and of what changes from then on it is told nothing: not the screen, which changes with each digit of the passcode, nor the card, nor what others do. It hears that the device locked, and after the unlock the last state of each thing. The session itself stays open, where upstream ends it, and one that begins then hears the same. The command line does the same: a command that does more than say what the device is stops, with its question, and none starts until the unlock.

**The person can let a way work behind the lock,** USB and Bluetooth each with a switch, as upstream lets them. A program that came that way keeps what it has, and what it asks for by the name of an operation goes on and begins there. The command line is on the cable, so it goes the way of USB. The lock stays what the screen shows, for a look and for a picture too, so what a program opened or pressed on another screen stops like anything else. The device says with its light and the marks on the lock that something goes on, and Back stops it there. `Lock::lets` says it for each way, which whoever joins the two gives to `Link::open` and, when the person changes it, to `Link::lets_work_locked`. A switch that a program turned on, such as the 5 V, is of no connection, so it stays while either way may work.

**Three things no program gets on a locked device, whatever the person allowed.** It is not opened: `lock.open` says `LOCKED`, and the message of upstream for it `ERROR_BUSY`. A question goes away when the device locks, and none comes until it is unlocked, or whoever has it in their hand could say yes. The one who asked is told `LOCKED`. And the keys are the device's, also when a program has the display, or the passcode would go to that program. Upstream does the same with the keys (**Read**).

**What a program has goes on after its request was answered.** It can hold a key, draw the display and lead an app, and a key that is held can be what sends. So it acts for as long as it has one of these, however long it says nothing. All of it is taken back in one place, `take_back`: when the person presses Back, when the device locks, when a pairing is taken back or replaced, when a program says that it is another one and when the connection ends. Something counts as given back only once the device did it. A key that two programs press is of the one that pressed it last. Whatever else a program can go on having belongs there too.

**An app is led from the moment that a program asks for it,** and not only once it says that it is ready, or Back in between would stop nothing. It is led when it is started with the arguments `RPC`, as in upstream. Only the program that leads it can press its buttons, load a file or end it. One that is started with other arguments only runs, and is the person's.

**A led app is what the areas do already.** What upstream has as apps are areas here, and none of them hears those messages itself. So [`crates/led`](../../crates/led/src/lib.rs) has a table with the names that upstream's apps go by and the area behind each, and turns every message into an operation that a paired agent has too. To load a card or a key is `tag.use`, for as long as the app is open. A button that goes down is `signal.send` with `is_held`, and it ends when the button comes up, with the connection, with the lock and with Back. One way does it all, so what an agent may do and what the display says are the same for both. An area that the device does not have answers as an app that does not exist.

**It answers as upstream does, because the phone app goes by that,** with the same states, refusals, error numbers and texts (**Read**). Upstream differs from app to app, and in three places we take the better one for all. A second file is refused where one is loaded, also for an iButton key. That refusal comes at once, where upstream's infrared app never answers it. And a signal can be sent again without loading its file again.

**The pins and the 5 V output are not in `take_back` yet.** What a program set stays after Back, the lock and the end of the connection, as in upstream. The link does not know what a pin was before, so whoever writes that area has to bring it, and until then Back does not stop a motor on the header.

**Back stops a program, tells it so, and refuses it for 10 seconds.** What it asked for ends, with an answer that says so, what it has is taken back, and until the time is over it can only read, on every connection that it has or opens. Then it is free again by itself. A lock that the person has to open again would protect nobody better. An agent of today that reads "the person pressed Back to interrupt you" stops, and one that wants to do harm has the computer of the person anyway. It would only be one more thing for them to do. What ends an agent for good is to take its pairing back. Something like erasing a folder ends as soon as nothing is left half done, so a part of it may be gone.

**The 10 seconds are for what does not read,** such as a program that tries again by itself. With pauses of 1, 2 and 4 seconds it has given up by then, and the person had the time to see who it was. Who tells an agent to go on needs about as long to type it, so they do not notice. That this is the right number is **Assumed**.

**It hears of it once, however late it comes.** The job that was stopped says why, and a program that follows events gets one that no other program gets. But an agent can be between two requests, or its program may not have been connected. So the first request that does more than read is refused with `STOPPED_BY_PERSON` even when the time is over, and only then is the program free. The code comes with `again_after_ms`, for how much longer the device refuses. An old message that is refused carries the same problem as its content when the program said anything of ours before, because the old errors do not tell a decision from a device that is busy. An old program hears only those, and only for the 10 seconds: once more later would be an error that nobody can explain.

**Two ways are left to miss it after the time is over.** The late refusal comes once for a pairing, so of several agents on one computer the first that acts gets it, and the others do not. And it counts as heard when it is in the queue to go out: a connection that ends right then takes it along, and the program sees only that the connection was lost. What was stopped halfway still says why, as a job and in the record.

**Back once more starts the time again** when the program still ends its job or tried something in the last two seconds. That press is a key of the screen all the same. If it were not, an agent in a loop would take Back away from the person. When several act, each Back stops another one, also while the first takes its time to end.

**A stop is about a pairing, on every way that it comes by, or about all that nobody paired on one way,** as nothing tells those apart. Nobody else hears that they were stopped, as that would not be true. Who waits for a job of another program is told `OTHER_STOPPED`, or `OTHER_NOT_PAIRED` when that one's pairing was taken back, with nothing that they should do. What a program began before it showed its secret becomes that of its pairing, and the stop goes with it. So it does when the pairing is taken back. A yes to a new pairing ends it, as the person said that after they pressed Back. A program that ends its connection and comes back without its secret is a stranger, and where the person set that nobody is asked, nobody knows that it was stopped. The device keeps all of this in memory only, so after a restart every program may act.

**Back stays a key for an old app, which never says what it is.** Someone who uses the phone as a remote control presses Back all the time, and must not be shut out for it. So `Link::stop` stops nothing then, and the shell does what Back does on that screen: it leaves it, and ends what the screen sends. An app that the phone leads is such a screen.

**The display is the exception: Back takes it from any program, and no program hears of that key.** What such a program draws can look like any screen of the device, so there has to be one key that always leads out of it. Upstream gives Back to the program, which may do nothing with it (**Read**). An old app that waits for Back only sees that its display is over. A picture has 1024 bytes, and the link drops one of another size, where upstream does not look (**Read**). How it looks and what comes over it is in [The shell](../design/shell.md#a-display-that-a-program-has).

## The program on a computer

`oxi` is a command line for a person and a script, and `oxi mcp` serves the same to a model. The library is in `crates`, where any other program can use it. The program is in `tools`, as nothing depends on it. Both build with the rest, in one repository, because a change to the protocol changes both ends.

**The secret of a pairing is in a file that only the person can read,** in `~/.config/oxi/keys`, one for each device. A keychain would need a session with a desktop, and an agent often runs without one. Any program of that person can ask a keychain too, so it would protect little more. `oxi` refuses a file that others can read.

**One pairing is for one computer,** and every agent on it acts by that name. The person chose to let agents of that computer in, and a secret for each of them could be read by all the others.

**Nothing runs in the background.** A serial port has room for one program. So `oxi mcp` gives it back when nobody asked for anything in a second and no job runs, and every `oxi` that finds it taken waits ten seconds for it. Two agents, or an agent and a person, then take turns without noticing. Only a job or a program that keeps the port, such as qFlipper, is in the way for longer, and the error says so.

**A connection that is lost comes back by itself, and nothing is done twice.** What only reads is asked again. What changes something is not: nobody knows whether it was done, the error says so, and the record of the device can tell. A job is found again by its number, as long as `boot` is the same.

**The port is closed when the connection ends, whoever still has it.** Several threads share a connection, and one of them may not notice for a while that it is over. As long as its port is open, Linux gives a Flipper that is plugged in again another name, and `oxi` would look for it under the old one. The port would also be taken for `oxi` itself. So what carries the bytes goes with the connection, and not with the last one who holds it.

**A file is there whole or not at all.** It is sent under a name beside it that nothing has, compared by its MD5 and then renamed. The old protocol says nothing when it replaces a file, so `oxi` looks first, and only `files.replace` takes the place of one. When a save fails, what was sent is deleted again. That is not possible after a lost connection. After Back `oxi` does not try, also when the time is over by then, because the person wanted nothing more to be done. So a file that ends in `.part` can stay.

**A firmware is checked twice, and a person says yes in between.** `oxi update send` runs the check of the Flipper over the package on the computer, so a bad one costs nobody a minute. That is only for comfort: the Flipper asks its person, with the name of what would be installed, and then checks what is on its card itself. The program waits for the answer, for the restart, and for what the Flipper says of it afterwards, because only that tells whether it worked. A start with another `boot` is how it knows that the restart is over.

**An old message never asks the person in the name of a program that knows ours.** The device cannot tell an old program from one that lost its pairing a moment ago, and asks the person about both. So the library asks in our words first whether it may read, before each old message. That costs one more answer each time. What it asks changes nothing in the session, because several threads share one: a job is followed by its events, and whoever ends these for one thread ends them for all.

**What is longer than a message goes whole all the same.** A message has room for 1,136 bytes, because each session of the device keeps two of them. So a long text, such as a recorded signal or a script, goes to the card as a file, and a field beside it says where. The definitions say which field that is (`in_file`), and `crates/client` does the rest: it writes the file, asks, and deletes it when the job is over. A file that nobody waited for stays in `/ext/badusb/.oxi`, under the MD5 of what it has, so the same text never takes more room. Another way would be pieces in several messages, but the device would have to keep them in memory for a program that may never send the last one. A screen with more rows than one answer has is read on in the same way, up to 50 rows, for as long as it stays the same screen.

**A model gets few tools.** Operations that do the same to the world share one, and an argument says which: `read`, or the whole name where two areas have the same word, as `app.delete` and `files.delete` do. A program for agents lets a person allow a tool as a whole, so one that reads never deletes too: the generator refuses that. A picture goes as an image, a job tells how far it is, and one that takes longer than 45 seconds is given back as a number to ask for again.

**Being stopped is told as a decision, and not as a failure.** An agent treats an error as something to get around, and the device refuses for a few seconds only. So the words are what protects the person: who stopped it, that this was no fault, that nothing should be tried again or reached by another way until they say so in the conversation, and that the end of the time is no permission. `crates/client` makes them in one place, `said`, and the command line, its JSON and the tools of a model all take them from there.

**The simulated device runs the areas of the real one.** `oxi simulate` puts `crates/link`, `crates/device` and the areas over the ports of `crates/pretend`, on a socket that only this computer reaches. So an area answers as it does on a device, and nothing is written a second time. Only reading a tag and sending a saved signal are made up there, as they need a radio.

**The person holds it somewhere else.** Whoever started it presses its keys by typing there. A program can press a key too, as on a device, but never where only the person may answer: a pairing, an old program that wants in, or a deletion. Or an agent could say yes to itself.

**The model context protocol comes from its official SDK for Rust.** In December 2026 the version in use was `2026-07-28`, which has no session, and many programs still spoke `2025-11-25`. The SDK answers both. `tools/oxi/examples/mcp_http.rs` says how to run the conformance suite. What fails there is what we do not have and do not announce: prompts, resources, completion, and the made-up tools that the suite asks for by name.

**Bluetooth from a computer is not there yet.** An address that starts with `bluetooth:` says so.

## What happens at the same time

**Old messages wait for each other, and ours do not.** An old program expects its answers in order. Ours overlap, up to four in one session, and a stop is heard while other things run. An old message waits in the only buffer that a session has. So a program sends one of them at a time, or its stop waits behind the second.

**A job answers at once, and then goes on.** Only one at a time changes, sends or writes something. One that only reads or listens leaves room beside it: programs have two at most, and the person one more. Which part of the device each needs is not for the link to know, so it lets both begin, and one that finds its radio taken ends with `BUSY`. What the person started with the keys has a number like any other, and a program can look at it and stop it ([Jobs](jobs.md)). The last four are kept with what they found, so a program that lost its connection can ask for the result. When the connection ends, what sends stops, and what reads or writes a tag gets to its end: half a tag is worse than one that nobody waits for. When its pairing goes, or it says that it is another program, any job of it stops. Each job has a longest time.

**The last card that was read is there without a file.** The person, a paired agent and the command line read with the same job, and `tag.facts`, `tag.save` and `tag.contents` take the last one when `path` is empty. So nobody saves a card only to look at it. What could not be read is listed with why, as a card that is partly read must not look like a whole one.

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

`crates/console` is the shell on the cable, and `crates/device` has the commands and the old messages. The device, its files and each area have a door there, a trait that the firmware opens, and only values pass through it: no crate of an area is known. So all of the words are in one place, a session has one known size, and a pretend area is enough to test them.

**The wire is Momentum's, letter by letter.** Programs wait for a blank line and `>: `, take away the echo of what they sent and look for the words of an error. So the tests ask ours what Momentum's own C was asked, in the [oracle](../../tools/oracle/README.md), and compare what comes back. The list of the cases where we chose something else is in [that test](../../crates/device/tests/asked/momentum.rs), with why. The ones that a person or a script can notice:

- `help` is in order and says what each command does, LF runs a line too, and Tab also completes what goes after a command.
- The lines that were typed are still there when the cable comes back.
- Names are UTF-8, in both ways. Upstream prints code page 850 and leaves such files out of its messages.
- A full card says so. Scripts of upstream take it for an error that they do not know.
- `storage migrate` deletes the folders that it emptied, and says when a file has the name of a folder.
- A session that cannot start says why, after the words that programs look for.
- What sends goes out with the radio that was asked for, or not at all. Upstream takes the one inside when none answers on the pins. Here only what listens does.
- What fails says why, where upstream ends as if all had gone well.
- Nothing is sent with a number that nobody typed. Upstream has a frequency, a key and a power of its own for `subghz tx`, `subghz tx_carrier` and `bt tx_carrier` without them.
- `crypto store_key` asks on the display, and never writes the master key or the ten slots of the factory.

**`oxi console` opens it,** for a person at a terminal and for a script. It is no way around a pairing: the device asks its person here too.

**The person is asked here as in the messages.** What the device is needs no answer. The first command that reads a file or changes something asks once for as long as the cable is in, with the same setting that never asks. What erases everything asks [each time](#the-session-on-the-device). A script waits for the prompt meanwhile, and after a minute it reads that nobody answered. Back stops a command that can be stopped, and for ten seconds the next ones that do more than read are refused, as in the messages. Both say that the person pressed Back. When it was one that takes the content of a file, what still comes of that is dropped until nothing came for half a second, or the rest of the file would be read as commands.

**The person is asked here as in the messages.** What the device is needs no answer. The first command that reads a file or changes something asks once for as long as the cable is in, with the same setting that never asks. A script waits for the prompt meanwhile, and after a minute it reads that nobody answered. Back stops a command that can be stopped, and for ten seconds the next ones that do more than read are refused, as in the messages. Both say that the person pressed Back. When it was one that takes the content of a file, what still comes of that is dropped until nothing came for half a second, or the rest of the file would be read as commands.

**A command runs the job that the screens run.** `crates/operations` opens the doors of infrared, 125 kHz, NFC, iButton, Sub-GHz and the speaker: a command becomes a work of the area, and what its job finds becomes text, piece by piece as it comes. It takes the radio on loan from the jobs of the screens, so whoever comes second hears who has it, on both sides. The display marks it as it marks a paired agent, also while it only listens. It ends with Ctrl+C, with the cable, with Back and with its own numbers, and the next prompt comes when the radio is free again. Only the chat has a job of its own there, as no screen has one, and `bt` asks the driver itself. A test of Bluetooth hangs up, says so when somebody was connected, and the phones find the device again when it ends.

**A card is too large to be in memory twice.** So an `nfc` command that needs one takes the place where the screens keep theirs, and is refused while they have one that nobody saved. A field that `raw -k` keeps on stays between two commands: the next `raw` goes on with it, and any other command, Back and the end of the cable turn it off.

**A pin stays as it was set, after the command.** The command line and each program have pins of their own, and an old message about a pin goes through the same door as `gpio`. An output starts low. The list of the pins opens on the display when one is driven, and says of each whether it is high or low. All of them are let go of with Back, and those of one program when its session or the cable ends. So is a pin that something outside holds at the other level, before the chip gets warm. A message that turns the 5 V on is answered when they are there: upstream says yes at once, also when they never come.

**A file that comes in messages is written beside the old one,** hidden in the root of the card, and gets its name with the last part. So a cable that is pulled out leaves the old file and not half of the new one, and the card needs room for both. `storage write_chunk` cannot do that, as nothing says which one is the last: scripts send a file in pieces that are commands of their own, and check its MD5 at the end.

**The card is taken in turns with the person.** What a program asks of a file takes the card like any job of the device, and waits for it for 3 seconds, without counting the time that a card needs to start. After that the program is told that the file is already open, as `ERROR_STORAGE_ALREADY_OPEN` or in the words of the command line, which the old programs know. So a cable never takes a file away from what the person does, and never hangs on it either.

**What ends a command is one rule,** [`Ends`](../../crates/console/src/table.rs), for Ctrl+C, for Back and for a port that closes. What only reads, what sends, and what goes on until somebody stops it, ends with any of the three. What changes something and comes to its end by itself hears Ctrl+C and Back, but goes on when its program leaves. What would be worse in half hears none of them: once the person said yes, a card is formatted to its end. A pending yes can still be taken back.

**The port only carries bytes.** One task with a long life reads them, and goes from one program to the next. So when a program closes the port, each line that it sent before is still done by that rule, however far the device had read, and a half-written file is put in order before the next one is heard. Only a cable that is out ends the yes of the person. A restart, or turning off, waits until its answer went out.

**What needs a part that is not there says no.** The facts about the radio's second core are left out as if it did not answer. An update without its package on the card is only a restart.

**What was tried, and what was only read.** [`run.py`](../../scripts/console-test/run.py) plays the computer for the firmware in the emulator: a person who types, every old message in `old_messages.txt`, a cable that is pulled out in the middle and a restart. [Another one](../../scripts/link-test/run.py) lets the real `oxi` do it, over a bridge, as no kernel has the emulated cable: it pairs, copies a folder and reads how far that is, is stopped by Back and by the lock, and comes back after a restart and after a cable that was pulled out. The example that both use has the whole platform with three areas in it. That is larger than the flash, and to copy a folder takes more of the stack than the chip has, so it only runs in the emulator, [with more of both](emulator.md#what-our-patches-assume). How `oxi` finds a port was not tried with a real one. No other program was run against ours: not qFlipper, not a phone app. What qFlipper waits for was read in its source, at `1d26683f`, and `storage.py` of upstream is played back in a test. The answers about keys, the display and the alert are from our reading of upstream.

## The screen, for an agent

[`Shell`](../../crates/ui/src/shell/agent.rs) has a way in for a paired agent. `screen.look`, `screen.choose` and `screen.press` go there, and `screen.image` needs only the picture. `screen.type` is not joined yet, and answers `UNSUPPORTED`.

**One walk for the picture and for the data.** A screen is shown once, as a `View`, and what is drawn and what an agent reads both come from it: the kind, the title, the rows with what OK does on each, and what Back does. Each screen has a name that is the same in every language, such as `infrared.learn`. The words that are not ours are marked.

**A revision is another one only when the screen says something else,** also in a row that the agent did not read. A name that goes by and a wave that moves do not count. An agent chooses a row of the revision that it read, and is refused with `CHANGED` when the person got there first. It chooses by the place of the row, in one step, so nothing gets in between.

**What is longer than an answer comes in pieces,** a list by its rows and a page by its lines, each with how many there are and the place of the first one that is here. A list that reads its rows from the card as the person goes through it has only those around the selected one. The others say `is_coming`. Reading never moves what the person sees, so `screen.choose` does: on such a row it only goes there, and the next look has it. A page of a long file is a part of it too, and says how many bytes are before and after that.

**A text goes in whole.** `screen.type` gives it to the keyboard that is on the screen, letter by letter as [`Touch::Letter`](../../crates/design/src/keys.rs), so the area hears of it as of any other key and none has a way of its own for it. One letter that the text cannot have, and nothing is typed. OK is on "Save" after it, and pressing that is for the program to do, or for the person who reads it first. A password is only for the person.

**The person comes first.** While a finger is on any key the agent gets `BUSY`, and what it does to a screen gets `LOCKED` on a locked device. On a question that only the person can say yes to every key but Back gives `REFUSED`: an agent never says yes to a pairing, to what a mod may do or to one that nobody known signed. Its Back is a no, so a question of an agent that nobody is there for does not keep the next one waiting. What an agent may ask for and never does alone, such as formatting the card or installing a firmware, says `needs_yes` in the definitions. The device then asks the person, with the name of the agent.

**The display says who acts.** Dashes go round the edge of whatever is there, over nothing that can be read, for as long as the agent does something, and for two seconds after. A Back in that time stops the agent and the work that goes on, and does not leave the screen. The next one does, as [nothing of the agent is left](../design/shell.md#a-paired-agent) by then. For ten seconds the agent then gets `STOPPED_BY_PERSON` for all but reading, so what tries again by itself does not undo the Back. After that it may act again, and the person has nothing to switch on.

## The session on the device

**Whoever has the shell has the programs too.** [`crates/programs`](../../crates/programs/src/lib.rs) is between the link and the shell, and knows no hardware: it asks the person, begins the jobs, lends the display, leads the apps and says who acts. `firmware/src/platform/link.rs` gives it the bytes, the card, the flash and the time. After every key, every tick and everything that came, there is one turn of it. Nothing in a turn waits, so a long answer holds up neither a key nor a picture: it goes out in pieces, and a computer that stops reading only keeps its own session waiting.

**Everything in front goes through one order.** `Programs::order` stands in for `Shell::order`, as the numbers of the jobs are those of the link and an app that a program leads has its own steps. What a job says goes back through `Programs::tell`, so that whoever asked for it hears of it too. A key is Back for `Programs::back` first, which stops who acts and then hands it to the shell. One press does one thing: `Link::stop` says no to a press that only starts the time again, and then it is a key of the screen.

**What erases asks each time,** also in words that have no `needs_yes`: the old message for a factory reset, and `factory_reset` and `storage format` on the command line. The no is in front. A command that was typed asks its `y/n` after that, as scripts expect it.

**A program reads that its pairing is gone only when it asks.** Its events end without a word, because it is a stranger from then on. So whoever waits for a job asks for it again after five quiet seconds.

**Who was let in is in the [store](update.md#the-store),** with the hour in which they were here last. It is written a moment after the yes. A battery that is torn out in the two seconds before can take a new pairing along, and an end that the device makes itself waits for it.

Still missing:

- **What the messages cannot say.** The value of a row has no mark for words from outside, and nobody is told what the arrows and Right do, except on a remote, where they are rows. No operation opens a screen by its name.
- **An app that exchanges bytes with a program.** None of our areas does, so that message is refused, and `Link::app_says` waits for one that does.
- **The record is only in memory.** It has the last twelve things that were done, and a restart empties it.
