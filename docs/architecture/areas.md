# How to add an area

An area is one thing that a person uses the device for: remotes, badges, settings. Each has a crate in [`areas`](../../areas) and one line in [the registry](../../crates/catalog/src/lib.rs), and knows no other area. So many can be written at the same time: they meet only in that line and in `Cargo.lock`.

An area is one definition, the trait [`Area`](../../crates/ui/src/area.rs), for the keys, a paired agent, a shortcut and a script. None of them has a list of its own, so none can be forgotten. [`areas/infrared`](../../areas/infrared/src/lib.rs) has files, work and operations. [`areas/settings`](../../areas/settings/src/lib.rs) has many pages from one list of rows, work that watches while a page is on, and questions for what a program may not do alone.

## The steps

1. **Begin.** The crate is there, with `pub type Nfc = Planned`, which shows nothing. Put a type of your own in its place and write `begun` at the end of its line in the registry. Then the simulator and the tests have it, and the firmware does not.
2. **Fill the `Card`:** the name, the title, the icon, the files that it opens, its entries and its operations. `files` is only about who opens a file: an operation on any file, such as `file.copy`, goes to its area whatever the file is. An entry is a screen that a shortcut or a program opens by name, such as `infrared.learn`. The name is for good, because shortcuts and scripts keep it.
3. **Make the area a value.** It is an enum of its screens with what each one needs, and it is the whole state: there is nothing beside it. It has [a room of its own size](#where-an-open-area-is), so what is large in it costs RAM only while it is open. Everything in it [stays](#what-may-stay), which the compiler checks. A long list, such as 100 favorites or what a radio heard, is a window: the rows around the selected one are in the area, and the rest is on the card or in what the work [holds](#what-a-work-keeps). What is longer stays on the card, or is [held](#what-a-work-keeps) for the next work, and the area keeps where it is. When something has no room, a screen says so.
4. **Open it.** `open` and `ask` work on the area where it is, as its `Default` made it, and set only what is another than there: `self.screen = Screen::Opening`. None of them makes an area to give back, because that would be on the stack whole. The room is gone when they say no.
5. **Show it.** `show` gives one `View` with a name, `to.view("learned", &view)`. The picture and what an agent reads both come from it. The name is the same in every language, and the first screen has an empty one. [Interface](../design/interface.md) says which piece to pick.
6. **Write its words** as `Both("Test", "Testar")`, next to where they are used. There is no way to have only one language. An area with many of them makes [a list of its own](../../crates/ui/src/words.rs) with `words!`, and names each one: a `Both` takes 16 bytes at every use of it, before its letters, and a name from a list one or two. What is in the firmware and never on the card is an `always!` list: its words lie there in pairs of letters, which takes half, and can only be read while a picture is made, with `say`. Each row of a list does that in [`Sight::lend`](../../crates/ui/src/area.rs), so that a long list needs no more room than a short one. Those that every area needs are in [`words::common`](../../crates/ui/src/words.rs), such as `NOT_ALL` for the last row of a list that has more than fits. A text that came from a file, a radio or a person is a `Name`, and then an agent is told that it is not ours.
7. **Answer the keys.** `touch` does what OK does when `is_ok` says so, and never because of the key. A key that comes too soon, or that went down for another picture, does not get here: [the shell](../design/interface.md) keeps it back, and no area has a guard of its own. It gives a `Step`: a change here, `Leave`, `Go` to [another area](#another-area), or `Card` when [the card is in the way](#the-sd-card). `is_unsaved` says whether something here would be lost if the area closed now.
8. **Say what is to be done, and do not do it.** An area knows no hardware. `work` gives a value with all that whoever does it needs, such as the file and the place of the key in it, and `heard` gets what came of it. Of a list that can be long only the rows around the selected one are asked for: [`Window`](../../crates/ui/src/window.rs) keeps them, and says when others have to come. To stop is to have another `work`, or none: `stop` ends any work that a screen has, also one that its `nature` says nothing of, such as reading a file. A picture has to say that a key begins it: `Action::sends` for what sends, and `commits` for anything else above listening. A build for tests stops where a key wants such a work and the picture did not say so, because nobody would ever do it.
9. **Answer a program.** `ask` gets one operation of the card and opens the area where its screen shows that. The `work` is the same as for a key, and so is the code that does it. `found` is what it gave. Areas can share an operation, as those of tags share `tag.read`: one that gets a technology or a file of another area answers `Unsupported`, and the shell asks the next one. `Invalid` is for a request that is of this area and wrong, and nobody else is asked. What is found has to fit in one message, so a long list, such as the tasks, is asked for from a place in it. While a program's work goes on, `nature` has to say so, also on a screen that says nothing for a person: without that, the first Back does nothing. An operation that only reads what the area knows while it is open, such as `login.read`, opens nothing: `answer` gives its reply. One that has nothing to show and takes work, such as reading a setting from a file, is a work [without a screen](#without-a-screen).
10. **Keep settings with [`options!`](../../crates/ui/src/options.rs).** A field is a `bool`, a `Choice` with a name for each value, a `Number` in a range, a `Text` or a color, and is written with its first value, which is a constant, and its words. That is all: the screen, a program and the file read and set it by name, and who says something else hears what it could be. `@person` is for one that no program may change. What more than one area goes by is a [setting of the device](#what-is-of-the-device).
11. **Give its `scenes`,** one for each screen and for each way that it can go wrong, with made-up things in it. The pictures of `cargo screens` come from there, and so do [the checks](../../crates/catalog/tests/screens.rs) for all areas: the words fit in both languages and both ways to hold the device, also after a child pressed anything, Back leads out, and what an agent is told is what the person sees. A row that is only for the person, by `Nature::is_only_for_person` or on a question, is refused to an agent and still read by it. A scene of something that sends is drawn as it is given, by `Shell::of_scene`: nothing begins with it. A screen that looks different with another setting of the area is in `scenes_with`, which gives the settings along.
12. **Test what it does,** with a pretend port in the place of the hardware, as [infrared does](../../crates/catalog/tests/infrared.rs): the same thing with keys and as an agent, and with each work that finds things interrupted and [begun again](#a-work-begins-again). `Device` in [`tests/device`](../../crates/catalog/tests/device/mod.rs) has the fingers and the clock for that, and `rows` for a list that an agent only gets in parts.
13. **Finish.** When what is there is of use to a person, take `begun` away.

An operation or a kind of thing found that the protocol does not have yet goes into the `.proto` files first ([Agents](agents.md#one-source-for-every-type)). Each area has twenty numbers of its own there, by the table at the top of [`oxi.proto`](../../crates/protocol/proto/oxi.proto).

## Areas that share screens

A card, a contact key and an NFC tag are read, saved, used, copied and renamed the same way, so those screens live once in [`oxiflipper-tags`](../../crates/tags) and each tag area embeds them. The area says with the `Tag` trait what it has in hand, shows one of the shared screens where its own would go, and keeps its own `Work`: the shared screens know no hardware. A shared screen takes the name of the area before its own, such as `rfid.found` or `ibutton.found`, so each area owns its pictures. The lists that several of them share — the card tools, a new card, and unlocking — are in `oxiflipper-tags` too, and a row of one opens only where an area on this device has that screen. The operations of a tag area are shared the same way (step 9): `tag.read`, `tag.facts`, `tag.save`, `tag.edit`, `tag.use` and `tag.copy` are of every kind of card and key, and `rfid.*` are of 125 kHz alone.

## What does the work

Whoever has the hardware asks the shell after every key, every tick and every event, and needs to know nothing else about an area. Each job has a number, the one that the link counts, and two works that are equal are two jobs:

- **`Shell::order`** gives a `Ticket` of what to begin now, once, with a `Permit` when it sends, writes or erases. It gets a function that gives the number. When that has none, because the job before still ends, the work waits for as long as its screen says that it is done. One that nobody asked for in time is not sent later.
- **`Shell::whole`** has the work of a ticket, for whoever begins it. When there is none, it says how the job ended: its screen is gone, or no memory is left for the work. The shell itself keeps only the ticket: which area and which part, a number, and what the work needs of the hardware.
- **`Shell::ask`** is the same for what a program asks for by the name of an operation. The link has the number already.
- **`Shell::order_beside`** is `order` for [what goes on beside the screen](#beside-the-screen). All the others here are for both, by the number.
- **`Shell::change`** gives another value for a job that goes on, once: see [below](#a-work-that-changes).
- **`Shell::bring`** is for an operation that adds something to the job of another one, as `serial.pass` does for `serial.open`.
- **`Shell::wants`** says whether a job is to go on. When it does not, the work ends at once. A command, such as one press of a key of a remote, still goes out whole.
- **`Shell::stop`** is for whoever ends a job from outside, such as `job.stop`. The screen does what it does for Back.
- **`Shell::tell`** brings back what was found, how far it is and how it ended. What comes of a job that nobody wants any more goes to nothing. The last thing is always `Told::Over`, also for a job that nobody wants. When its screen still wanted it, the shell stops it there, so no area has to see to it that nothing says "Sending" after the end.

**A `Permit` is the only way to send, write or erase.** Whatever does one of these takes a reference to it. Only the shell makes one, from a key whose picture said so or from a paired agent, it cannot be copied, and it goes with its work. It says who did it, for the record, and `Permit::program` has the name of the program, when it is known: whoever has the link gives it with `Shell::acts_for` before each thing that the program asks for. A test gets one the same way, by pressing the key.

**What sends goes on only while the person is told of it.** An answer to `heard`, `tick` or a key keeps it on when it is `Stay`, `Progress` or `Heard`. Any other change stops it, unless it came of a key that sends, and so does Back. So a page over something that sends, such as the log of a card that is being used, is left with OK.

## A work that changes

A radio gets another frequency, a script gets an answer, a reader pauses. The area only has another value in `work`, and `Work::becomes` says that the one that goes on can take it. Then the job keeps its number and its `Permit` is for nothing stronger, and whoever does it gets the new value with `Shell::change`. Without `becomes`, or when the new value is stronger, the job ends and another one begins. An answer has a number in it, so that the same answer twice is two.

**What a program brings for a job that goes on** comes to the area with `Area::takes`, from `Shell::bring`, and is in the next value of its work. So bytes for a port that is open go the way of any other change, and no program reaches a port that a person opened. What went out is told like anything else that was found, and until then the next bytes are `BUSY`. `areas/pins` does this for `serial.pass`.

**What Back stops says how much it did.** The work says how far it is with `Told::Progress`, and `stop` leads to a screen with that number when it is worth reading: "Stopped, sent 3 times". What was on its way still goes out, so the area hears the last number with `stopped` once the job is over. `areas/infrared` does this.

## Beside the screen

What goes on while the person looks at something else is one of a [closed list](../../crates/ui/src/beside.rs), and there is one of each at a time. So nothing can go on that nobody sees: each has a mark in the status line, and what lasts has a row in the quick panel, too.

| `Beside` | Who wants it | How it ends |
| --- | --- | --- |
| `FiveVolts`, `Beacon` | A switch: `around.turns`, from a key that `commits` or `sends` | The same switch, or its row in the panel. A restart ends the 5 V, and the beacon comes back |
| `Disk` | A switch as well: "To the PC" on a disk image of `areas/files` | The same, or the computer ejects it, or the cable comes out. A restart ends it |
| `Listening`, `Gps` | An open area, with `Area::beside`, for as long as it gives a work. It at most listens | With the area. Behind the panel and the lock it pauses |
| `Lock` | The dolphin behind the lock, while it is seen. Whoever does it reads from the card, as for the screen of home | With the light, or when something is over the lock. It has no mark: it is what the person is looking at |
| `Asked` | A program, for an operation without a screen | By itself, or with Back |

- **What a switch does is `Area::lasting`,** of one area, from its options and not from its screen, because the area may not be open. `around.is_on` and `sight.is_on` say whether it is on. When it fails it is off, and nothing says otherwise.
- **What a switch does is of a closed list too,** [`Lasting`](../../crates/ui/src/beside.rs), and so is what it finds. It goes on while its area is closed and an app has all of the memory, so the shell keeps it itself, and it is no work of an area. `Area::work_of` makes one of it, for its needs and for whoever does it.
- **What a switch finds comes to `Area::lasted` first,** with the options, because no screen has to be open for it. What the person has to know goes back as an `Arrival`, which the shell shows when no screen said it. `areas/files` does this for a disk image: where a computer has it now is in its options, and a cable that was pulled is a notice wherever the person is.
- **One that was turned off is not over yet.** `around.is_at_work` says so until its last word, and its screen waits for that, so nobody hears that a file is theirs again before it is.
- **What an area draws behind the lock is `Area::backdrop`,** of the first screen, which is always there. It gets a canvas and no keys.
- **What one finds comes to `heard`** of the area that wanted it, also while that is under another one.
- **All that a program has there ends with Back,** as what it has in front, and with the lock unless the person [lets programs work there](agents.md#who-may-act). A switch that the person turned on as well is theirs.
- **The one in front comes first.** When both need the same radio, whoever runs the jobs ends the one beside and says `Shell::gave_way`, not `tell`. It begins again as soon as it can.

## Without a screen

An operation that has nothing to show is in `Area::DOES` and gives its work with `Area::does`, and whatever is open stays open, also with a finger on a key. It never sends. `gave` turns what it found into the answer, which `Shell::found_by` has for that number until the next one begins. One runs at a time, and it takes nothing from anybody: where it needs a part of the device that the work in front or another one beside it has, the program hears `BUSY`. The same holds for a screen that a program asks for by name while something goes on beside, and then nothing opens.

## The SD card

**No area has words of its own for a card that is not there.** When a work fails, `CardTrouble::of` says whether the card is the reason, and the area gives that as `Step::Card`. A screen of [the shell](../../crates/ui/src/sdcard.rs) comes over it, with the name of the area or of the file as its title, and says what is wrong and what helps: no card, taken out, not read, full and by how much, the folder full, locked, or a file of somebody else in the way of the log. The area is as it was under it. What is about one file, such as one that is damaged or of another kind, is still for the area to say.

- **What reads begins again by itself** when the card is back. What writes waits for a key: "Try again" calls `again`, and the work begins with that key. A copy that already began is the exception: `areas/files` keeps its job, says that it waits, and goes on where it was when the same card is back. With another card it ends.
- **With another card** the area opens from its start, unless something in it `is_unsaved`.
- **`Shell::sd_card`** is how whoever has the card says how it is, and every open area hears it with `Area::sd_card`, for what it keeps, such as the room that is left.
- **`Shell::lacks`** says how many bytes were missing, before the job ends with `FULL`. A program gets the same number as `missing_kb`.

| Problem | The card |
| --- | --- |
| `NO_CARD` | is not there |
| `CARD_UNREADABLE` | is there and cannot be read |
| `FULL`, `FOLDER_FULL` | has no room, or that folder has none |
| `CARD_LOCKED` | can be read and not written |
| `IN_THE_WAY` | has a file with the name of the log that keeps saving safe |
| `DAMAGED` | is fine, and that file is not |

## A work begins again

When the quick panel, the lock or something of an agent comes over a screen, what goes on there is over. When the screen is on again and still wants the work, `Shell::order` gives it again, as another job, and it goes through the folder or the file from its start. `Order::by` says whose it is, and that is still who first asked for it. When the person stopped the agent that did, it does not begin again: the shell calls `stop` on that screen. What sends, writes or erases is the exception: only a key or an agent begins that.

- **What the work gives again goes away first.** The shell tells the area with `begins` whenever a work begins, the first time too. `areas/files` empties its list there, or each file would be in it twice. What comes only once stays, such as the keys of a remote that were learned.
- **What is half done belongs to the work,** and is gone with it. So whoever does it makes that new for each job, as `Hearing` in `areas/infrared`, and never puts it in `Held`.

## What goes on without its area

The beacon of [`areas/find`](../../areas/find/src/lib.rs) goes on behind the lock, after a restart and without a card. It is a switch [beside the screen](#beside-the-screen), and what goes on is cut in two. The device has [`Finding`](../../crates/ports/src/finding.rs) in its flash and all that it takes in its own store: the tag, whose it is, how it is sent and the next keys. The [`Keeper`](../../areas/find/src/keeper.rs) is in the part of the area, and there for as long as a work of it: it reads the files of a person and keeps the one that Momentum goes by. The shell says whether the beacon is on and whose it is.

- **The keys last for good.** A file can have several, each for a quarter of an hour. The store has room for the first twelve of them, beside the longest settings that all areas can have. With no more than that, nothing else is needed, ever. When there are more, the area writes them once to `apps_data/findmy/keys.bin`, all of one length, and the device reads the one whose turn it is. So with 672 keys nobody hears one twice in a week, also when nobody opens the area for a year. Without that card it goes round the twelve of the store, which takes three hours, and it never falls silent.
- A `Permit` is for one work, so whoever begins the beacon makes a [`LastingYes`](../../crates/ports/src/beacon.rs) of it, and the port asks for that. After a restart it comes from what the person left on.
- **The switch of the device counts over the one of a card.** It may be another card, and only the person takes back what they turned on. The switch in a file only counts for a device that has no tag yet, such as one that had Momentum until now. Any other change that somebody made to the file counts, once the area looks at it: the device keeps the sum of what both agreed on last.
- When an app has the beacon, or the second core cannot send one, the switch stays where the person put it. The screen says that it is paused and why, and it goes on by itself.
- What an agent turned on is over with its link, with Back, and with the lock when no program may work there. To make it last takes a key of the device: the switch, turned by the person as well.
- A program turns it on and off without a screen, with `find.start` and `find.stop`. They go through `Shell::turn_for_program`, so the mark, the row and Back are the same as for a key. Neither needs the part of the area, and `find.read` does not either.

The 5 V of `areas/pins` do not go through there yet: they last as long as the work that gives them, with no mark and no row.

## What a work keeps

What one work finds and the next one needs can be too large for a screen: the 1,024 lengths of a raw signal, or a dump of 4 KB. An area names it as its type `Held`, whoever does the work has it, and a screen has only the place of it in there. [`areas/infrared`](../../areas/infrared/src/held.rs) learns a signal into it that no protocol knows, and sends it from there with no card.

`Shell::lend` gives it to whoever does a work of the area at `Order::place`, and `Shell::give_back` takes it. While it is lent nobody else has it, and the area does not go on the card. It is empty when another area opened there. So an area that is still under another one finds what it had when the person comes back.

## What a work needs

`Work::needs` says which hardware a work takes: a radio, the cable, the pins. It is a `match` of all works with no `_`, so a new one does not compile before somebody said it. Whoever runs the jobs goes by this, and knows no area.

## Where an open area is

**The platform gives the memory, and each area says how much.** [`Memory`](../../crates/ui/src/memory.rs) gives a place for one value of a type, as large as that type, and code. There is no limit that is the same for all, so a small area pays nothing for a large one. An open area has two places: its room, with the area and the works that somebody has a ticket of, and what its works hold. On the device both are in the [arena](modules.md#memory), and on a computer they are on the heap. The smallest room, of 500 bytes, is that of the login (measured with the compiler for the chip, December 2026).

**The room of the first screen is always there, so it has only what shows now.** It takes 4,780 bytes, and 1,027 of them are the picture that the dolphin stands on, which has to be there when a screen closes. The rows of a tab, the next picture of an animation and the record of a problem are in [one place](../../areas/home/src/memory.rs), and the last work that began has it. So the tabs read their rows again after the dolphin was on, and say `Opening` until they are there. The rows are packed: all of a window fit with paths of an ordinary length, and with the longest ones those stay that are nearest to the person. What only an area over it needs, its works beside the screen and what it says while its code is away, is in no room of the first screen: see `Memory::Extra`.

**Code and state are apart.** What an area does is a [`Door`](../../crates/ui/src/door.rs), which has no state and works on the area in the room. So the code of a part can go and another can come, and what the person did stays where it is. It is the same whether the code is in flash or came from the card.

**The shell knows no area.** It is in flash once, and has the code of whichever part is open behind the same [`Gate`](../../crates/ui/src/gate.rs), which the compiler makes from the door in the part itself. What goes through it is an address and a [`Label`](../../crates/ui/src/cases.rs): of which area it is, which of its values, and its size and alignment. Only the code of that area looks behind it, and a label of something else gives nothing. A part makes the works of its area. All of a work [stays](#what-may-stay), so the shell copies it as bytes, also while no part is there. It never compares two as bytes, because nobody says what is in the gaps between their fields. That does the gate of the part that is open, because nobody compares two works while none is. So what an area adds to the shell are its lines in the registry. The numbers of the works stay outside, because who gave which number must not depend on the code that is there.

- An area that is not cut writes nothing for this: `Whole` is its door, and leads to the methods of `Area`.
- A door has no jobs. A job borrows what it holds while it waits, and safe code cannot keep it in the room that it borrows from. So each part has a function of its own that does its works.

**The device makes room by itself.** Nobody is asked what to close. First the code of what is under others goes, from the lowest on, and its room stays. Then the lowest area folds to a `Spot`. One that has none, or that would lose something, is put on the card byte for byte and comes back as it was. Only when all of that is not enough the new area does not open. What a program asks for never shortens the way back of the person.

**While code is on its way** the system has a [`Loading`](../../crates/ui/src/loading.rs): where to, what it was asked for, and since when. `Memory` answers `NotHere::Waits` at once, and whoever loads says with `Shell::arrived` how it went. One part is on its way at a time. No area has a line for this:

- **What came of an errand waits here,** in the one place that there is for an answer, until the code of whoever asked is back. `returned` gets it then, so an area never hears of anything while it has no code.
- **What a key allowed stays in the shell,** with the time of the key. [What a person sees](../design/shell.md#what-opens) says how long it counts. When it does not count any more, a `Route::Use` becomes a `Route::File`, so an area that uses a kind of file at once also opens it.
- **What does not come is a screen over whoever asked,** with the reason and "Try again". It is not `Returned::NotOpened`, which is for what can be known without the code: nobody opens this, or there is no room.
- **A program hears `BUSY`** from `Shell::ask` and `Shell::open`, and nothing of its request is kept but the `Yes`. The link keeps it, looks at `Shell::waited` as often as at `order`, and asks for the same again, with the same number, once that is `There`. It has a second for that. With `Not` it answers with that reason.
- **An area that a job lent its works from** cannot go to the card, so what needs its room waits for `give_back`. What only an open area wants, such as listening, has no end, and nothing waits for that.

## What may stay

A part that goes takes its fixed words, its tables and its functions along. A reference to one of them would then lead to something else, and the compiler does not know. So whatever is kept beyond a call is [`Stays`](../../crates/stays/src/lib.rs), and no `&'static` and no function is: the area, its works, what they find, its options, what it holds, and everything in the shell. `#[derive(Stays)]` says it of a type, and does not compile when a field is not.

| In the place of | Keep |
| --- | --- |
| `Both` | `Words`, made with `.into()` and read with `.of(language)`. Better, which one it is of the few that there are, as an enum |
| `&'static str` for the name of a setting or a screen | An enum with a `name()` |
| A slice of a table, or an entry of it | An enum, or its place in the table |
| `&[".nfc"]` in a `Thing` | `Kinds::of(&[".nfc"])` |
| A title of ours in a `Pick` | `Title::Ours(WHICH.into())` |

Whoever still has an area of before brings it over with this table, with `needs`, with `Default` and an `open` and an `ask` in place, and with its errands and kinds of tags in [`LEADS`](#parts). The compiler asks for each of them.

## Parts

An area whose code does not fit in a part is cut in groups of scenes, and each is a part. [`areas/badusb`](../../areas/badusb/src/one.rs) has two: the list of scripts with the options and the keyboards, and one script from its text to its last letter. An area that fits is not cut, because each cut is a wait for the card, and what both parts lead to is on it twice.

How it is written:

- **`PARTS`** is how many, `part()` says which one has the screen that is on, and `code()` gives the door of each where all of the code is in the program. The first part is the one of `Whole`. Each other one is a type of its own with the trait `Door`. Where the scenes of all parts go by the same rules, one door is written once for a type that a trait tells the scenes, the questions and the works of a part, as in [`areas/pins`](../../areas/pins/src/part.rs) and [`areas/diagnostics`](../../areas/diagnostics/src/part.rs). What the other part has is then nothing to it, and its code stays out.
- **`LEADS`** says what leads to a part that is not the first one: an entry, an end of a file name, an operation. An operation that names a file goes to the part of that file, unless it has a line of its own. The errands that the area does and the kinds of tags that it reads are only there. The device goes by this and by the cards, which are always in flash, so it never loads a part to hear that it is the wrong one. Two areas that say the same do not compile.
- **`Lead::Kind`** is the name of a kind of card, tag or key. An operation can be about one that is in no file, such as writing a number that a program knows, and then this name says whose it is. The part is still the one of the operation. A kind that nobody names is of the first area that does the operation.
- **To go to a scene of another part** is to put that scene in the area, as to any other. The code changes, the room does not, so what was read in one is there in the other.
- **What every part would bring along again is behind a port.** There is one file system, with whoever has the card. The files inside a disk image go through the same one, by the port [`Images`](../../crates/ports/src/card/image.rs), because a second one in a part takes more than half of its room.
- **`RESIDENT`** is the part that stays in the flash where the others come from the card. It is for what the display shows while the area's own work needs the memory. [`areas/scripts`](../../areas/scripts/src/running.rs) has one: a script that runs leaves no room for a part. It is also for what has to work without a card: when the part that a place belongs to does not come, this one is asked whether it opens that place, and [`areas/settings`](../../areas/settings/src/plain.rs) does that with its small page.
- **`retreat`** goes back to the scene before. It is for Back while the code of this scene is on its way or does not come. The shell remembers which part led there, brings that one back and asks it, because no other code is there that knows the scenes. One that says no is left. An area that `is_unsaved` is not: Back stays there until the code comes.
- **The works are cut like the scenes.** Each part has its own function that does them, with only the ports that these use, and whoever runs a work takes the one that its ticket says.

Where to cut:

- **By what a person sets out to do, and where they pause.** Infrared has seven parts: to use a remote, to learn one, to find one that is lost, to change one, to save, to make one of a library, and what only a program asks for. Reading a script and typing it are in one part, so the key that says yes to it waits for nothing. A script that is paused goes on after the list was open, because where it stopped is in the area and in its `Held`.
- **By what it is about, when that is still too much.** NFC is also cut by the family of the card, and there one job can need [two parts](modules.md#a-job-that-needs-two-parts), one after the other.
- **What saves or erases is in the part where the person asked for it.** Then no loading is between the key and the card.
- **What a program gets is given by the part that found it.** The screen that says how it went belongs to whoever did the work, and nothing is loaded to say it. A card of NFC that was used does not do this yet: its menu comes back, from another part.
- **Whatever two parts both lead to is in both.** A part is asked for nothing but its own scenes. The picture of a screen, the reader of a file and the protocols are in each part of infrared, about 55 KB of it. So two parts that become one save a file on the card and no memory.

What is never in a part is what answers while no area is open: the guests of the card, the switches of `lasting`, and `does`. `areas/parts` is where parts are repaired.

## Another area

An area knows no other one. It gives `Step::Go` with what it wants, and hears with `returned` what came of it:

- **`Route::Spot`** goes to a place in the device: an area or one of its entries, what it is about, such as a folder or a pairing, and the row to begin on. `Route::to("settings")` is the short way to say one with only a name.
- **`Route::File`** goes to the area that opens this file.
- **`Route::Use`** goes to the same area, which uses or sends it at once. The key of that row said that it sends, and its permit goes along. The work is of the area that opens, and when it is over that one leaves by itself. When its code came [too late](#where-an-open-area-is) it is a `Route::File`.
- **`Route::Errand`** asks for what one area does for all of them, and waits for the answer.

| `Errand` | What comes back |
| --- | --- |
| `Pick`: a file or a folder, with a title and the ends of names that count, which a script may bring while it runs | `Path` |
| `Delete`: a thing, with all its files | `Trashed` with the number to undo it by, `Deleted`, or `NotDone` with the reason |
| `DeleteMod`: the same for a mod, by the path of its file | the same |
| `Name`: another name | `Path`, the new one |
| `Place`: another folder | `Path`, where it is now |
| `Details` | nothing |
| `PickMod`: a mod or a script among the mods, for a favorite or an arrow | `Picked`, with what leads to it |

`Returned::Left` is a no to any of them: the person left things as they were. The question, the result and the reason of a failure are screens of the area that does the errand. So whoever asks has none of its own, and only changes its list. `areas/files` does all of them but `PickMod` and `DeleteMod`, which `areas/mods` does. Each area says in its [`LEADS`](#parts) which ones are its own.

**A mod opens in one place.** The menu, the files, an arrow and a favorite all lead to `areas/mods`: with `Route::File` for a file, and with the spot `mods.open` about its id for one that is on the card. Whether the person trusts it, that it transmits and why it does not run are asked and said there, and nobody else has a screen for that. The work of that screen goes on until the mod closes. The mod has the display meanwhile, and the person comes back to where they opened it.

**A mod opens files, too.** Its package says which ones, as the end of a name, `.wav`, or a folder with an end, `subghz/playlist/*.txt`. No area knows that list, because it is another one on each card. So `Route::File` tries the areas first, and what none of them opens goes to the one with `Kinds::ANY` among its files, which is `areas/mods`. It asks whoever has the mods (`Among::Opening`): with one it opens at once, with two or more the person chooses, and with none it goes back with `Step::NotOpened`, so that whoever has the file says what is missing. `areas/files` knows the name of the mod for the kinds that Momentum has.

**A mod is shown as its package says.** The menu and the tabs of home ask for the names and the pictures of the mods that are in sight, after their rows are there. One without a picture has the icon of an app, `Icon::App`, and never the one of the place where all of them are.

**However deep the person goes, each Back is one step of the same way.** Three areas are open at once over the first screen. When a fourth one opens, the lowest one [makes room](#where-an-open-area-is). When it says where to [`fold`](../../crates/ui/src/area.rs), a `Spot` stays of it, and it opens again from there on the way back. So a list folds to its folder and its row. A screen with something that is nowhere else, such as a remote that was learned and not saved, goes on the card as it is. Two of them are kept at a time. When the person goes deeper than that, the way back gets shorter from the bottom, by a screen that had nothing to lose. When nothing can make room, the new area does not open, and the one that wanted it says `TOO_MANY`. A program never shortens the way back of the person: it hears `TOO_MANY_OPEN`, which says that it has to go back first.

**A screen that a program opened gives its place to the next one.** So a program that sends ten signals in a row leaves the person one Back away from where they were. It stays once somebody used it, or while `is_unsaved` says that something would be lost with it: a remote that was learned or a card that was read does not come again when somebody asks for it.

**One key opens one area.** `Go` only counts as the answer to a touch. An area that wants a file and then a folder asks for the second one when the person pressed something, and not from `returned`. A build for tests stops there.

**What home does now and then is an area of its own, `mine`, that comes from the card.** The menu in the style that the person chose, the pages where the lists and the arrows are put together, the passport of the dolphin, and what an update or a problem left to read all want a card anyway. So does the first start, which comes over home as soon as it is known that the card has our parts: a device without one begins at home, and starts for the first time with the first card that has them. Home keeps what has to be there at once: the dolphin, the tabs and the clock. It leads to the others by their name, as to any area, so Back comes from each of them to the row that led there. Without a card, or while its parts are not there, home has the tabs also for who chose a menu.

**The first screen is never on top of anything, and is as the person left it.** To go to `home` by name closes what is open, and the tab and the row are still the same. While something there `is_unsaved` a program hears `BUSY` instead, because it does not see what it would throw away. `home.more` opens that tab of it. A row of an area that is not in the build is not shown, so an area that has a row for another one asks `has` of what it was given first.

**After a save an area can lead to another place** with `Step::Instead`, also when no key asked for it: a key that was read and saved leads to the list of the saved ones, with that one selected. The area that gives it closes. When that place is in the first screen and the person came from somewhere else, they go back to where they came from instead. It never sends, and an area does not give it for what a program asked for.

## What is of the device

Some things belong to no area, because several go by them. They are in [`Settings`](../../crates/ui/src/settings.rs) and [`Favorites`](../../crates/ui/src/favorites.rs), and an area has them in what it gets with each call: `around.settings()` and `around.favorites()`, and `sight` to show them.

**A setting is one line,** of the device as of an area: its key, its words, its first value, what it can be, on which page the person finds it, whether it counts at once, and whether only the person may change it. So the page, a program and the file have no list of their own. The keys are `lock.after`, `mods.send` and `connection.by_cable`, with the name of the group first. Only what is not as it came goes into the file, so a better first value in a later version gets to whoever never touched it. The passcode is no setting: no program reads it and it is in no file. It is in the record of the lock, below.

- `Shell::each_setting` gives all of them, and `Shell::change_for_program` changes one. A program that may not hears the name of the page, to tell the person. [`answer`](../../areas/settings/src/answers.rs) of the area of the settings makes the replies to a program from these two, whatever screen is on.
- What the person reads for a setting is not with its value: `Shell::words_of` has it. Who calls that has the words of every setting, so only what comes from the card does: the pages, and the code of those replies, which [`Counter`](../../areas/settings/src/counter.rs) has brought when a program asks. Only what the person alone may change has its words in the flash too, for the question about it.
- `Shell::has_settings_to_keep` says when to write the file: two seconds after the last key, so that going through the values of one writes once, and at once when the device locks or turns off. `Shell::each_setting` gives them and `Shell::bring_back` takes them. One that is damaged, or that this version does not know, changes nothing.
- That is also when a program hears of it: [`News`](../../areas/settings/src/news.rs) says what is another value than the last time.
- The alarms are settings, too, and [`Ringer`](../../areas/settings/src/ringer.rs) rings them, whatever screen is on. It hears of the clock after every `Shell::tick`.
- `Shell::lock_to_keep` gives the record of the lock, which has the passcode, the count of wrong ones, whether the device is locked and whether everything is being deleted. It is one value, because half of it is worth nothing. Whoever has the flash writes it at once, not with the settings, and answers with `Shell::lock_is_kept`: [no wrong passcode is said to be one before that](../design/shell.md#behind-the-panel-and-the-lock). It is asked for once more before the power goes. `Shell::bring_back_lock` takes it before `Shell::start_up`, and also takes that it cannot be read, which [opens nothing](../design/shell.md#behind-the-panel-and-the-lock). A device that never kept anything starts without it, and gets one at once.
- `Shell::is_erasing` says when to delete everything. The card goes first and what is kept in the flash last: without the record, a cut would open a device that is half erased. Then the device starts again with [a new record](update.md#the-store) that says what is gone, and `Shell::bring_back_lock` takes it as any other.
- `Shell::lock_news` is the one place that the link hears from whether the device is locked, once at each change.

**A favorite is a `Target`:** a thing, a mod, a file, a folder, a screen or something that the device does. The paths, up to two hundred, stay on the card, because they would be 51 KB, and in RAM there are 4 bytes for each. With these an area knows at once whether something is one, and on which row. Each change is made there at once and waits as an `Edit` for whoever has the file. Whoever renames, moves or deletes something says so with `moved` or `remove`, which gives the row that it had, and nobody else has to. As one area does each of these for all, that is one place.

## What comes by itself

A question of a pairing, a battery that is almost empty and an alarm come over any screen. Each is a `static` that has the trait [`Guest`](../../crates/ui/src/guests.rs), and is on the card of its area. It says what it shows, how much it matters and where a yes leads, and nothing of when it comes: that is [in the shell](../design/shell.md#what-comes-by-itself), once for all.

- **`Shell::come`** lets one come and gives it a number. What is different each time is in the `Arrival`: who asks, what it is about and a number. A name that does not fit is no arrival, because nobody says yes to half of one. There is room for four at a time, in 1,056 bytes, and a fifth is `BUSY`.
- **`Shell::reply`** gives what the person said, once, to whoever has the number: `Yes`, `No`, `Right` from a guest that says `takes_right`, `NotAnswered`, `Locked`, or `NotDone` when what the yes leads to did not open.
- **`Shell::withdraw`** is for whoever does not wait any more.
- **`Guest::left`** is for one that counts down: how much time it had as it came. The shell keeps the count and its screen gets the bar from `Shown::left`, so whoever let it come calls once, and not each second.

How an erase of everything went is one too. The device started again since, and the area is not where it was, so whoever starts it lets `oxiflipper_area_settings::wiped` come with what the start before left behind.

**An operation that no program ever does alone** says `needs_yes` in the `.proto` files, and one guest says that it is the question for it. `Shell::come_for` lets that come, and `Shell::ask` takes the `Yes` that it gave, for that operation and no other. The link does not do this yet, so such an operation is still planned.

**A work whose page says all that it sends,** as the one of a script does, says `has_one_yes`. OK on that page is the yes for the whole run, through every screen that it shows, and nothing is asked after that. Its `Nature` says that it sends for as long as it may.

**A work that finds out while it runs what it wants to send** asks with `Shell::lets`. When that says `NotYet`, the work tells its screen, which becomes a question with the same `work`, and says what the person answered with `around.lets`. The work asks again and has its `Permit`, or a no. A yes counts once. That one yes is enough for the rest of such a work is only so for sending, where the setting for programs is to ask once.

**A work that asks about several things, one after the other,** as a login key does for each site, needs more: the next question may be on its way to the screen as the person answers the one before. It goes by [`Asking`](../../crates/ports/src/asking.rs), which takes an answer only once the screen has the last question. Whoever has the screen says there with `seen` that it told the shell of a question, and while `is_open` it asks `Shell::lets` and gives what comes.

**A screen that the person leaves open to use something else** says `stays_open` in its `Nature`: a login key waits for a site on the computer. The device does not lock by itself there, and the display goes dark as usual. One that listens for the person says `listens_locked`, and goes on [behind the lock](../design/shell.md#behind-the-panel-and-the-lock).

**A mod that wants to do something for the first time** does not ask by itself. Whoever runs it lets `oxiflipper_area_mods::question` come, with the name of the mod and what it wants, and goes by the reply. What a mod may always do is written down with a yes. A yes to sending is for that one time.

## An area on the card

An area whose code is [loaded from the card](modules.md) has the same definition, and opens through the same [door](#where-an-open-area-is). What crosses it is a value, or a call that is over when it returns. An area gives a `View` and never draws: one with a `Content::Drawing` would need a copy of all of `crates/design` in its module. This is enough for Bad USB and Pins, which show and do the same from memory as from flash in a trial with the shell of the device ([`module_test`](../../firmware/examples/module_test/store.rs) has a `Memory` that does it). [One line](modules.md#to-add-a-part) makes a part of an area. In the firmware [`rooms.rs`](../../firmware/src/rooms.rs) is the `Memory`: the areas that are begun have their code on the card, and what an open area knows goes there when somebody needs its memory. When nothing else is open and it still does not fit, whoever asked hears that at once, and no code is loaded for it.
