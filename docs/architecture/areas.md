# How to add an area

An area is one thing that a person uses the device for: remotes, badges, settings. Each has a crate in [`areas`](../../areas) and one line in [the registry](../../crates/catalog/src/lib.rs), and knows no other area. So many can be written at the same time: they meet only in that line and in `Cargo.lock`.

An area is one definition, the trait [`Area`](../../crates/ui/src/area.rs), for the keys, a paired agent, a shortcut and a script. None of them has a list of its own, so none can be forgotten. [`areas/infrared`](../../areas/infrared/src/lib.rs) has files, work and operations. [`areas/settings`](../../areas/settings/src/lib.rs) has many pages from one list of rows, work that watches while a page is on, and questions for what a program may not do alone.

## The steps

1. **Begin.** The crate is there, with `pub type Nfc = Planned`, which shows nothing. Put a type of your own in its place and write `begun` at the end of its line in the registry. Then the simulator and the tests have it, and the firmware does not.
2. **Fill the `Card`:** the name, the title, the icon, the files that it opens, its entries and its operations. `files` is only about who opens a file: an operation on any file, such as `file.copy`, goes to its area whatever the file is. An entry is a screen that a shortcut or a program opens by name, such as `infrared.learn`. The name is for good, because shortcuts and scripts keep it.
3. **Make the area a value.** It is an enum of its screens with what each one needs, and it is the whole state: there is nothing beside it. It has at most 4 KB, which the compiler checks, because every open area takes the room of the largest. A long list, such as 100 favorites or what a radio heard, is a window: the rows around the selected one are in the area, and the rest is on the card or in what the work [holds](#what-a-work-keeps). What is longer stays on the card, or is [held](#what-a-work-keeps) for the next work, and the area keeps where it is. When something has no room, a screen says so.
4. **Show it.** `show` gives one `View` with a name, `to.view("learned", &view)`. The picture and what an agent reads both come from it. The name is the same in every language, and the first screen has an empty one. [Interface](../design/interface.md) says which piece to pick.
5. **Write its words** as `Both("Test", "Testar")`, next to where they are used. There is no way to have only one language. Those that every area needs are in [`words::common`](../../crates/ui/src/words.rs), such as `NOT_ALL` for the last row of a list that has more than fits. A text that came from a file, a radio or a person is a `Name`, and then an agent is told that it is not ours.
6. **Answer the keys.** `touch` does what OK does when `is_ok` says so, and never because of the key. A key that comes too soon, or that went down for another picture, does not get here: [the shell](../design/interface.md) keeps it back, and no area has a guard of its own. It gives a `Step`: a change here, `Leave`, `Go` to [another area](#another-area), or `Card` when [the card is in the way](#the-sd-card). `is_unsaved` says whether something here would be lost if the area closed now.
7. **Say what is to be done, and do not do it.** An area knows no hardware. `work` gives a value with all that whoever does it needs, such as the file and the place of the key in it, and `heard` gets what came of it. Of a list that can be long only the rows around the selected one are asked for: [`Window`](../../crates/ui/src/window.rs) keeps them, and says when others have to come. To stop is to have another `work`, or none: `stop` ends any work that a screen has, also one that its `nature` says nothing of, such as reading a file. A picture has to say that a key begins it: `Action::sends` for what sends, and `commits` for anything else above listening. A build for tests stops where a key wants such a work and the picture did not say so, because nobody would ever do it.
8. **Answer a program.** `ask` gets one operation of the card and opens the area where its screen shows that. The `work` is the same as for a key, and so is the code that does it. `found` is what it gave. Areas can share an operation, as those of tags share `tag.read`: one that gets a technology or a file of another area answers `Unsupported`, and the shell asks the next one. `Invalid` is for a request that is of this area and wrong, and nobody else is asked. What is found has to fit in one message, so a long list, such as the tasks, is asked for from a place in it. While a program's work goes on, `nature` has to say so, also on a screen that says nothing for a person: without that, the first Back does nothing. An operation that only reads what the area knows while it is open, such as `login.read`, opens nothing: `answer` gives its reply. One that has nothing to show and takes work, such as reading a setting from a file, is a work [without a screen](#without-a-screen).
9. **Keep settings with [`options!`](../../crates/ui/src/options.rs).** A field is a `bool`, a `Choice` with a name for each value, a `Number` in a range, a `Text` or a color, and is written with its first value and its words. That is all: the screen, a program and the file read and set it by name, and who says something else hears what it could be. `@person` is for one that no program may change. What more than one area goes by is a [setting of the device](#what-is-of-the-device).
10. **Give its `scenes`,** one for each screen and for each way that it can go wrong, with made-up things in it. The pictures of `cargo screens` come from there, and so do [the checks](../../crates/catalog/tests/screens.rs) for all areas: the words fit in both languages and both ways to hold the device, also after a child pressed anything, Back leads out, and what an agent is told is what the person sees. A row that is only for the person, by `Nature::is_only_for_person` or on a question, is refused to an agent and still read by it. A scene of something that sends is drawn as it is given, by `Shell::of_scene`: nothing begins with it.
11. **Test what it does,** with a pretend port in the place of the hardware, as [infrared does](../../crates/catalog/tests/infrared.rs): the same thing with keys and as an agent, and with each work that finds things interrupted and [begun again](#a-work-begins-again). `Device` in [`tests/device`](../../crates/catalog/tests/device/mod.rs) has the fingers and the clock for that, and `rows` for a list that an agent only gets in parts.
12. **Finish.** When what is there is of use to a person, take `begun` away.

An operation or a kind of thing found that the protocol does not have yet goes into the `.proto` files first ([Agents](agents.md#one-source-for-every-type)). Each area has twenty numbers of its own there, by the table at the top of [`oxi.proto`](../../crates/protocol/proto/oxi.proto).

## Areas that share screens

A card, a contact key and an NFC tag are read, saved, used, copied and renamed the same way, so those screens live once in [`oxiflipper-tags`](../../crates/tags) and each tag area embeds them. The area says with the `Tag` trait what it has in hand, shows one of the shared screens where its own would go, and keeps its own `Work`: the shared screens know no hardware. A shared screen takes the name of the area before its own, such as `rfid.found` or `ibutton.found`, so each area owns its pictures. The lists that several of them share — the card tools, a new card, and unlocking — are in `oxiflipper-tags` too, and a row of one opens only where an area on this device has that screen. The operations of a tag area are shared the same way (step 8): `tag.read`, `tag.facts`, `tag.save`, `tag.edit`, `tag.use` and `tag.copy` are of every kind of card and key, and `rfid.*` are of 125 kHz alone.

## What does the work

Whoever has the hardware asks the shell after every key, every tick and every event, and needs to know nothing else about an area. Each job has a number, the one that the link counts, and two works that are equal are two jobs:

- **`Shell::order`** gives what to begin now, once, with a `Permit` when it sends, writes or erases. It gets a function that gives the number. When that has none, because the job before still ends, the work waits for as long as its screen says that it is done. One that nobody asked for in time is not sent later.
- **`Shell::ask`** is the same for what a program asks for by the name of an operation. The link has the number already.
- **`Shell::order_beside`** is `order` for [what goes on beside the screen](#beside-the-screen). All the others here are for both, by the number.
- **`Shell::change`** gives another value for a job that goes on, once: see [below](#a-work-that-changes).
- **`Shell::wants`** says whether a job is to go on. When it does not, the work ends at once. A command, such as one press of a key of a remote, still goes out whole.
- **`Shell::stop`** is for whoever ends a job from outside, such as `job.stop`. The screen does what it does for Back.
- **`Shell::tell`** brings back what was found, how far it is and how it ended. What comes of a job that nobody wants any more goes to nothing. The last thing is always `Told::Over`, also for a job that nobody wants. When its screen still wanted it, the shell stops it there, so no area has to see to it that nothing says "Sending" after the end.

**A `Permit` is the only way to send, write or erase.** Whatever does one of these takes a reference to it. Only the shell makes one, from a key whose picture said so or from a paired agent, it cannot be copied, and it goes with its work. It says who did it, for the record, and `Permit::program` has the name of the program, when it is known: whoever has the link gives it with `Shell::acts_for` before each thing that the program asks for. A test gets one the same way, by pressing the key.

## A work that changes

A radio gets another frequency, a script gets an answer, a reader pauses. The area only has another value in `work`, and `Work::becomes` says that the one that goes on can take it. Then the job keeps its number and its `Permit` is for nothing stronger, and whoever does it gets the new value with `Shell::change`. Without `becomes`, or when the new value is stronger, the job ends and another one begins. An answer has a number in it, so that the same answer twice is two.

**What Back stops says how much it did.** The work says how far it is with `Told::Progress`, and `stop` leads to a screen with that number when it is worth reading: "Stopped, sent 3 times". What was on its way still goes out, so the area hears the last number with `stopped` once the job is over. `areas/infrared` does this.

## Beside the screen

What goes on while the person looks at something else is one of a [closed list](../../crates/ui/src/beside.rs), and there is one of each at a time. So nothing can go on that nobody sees: each has a mark in the status line, and what lasts has a row in the quick panel, too.

| `Beside` | Who wants it | How it ends |
| --- | --- | --- |
| `FiveVolts`, `Beacon` | A switch: `around.turns`, from a key that `commits` or `sends` | The same switch, or its row in the panel. A restart ends the 5 V, and the beacon comes back |
| `Listening`, `Gps` | An open area, with `Area::beside`, for as long as it gives a work. It at most listens | With the area. Behind the panel and the lock it pauses |
| `Lock` | The dolphin behind the lock, while it is seen. Whoever does it reads from the card, as for the screen of home | With the light, or when something is over the lock. It has no mark: it is what the person is looking at |
| `Asked` | A program, for an operation without a screen | By itself, or with Back |

- **What a switch does is `Area::lasting`,** of one area, from its options and not from its screen, because the area may not be open. `around.is_on` and `sight.is_on` say whether it is on. When it fails it is off, and nothing says otherwise.
- **What an area draws behind the lock is `Area::backdrop`,** of the first screen, which is always there. It gets a canvas and no keys.
- **What one finds comes to `heard`** of the area that wanted it, also while that is under another one.
- **All that a program has there ends with Back and with the lock,** as what it has in front. A switch that the person turned on as well is theirs.
- **The one in front comes first.** When both need the same radio, whoever runs the jobs ends the one beside and says `Shell::gave_way`, not `tell`. It begins again as soon as it can.

## Without a screen

An operation that has nothing to show gives its work with `Area::does`, and whatever is open stays open, also with a finger on a key. It never sends. `gave` turns what it found into the answer, which `Shell::found_by` has for that number until the next one begins. One runs at a time. The link counts it as [the one job](agents.md) that there is, so for now a program hears `BUSY` while another one goes on in front.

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

## A keeper

The beacon of [`areas/find`](../../areas/find/src/keeper.rs) goes on behind the lock and after a restart. It is a switch [beside the screen](#beside-the-screen), and the work of that switch has a keeper: a value that the device has one of, and that knows the ports and no screen. It says what goes out, for how long, and what is in the file. The shell says whether it is on and whose it is, and the screen of the area reads how it is with a work of its own, for as long as it is there.

- A `Permit` is for one work, so a keeper makes a [`LastingYes`](../../crates/ports/src/beacon.rs) of it, and the port asks for that. After a restart it comes from what the person left on, which is in a file: whoever has the keeper asks `was_on` and tells the shell.
- What an agent turned on is over with its link, with the lock and with Back. To make it last takes a key of the device: the switch, turned by the person as well.
- A program turns it on and off without a screen, with `find.start` and `find.stop`. They go through `Shell::turn_for_program`, so the mark, the row and Back are the same as for a key.
- Whoever has the keeper calls it from time to time. It waits for nothing by itself, so a test moves the clock and asks.

## What a work keeps

What one work finds and the next one needs can be too large for a screen: the 1,024 lengths of a raw signal, or a dump of 4 KB. An area names it as its type `Held`, whoever does the work has it, and a screen has only the place of it in there. It has at most 5 KB, which the compiler checks. [`areas/infrared`](../../areas/infrared/src/held.rs) learns a signal into it that no protocol knows, and sends it from there with no card.

[`Rooms`](../../crates/ui/src/work.rs) has one for each area that can be open, and `Order::place` says which one a work has. It is empty when another area opened there. So an area that is still under another one finds what it had when the person comes back.

At most three areas are open over the first screen. In RAM that is 12 KB at most for their screens and 15 KB for what they hold. With what is there now it is 12,144 and 15,120 bytes, and in the firmware, where the largest areas are not shown yet, almost nothing (measured with the compiler for the chip, December 2026). The rooms belong in the [arena](modules.md#memory), with whoever does the work. Nothing in the firmware has them yet.

## Another area

An area knows no other one. It gives `Step::Go` with what it wants, and hears with `returned` what came of it:

- **`Route::Spot`** goes to a place in the device: an area or one of its entries, what it is about, such as a folder or a pairing, and the row to begin on. `Route::to("settings")` is the short way to say one with only a name.
- **`Route::File`** goes to the area that opens this file.
- **`Route::Use`** goes to the same area, which uses or sends it at once. The key of that row said that it sends, and its permit goes along. The work is of the area that opens, and when it is over that one leaves by itself.
- **`Route::Errand`** asks for what one area does for all of them, and waits for the answer.

| `Errand` | What comes back |
| --- | --- |
| `Pick`: a file or a folder, with a title and the ends of names that count, which a script may bring while it runs | `Path` |
| `Delete`: a thing, with all its files | `Trashed` with the number to undo it by, `Deleted`, or `NotDone` with the reason |
| `Name`: another name | `Path`, the new one |
| `Place`: another folder | `Path`, where it is now |
| `Details` | nothing |
| `TakeOver`: something else uses what this area needs | `Yes`, once it is free |
| `PickMod`: a mod or a script among the mods, for a favorite or an arrow | `Picked`, with what leads to it |

`Returned::Left` is a no to any of them: the person left things as they were. The question, the result and the reason of a failure are screens of the area that does the errand. So whoever asks has none of its own, and only changes its list. `areas/files` does all of them but two: `areas/connection` does `TakeOver`, and `areas/mods` does `PickMod`.

**A mod opens in one place.** The menu, the files, an arrow and a favorite all lead to `areas/mods`: with `Route::File` for a file, and with the spot `mods.open` about its id for one that is on the card. Whether the person trusts it, that it transmits and why it does not run are asked and said there, and nobody else has a screen for that. The work of that screen goes on until the mod closes. The mod has the display meanwhile, and the person comes back to where they opened it.

**A mod opens files, too.** Its package says which ones, as the end of a name, `.wav`, or a folder with an end, `subghz/playlist/*.txt`. No area knows that list, because it is another one on each card. So `Route::File` tries the areas first, and what none of them opens goes to the one with `Kinds::ANY` among its files, which is `areas/mods`. It asks whoever has the mods (`Among::Opening`): with one it opens at once, with two or more the person chooses, and with none it goes back with `Step::NotOpened`, so that whoever has the file says what is missing. `areas/files` knows the name of the mod for the kinds that Momentum has.

**A mod is shown as its package says.** The menu and the tabs of home ask for the names and the pictures of the mods that are in sight, after their rows are there. One without a picture has the icon of an app, `Icon::App`, and never the one of the place where all of them are.

**However deep the person goes, each Back is one step of the same way.** Three areas are open at once over the first screen. When a fourth one opens, the lowest that says where to [`fold`](../../crates/ui/src/area.rs) makes room: a `Spot` stays of it, and it opens again from there on the way back. So a list folds to its folder and its row, and a screen with something that is nowhere else, such as a remote that was learned and not saved, does not fold. Two spots are kept at a time. When the person goes deeper than that, the way back gets shorter from the bottom, by a screen that had nothing to lose. When nothing can fold, the new area does not open, and the one that wanted it says `TOO_MANY`. A program never shortens the way back of the person: it hears `TOO_MANY_OPEN`, which says that it has to go back first.

**A screen that a program opened gives its place to the next one.** So a program that sends ten signals in a row leaves the person one Back away from where they were. It stays once somebody used it, or while `is_unsaved` says that something would be lost with it: a remote that was learned or a card that was read does not come again when somebody asks for it.

**One key opens one area.** `Go` only counts as the answer to a touch. An area that wants a file and then a folder asks for the second one when the person pressed something, and not from `returned`. A build for tests stops there.

**The first screen is never on top of anything, and is as the person left it.** To go to `home` by name closes what is open, and the tab and the row are still the same. While something there `is_unsaved` a program hears `BUSY` instead, because it does not see what it would throw away. `home.more` opens that tab of it. A row of an area that is not in the build is not shown, so an area that has a row for another one asks `has` of what it was given first.

## What is of the device

Some things belong to no area, because several go by them. They are in [`Settings`](../../crates/ui/src/settings.rs) and [`Favorites`](../../crates/ui/src/favorites.rs), and an area has them in what it gets with each call: `around.settings()` and `around.favorites()`, and `sight` to show them.

**A setting is one line,** of the device as of an area: its key, its words, its first value, what it can be, on which page the person finds it, whether it counts at once, and whether only the person may change it. So the page, a program and the file have no list of their own. The keys are `lock.after`, `mods.send` and `connection.by_cable`, with the name of the group first. Only what is not as it came goes into the file, so a better first value in a later version gets to whoever never touched it. The passcode is no setting: no program reads it and it is in no file. It is in the record of the lock, below.

- `Shell::each_setting` gives all of them, and `Shell::change_for_program` changes one. A program that may not hears the name of the page, to tell the person. [`answer`](../../areas/settings/src/agent.rs) of the area of the settings makes the replies to a program from these two, whatever screen is on.
- `Shell::has_settings_to_keep` says when to write the file: two seconds after the last key, so that going through the values of one writes once, and at once when the device locks or turns off. `Shell::setting_to_keep` gives its lines and `Shell::bring_back` takes them. One that is damaged, or that this version does not know, changes nothing.
- That is also when a program hears of it: [`News`](../../areas/settings/src/news.rs) says what is another value than the last time.
- The alarms are settings, too, and [`Ringer`](../../areas/settings/src/ringer.rs) rings them, whatever screen is on. It hears of the clock after every `Shell::tick`.
- `Shell::lock_to_keep` gives the record of the lock, which has the passcode, the count of wrong ones, whether the device is locked and whether everything is being deleted. It is one value, because half of it is worth nothing. Whoever has the flash writes it at once, not with the settings, and answers with `Shell::lock_is_kept`: [no wrong passcode is said to be one before that](../design/shell.md#behind-the-panel-and-the-lock). It is asked for once more before the power goes. `Shell::bring_back_lock` takes it before `Shell::start_up`.
- `Shell::is_erasing` says when to delete everything. The record stays until the last one, with what was deleted, takes its place: without it, a cut would open a device that is half erased. Then `Shell::starts_again` says so.
- `Shell::lock_news` is the one place that the link hears from whether the device is locked, once at each change.

**A favorite is a `Target`:** a thing, a mod, a file, a folder, a screen or something that the device does. The hundred paths stay on the card, because they would be 26 KB, and in RAM there are 4 bytes for each. With these an area knows at once whether something is one, and on which row. Each change is made there at once and waits as an `Edit` for whoever has the file. Whoever renames, moves or deletes something says so with `moved` or `remove`, which gives the row that it had, and nobody else has to. As one area does each of these for all, that is one place.

## What comes by itself

A question of a pairing, a battery that is almost empty and an alarm come over any screen. Each is a `static` that has the trait [`Guest`](../../crates/ui/src/guests.rs), and is on the card of its area. It says what it shows, how much it matters and where a yes leads, and nothing of when it comes: that is [in the shell](../design/shell.md#what-comes-by-itself), once for all.

- **`Shell::come`** lets one come and gives it a number. What is different each time is in the `Arrival`: who asks, what it is about and a number. A name that does not fit is no arrival, because nobody says yes to half of one. There is room for four at a time, in 1,056 bytes, and a fifth is `BUSY`.
- **`Shell::reply`** gives what the person said, once, to whoever has the number: `Yes`, `No`, `Right` from a guest that says `takes_right`, `NotAnswered`, `Locked`, or `NotDone` when what the yes leads to did not open.
- **`Shell::withdraw`** is for whoever does not wait any more.
- **`Guest::left`** is for one that counts down: how much time it had as it came. The shell keeps the count and its screen gets the bar from `Shown::left`, so whoever let it come calls once, and not each second.

How an erase of everything went is one too. The device started again since, and the area is not where it was, so whoever starts it lets `oxiflipper_area_settings::wiped` come with what the start before left behind.

**An operation that no program ever does alone** says `needs_yes` in the `.proto` files, and one guest says that it is the question for it. `Shell::come_for` lets that come, and `Shell::ask` takes the `Yes` that it gave, for that operation and no other. The link does not do this yet, so such an operation is still planned.

**A work that wants to send while it runs,** as a script does, asks with `Shell::lets`. When that says `NotYet`, the work tells its screen, which becomes a question with the same `work`, and says what the person answered with `around.lets`. The work asks again and has its `Permit`, or a no. A yes counts once. That one yes is enough for the rest of a script is only so for sending, where the setting for programs is to ask once.

**A work that asks about several things, one after the other,** as a login key does for each site, needs more: the next question may be on its way to the screen as the person answers the one before. It goes by [`Asking`](../../crates/ports/src/asking.rs), which takes an answer only once the screen has the last question. Whoever has the screen says there with `seen` that it told the shell of a question, and while `is_open` it asks `Shell::lets` and gives what comes.

**A screen that the person leaves open to use something else** says `stays_open` in its `Nature`: a login key waits for a site on the computer. The device does not lock by itself there, and the display goes dark as usual.

**A mod that wants to do something for the first time** does not ask by itself. Whoever runs it lets `oxiflipper_area_mods::question` come, with the name of the mod and what it wants, and goes by the reply. What a mod may always do is written down with a yes. A yes to sending is for that one time.

## An area on the card

An area whose code is [loaded from the card](modules.md) has to fit the same definition. So what crosses it is a value, or a call that is over when it returns, and a line of the registry can stand for code that is somewhere else. An area gives a `View` and never draws: one with a `Content::Drawing` would need a copy of all of `crates/design` in its module. That this is enough is **Assumed**: the two modules that exist are for a trial, and have a small definition of their own.
