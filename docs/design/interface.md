# Interface

The display has 128 by 64 dots, each on or off, and there are six keys. A person holds the device in one hand, often standing, often in a hurry, with a card or a remote in the other. These rules are for that moment.

The pieces are in [`crates/design`](../../crates/design/src/lib.rs). Our screens and mods use the same ones. All of them are at work, in every way to hold the device, in the gallery: [landscape](gallery/landscape.en.png), [portrait](gallery/portrait.en.png), and the same in Portuguese, [landscape](gallery/landscape.pt-BR.png) and [portrait](gallery/portrait.pt-BR.png). The same pieces with more in them than anyone would like, or nothing, are in the extremes: [landscape](gallery/extremes.landscape.en.png) and [portrait](gallery/extremes.portrait.en.png). Everything that moves is there step by step: [landscape](gallery/motion.landscape.png) and [portrait](gallery/motion.portrait.png), and on sheets of its own: every way from one picture to the next ([landscape](gallery/passages.landscape.png), [portrait](gallery/passages.portrait.png)), what a key moves inside a piece ([landscape](gallery/glides.landscape.png), [portrait](gallery/glides.portrait.png)), and what goes on, with every way that it ends ([landscape](gallery/scenes.landscape.png), [portrait](gallery/scenes.portrait.png)). What no screen uses yet is on sheets of its own: [landscape](gallery/pieces.landscape.en.png) and [portrait](gallery/pieces.portrait.en.png). What an app draws by itself is on two more: [shapes and words](gallery/shapes.png), and [what moves](gallery/moving.png).

## Before drawing a screen

Answer these three, in order. If one has no answer, the screen is not ready.

1. **What did the person come here to do?** That is what the screen opens on.
2. **What do they need to see to do it?** Show that. Leave the rest one step away, or out.
3. **What will they want next?** Put it on OK.

## What a screen says

A screen says a few things about itself, and the pieces and the [`Shell`](../../crates/ui/src/shell.rs) do the rest: where everything goes, which keys count, when the light is on. This page is all that an author has to decide. What the shell does with it is in [The shell](shell.md), for who works on that.

**What it shows** is a [`View`](../../crates/design/src/view.rs): a title, one [piece](#pieces), and what the keys do. It never places text by itself, which is what makes all three ways to hold the device work, and a mod look at home.

**What OK does** is an [`Action`](../../crates/design/src/action.rs), a verb with the way it is done:

| Say | When | For example |
| --- | --- | --- |
| `press` | Most of the time | Open, Details |
| `press` that `commits` | It deletes, allows, names, installs or runs something, and the screen shows what | Run, Save, Install |
| `hold` | It does the same with no screen that asks. It always `commits` | Clear all, Turn off |
| `hold` that is `harmless` | It may be done again, also in the dark | Send, from a list |
| `at_once` | It acts for as long as OK is down | Send, on the screen of a gate |
| `sends`, with any of them | A radio, a reader or a computer notices | Send, Run |

- **What an action needs is in one place,** [`Needs`](../../crates/design/src/action.rs), for OK, for the arrows and for the marks of both. One that only opens needs nothing. One that `commits` or is held needs our words whole, and that the person could read all of a [`Name`](#names) that it acts on. One that `sends` cannot do without a `Name`. Until all of that is there, the action is neither drawn nor done.
- Left and Right on a choice or a switch do the same as its OK. When that has to be held they do not turn a switch, and on a choice they only choose.
- In a `Question` and a `Prompt` every yes `commits` by itself.
- A picture has one action on OK. `View::right` is for a second one, `more` is for what Down opens, and `back` is for when Back does more than go back. With `View::left` too, a `Message` has three answers. In landscape each is at the side of its key.
- **A second use of OK, when it is held,** is for two places. One is a row of a list where a press opens the thing and a held OK uses it, or opens what is far below in a list of files that is longer than the display: `Row::held`. Where a press runs it already, as with a mod, the held one opens the page about it. The other is a `Pad` or a `Value`, whose arrows are all taken: `View::held`. That is how a remote is turned off from its first page, and it is sent once, however long OK is down. In a list the press only opens. Both are written where there is room, the held one always, and `Frame::held` says what the second one does. When some rows of a list have one, all of them should, so that the foot does not jump in portrait.
- A touch does the action when `is_ok` says so, and never because of the key alone.

**What is to be done** is a `Work`, a value that says all of it. The screen has it for as long as it wants it done, and never does it ([Areas](../architecture/areas.md)).

**What it is like** is a `Nature`:

| Say | When |
| --- | --- |
| `Says::Nothing` | It waits for the person |
| `Says::Signal` | Something goes on, or just ended. Back stops it before it leaves. `Working`, `Waiting` and `Sending` are work, `Done`, `Failed` and `Attention` are news |
| `Says::SendingWhileHeld` | It sends until OK is up |
| `Says::Critical` | It breaks when it stops halfway. It does not begin while `Shell::is_stopping` |
| `Says::Asking` | Only the person can allow it. A yes opens a screen that says so |
| `is_only_for_person` | A program may not use what is here, such as the switch of a right. It can still go through the rows |
| `end` | The screen leaves, or a mark goes, by itself after a while |
| `is_awaited` | The person waits for it, however unknown the time is, so the light stays on |

**What a touch or an event did** is a `Change`. Say `Opened` only for a new screen, and `Progress` or `Heard` for what gets further on the same one.

**What comes by itself over any screen** is a [`Guest`](../../crates/ui/src/guests.rs): a notice, a question or an alarm. It is on the card of its area, and the shell knows when each may come ([Areas](../architecture/areas.md#what-comes-by-itself)). What happens to the screen that is on goes through `Shell::happened`, which may refuse it for now. What comes of the work on the screen itself comes by `Shell::tell`, to `heard`.

## How long things take

The person never has to know these. The pieces and the shell keep them, and nobody writes them again.

| Wait | From when | What waits, and what shows it |
| --- | --- | --- |
| 150 ms | OK goes down again after a tap | What sends while OK is down. A shorter tap was the second half of a double one |
| 300 ms | A direction goes down | It repeats, every 110 ms |
| 300 ms | A screen opens | `Loading` and the fin show, so what is quick does not flash |
| 300 ms | A screen comes, or the end of a long name does | What `commits`: ○ in the place of ●, or only an outline around Save on the keyboard |
| 300 ms | The tap that opened a screen is up | The same key, where it sends, runs, answers or types |
| 300 ms | The picture changes by itself | Every key that came to do something else |
| 500 ms | OK or Back goes down | A hold. The action fills with black |
| 700 ms | A key lights the display, going down or coming up, a question comes, or a script ended | What `commits`: ○ in the place of ● |
| 1 s | Each line of a name that is too long | What OK does to it: a line that grows over dots |
| 30 s | The last key, of a finger or typed on a computer | The light goes off, except during work that `is_awaited` |
| 1 minute, or as it is set | The last key | The device locks, except while something goes on |
| 1 hour | The last key | The device turns off on what came by itself, `off_after`, such as the first start |

## Principles

- **Start from the thing, not the technology.** "Gate" and "Badge", not "Sub-GHz" and "NFC". The technical name is in the details, for who wants it.
- **What will happen is read whole before OK does it, and the thing is told apart from the others.** Two gates whose names only differ at the end never look the same where one of them is about to open.
- **The gesture matches the consequence, and one is enough.** Volume and temperature act on the key itself, with nothing to select or confirm. A press opens a thing, whatever it is, and sends nothing. On its screen OK does what it is for: a badge is used for as long as the person wants, and a gate is sent to from the moment OK goes down until it comes up, as with the remote it stands for. OK held on its row skips that screen, so a favorite is still one key. A screen that asks already, or that shows what will happen, takes a press: "Delete", "Run", "Log in".
- **A held key is the shortcut that skips the screen that would ask.** What has both a question and a held key is what is for good: what a mod may do from now on, a file that does not go to the trash, and a new login key in the place of the one that every site knows.
- **The details of a thing never need it to be used.** They are under Down on its screen, and a gate, a card and a key are alike in that.
- **From a thing there is always a way to the rest of it.** Its details, its other name, whether it is a favorite and how to delete it are one step from where it is used, and nobody has to look for its file. That is Down, or the last row under "More" when the thing needs all of its keys.
- **The end of a job says what was done, and leaves the person where they were.** After "Deleted" the list is there again, on the row that took the place. After "Renamed" it is the thing itself, with its new name. Among the signals that were heard, those that were saved have their name and a check, and open as the thing they are now. Only what was saved alone brings home, on the new thing.
- **Stopping is not leaving.** The first Back stops a reading or a listening, and what was found stays, with a way to go on. The second one leaves, and what was not saved waits as the last row of "Read". A script that is paused goes on from there: "Scripts" says "40%" in its list, and opens it where it was paused, until it is ended. What goes on after a stop does so with OK when nothing else is worth more there. If something is, it is on Right, or on the last row of a list.
- **Things stay where they were put.** A list never reorders itself, and each tab remembers its place. Only the person moves a favorite, and leaving without putting it down, also through "Home", puts it back. One taken out by mistake goes back to where it was.
- **Say only what the device knows.** "Sent", never "Opened": the gate does not answer. An air conditioner does not either, so "Turn on" and "Turn off" are two rows, and not one that guesses.
- **Good defaults before settings.** A person should rarely need one. Every option upstream has is still there, out of the way.
- **Never a dead end.** An empty list says how to fill it, and an error says what to try. Where that takes a file from a computer, Down says in which folder of the card.

## Keys

| Key | Always |
| --- | --- |
| **OK** | Does what the screen says next to the dot, however long the press is |
| Any key, on what `commits` | It is done as the key comes up. Until then its word is light where it was dark, and any other key is the way out |
| **OK**, while it is down | Sends, on the screen of what is sent to |
| **OK**, held | The shortcut where the mark is a dot with a track: sends from the list, clears, turns off. Until it is done only Back is the way out, and the arrows do nothing |
| **Back** | Goes one step back. While something goes on, it stops that first, and keeps what was found. A script pauses, as with Right, which also goes on with it. OK ends it, running or paused |
| **Back**, held | Opens the quick panel: lock, sound, volume, turn, display light, settings, Bluetooth, closing what is open, turn off. What this device cannot do is not there |
| **Up**, **Down** | Go through what is on the screen, or change its value. Down opens the details where the screen says so |
| An arrow, held | Goes on. On a `Pad` with `Side::held` it acts for as long as it is down, and two of them act together. On a `Drawing` that asks for it with `Canvas::hold_arrows`, it is another shortcut, and a press answers as the key comes up |
| **Left**, **Right** | Go to the tab beside this one, or change the selected setting. In a long list with neither, go over five rows, and in a text over a page. Right does more where the foot of the screen says so |

A press goes round at the ends of a list, and a key that stays down stops there. A key that does nothing on a screen stays silent: no "invalid key".

## Pieces

Pick by what the person is doing.

| They are | Use | Notes |
| --- | --- | --- |
| Choosing from things | `List` | Each `Row` says what OK does with it, and the screen gets it from there. Say what an empty list shows. Where rows can go away, ask `within` which one is selected |
| Choosing something to do | `List` with `Row::of` | The name is the action |
| What to do with one thing, or the buttons of a remote | `Menu` | The title is its `Name`, and everything acts on it |
| Putting things in order | `List` with `Carried` | Up and Down carry the row, OK leaves it there, and Back takes it to where it was |
| Changing settings | `List` with `Choice`, `Switch` or `Level` | They change on the spot, with no screen of their own. A `Level` is a bar, for what is felt and not read, such as how loud and how bright in the quick panel. `Row::fact` is for what can only be read there. What the person should know about a row before they choose it is its value, which takes its own lines while the row is selected |
| Using a remote | `Pad` | The keys, each with what it does. `Adjust` for more and less of one thing, `Pair` for two different ones, or only one when the remote has no other. Each `Side` of a `Pair` says whether its key sends `once`, such as Power, sends `repeated` while it is down, acts for as long as it is `held`, or only `shows` other keys, and the shell keeps to that. A side is `bare` when its arrow says all of it, such as the up of a remote on Up: the word is only there for a program, and the arrows are around a large OK. Until the name of the remote was read, a bar is in the place of OK and no arrow is there. Where the thing has a state of its own, such as a pin that is high, `View::now` puts it in the middle, and what OK does goes to the foot |
| Finding a pin on the device | `View::pins`, on any of these | A small picture of the 18 holes, with the ones that the screen is about. `Picture::Pins` is for what goes to each of them |
| Setting one amount | `Value` | It is sent as it changes, and the screen says so: the number blinks once, and what became of it is under the number. What was turned off has a hollow number (`is_off`). All four directions are taken, so OK opens a list with the rest. Whatever the values become, the keys stay: what has no room gives up its air, then its bold letters, and at last its middle, with "…", the one that Left and Right change after all the others. `pressed` shows the key that was used, also when the number is at its end |
| Setting an exact number | `Dial` | Digit by digit. A sign at the start is a place too, and so is a word after the digits, such as AM or PM, which `with_words` gives. Digits that have no room as large ones are written small. The number is a part of what OK does: a key that went down for one never sends another. While the number cannot be used, a note says why and there is nothing on OK |
| Waiting, or being told something | `Message` | One picture, one heading, one sentence, and how far it is. A held OK is for every word there, so what counts by itself goes in `progress`, never in the words: a bar that fills, or one that gets shorter when time runs out. `Invite` is the same for how to use what is in the title. Both can have `more`, which Down opens. In landscape there is no room for it beside both Back and OK. Both can have `right`, too, for what Right does. The picture says what goes on, and how that looks is not for the screen to say: [What goes on, and how it ended](#what-goes-on-and-how-it-ended). In its place there can be a `Picture::Portrait` of the dolphin, a `Picture::Number`, for a code to type somewhere else, `Picture::Rings`, for the time that an alarm rings, `Picture::Pins`, for which wire goes to which pin, and `Picture::Moving`, which shows the person what to do with their hands |
| Opening by its name a screen that writes or sends | `Message` or `Invite` | Nothing begins by itself. Its first state says that there is nothing yet, "Not measured yet", and what begins it is on OK, with a verb: "Measure" |
| Waiting for something that is there in a moment | `Loading` | One short sentence. For the first 300 ms there is only the title, so what is quick does not flash |
| Waiting for a long job with an end | `Journey` | An update, or anything that takes most of a minute. It says what is being done, and what not to do |
| Deciding | `Question` | The title says what cannot be taken back, and the thing is under it by its name. At most three answers, and the first is the safe one. The others wait for the end of a long name. `words` is for a sentence when the title and the thing do not say it all, such as what stays, and `by` is for who asked, when that was not the person. In landscape there is room for two lines of words over two answers, for one line when `by` is there, and for none over three answers |
| Something was just read or heard | `Found` | It looks the same and decides nothing: each action does what it does anywhere else. `note` has what is known of the thing, one fact to a line and the most important first, because in landscape there is one line for all of them |
| Reading what is known | `Details` | A long value goes under its name, line by line. On this and on a `Page` the arrows only read: Up and Down go line by line, and Left and Right page by page. The last line of a page is the first one of the next, so nobody goes over a line that was not there. The names are ours, and a value can come from anywhere. Where OK writes or sends them, no two values look the same, as in a `Page` that OK runs. A long name takes the lines that it needs, with its value under it. A word of a name that has no room on a line breaks the picture, wherever the person is in it. A number and its unit stay on one line: U+00A0 is the space between them |
| Reading a text, a file, or what a script prints | `Page` | `Reading::Words` is for our words and for a text that OK runs. `Reading::Columns` has letters that are all as wide, and `Reading::Bytes` has the bytes themselves, so a screen offers one from the other on OK, and the place stays. A file can be of any size: the page gets the part around `Scroll::place`. With `Scroll::end` it stays at what comes last until the person goes up. `notes` are what we say about the text, over a line that the text cannot draw, `mark` is where a script stopped, and `state` says what is out of sight. When OK runs it, no two texts look the same: a line that goes on from the one over it starts with an arrow, spaces that could be missed are drawn, and a letter we do not have has its number. Its arrows only read, as those of `Details` do |
| Watching something live | `Graph`, which can have `more` and `right` as a `Message` does, and marks of time that go with it, or a `List` with `Strength` or `News` | What changes several times a second is `News`: a held key gets to its end while it does. A number that OK sends has to rest first, so stop the work and then offer to use what was found. New rows go to the end, and the selection stays on its row |
| Typing | `Keyboard` | Offer names first: most of the time nobody has to type. What only has some lengths says so with `with_lengths`, and is not saved with another. What may be left out can be saved empty, by `or_nothing`. The `Alphabet` says which letters there are: a place whose letter cannot be used is empty, and the others stay where they always are. A file that gets a new name has the cursor before its ending, by `with_cursor`. One that has no name yet begins with the one that the device made, by `with_suggestion` |
| Working a computer from here | `Typewriter` | Its letters are where those of `Keyboard` are, but each OK is a key that goes down there and comes up with the finger, so nothing is saved and nothing is at the end. Shift, Ctrl, Alt and Cmd go with the next key, or stay down after a second OK, and a third one lets go. They are in sight on every page, so no line says which are down. A sign that the layout of the computer does not have is not there. `Typewriter::numbers` is its number pad |
| Opening a thing from the main menu, in the style that they chose | `Launcher` | The one place where things are looked at for fun, so nothing else uses it: everywhere else it is a `List`. Every style moves with the four arrows, goes round, and shows the whole name of the one that is selected, over its neighbors if it has to. Those are hidden whole, never cut in half. `short` is for a name of ours that a tile has no room for. In portrait the tiles are pictures, with one name under all of them |
| Using buttons that a script or an app from elsewhere placed | `Panel` | It is always upright, because it was made for 64 by 128 dots, and the keys turn with it. While the device lies down, a mark in a free corner says to turn it. A remote of ours is a `Pad` |
| Playing, or anything else | `Drawing` | The whole display, and the way it is held |

When none fits, make or improve a piece, so that the next screen gets it too.

## Typing

- The letters are in the order of the alphabet, seven to a row, the same in all ways to hold the device. "Portão" with its accent takes fewer than 30 presses, counting Save.
- Holding OK on a letter gives its accents, the commonest first, or its capital when it has none. On Erase it clears everything. What a held OK gives is always written beside the text.
- A name that the device made comes whole, selected, with the cursor on Save: OK takes it, one Erase clears it, and the first letter takes its place. Up in the text changes it.
- Up from the first row goes into the text, to change something in the middle, so renaming never starts over. Who leaves a name before saving it finds it there on the way back.
- On Save the person sees what is saved, all of it. Save shows once there is something to save.
- How many letters there are shows near the end, and when they cannot be counted by eye. In the text it is where the cursor is: "5/30".
- A password shows a letter for a second after it is typed, and never again.
- A name longer than what is typed here is never cut in silence: the screen says that it can only be typed again.

## Names

**Our own words always fit whole, in both languages and in all three ways to hold the device.** A [`Name`](../../crates/design/src/letters.rs) is different: it comes from a person, a file or a radio, and can be of any length. So does the value of a `Fact` in `Details`. Whatever came from somewhere else is one of these two. A picture where OK needs a text of ours with letters that are not here, or with spaces that nobody would see, is broken.

What does not fit depends on what the name is for:

| Where | What happens |
| --- | --- |
| In a row that is not selected | In portrait it has two lines. What is still too long keeps its first words and its end, and the middle gives way to "…", because names that are alike differ at the end: "controle…201.sub" |
| In the selected row | It takes the lines it needs, and so does a long value, under its name |
| Where OK sends, runs, saves or deletes the thing | It is not bold, may break anywhere, and takes all the lines there are. Nearly every name of up to 64 letters, the most that can be typed here, is then whole at once |
| The same, and still too long | It goes by one line each second and stays at its end. OK has the action from then on, and a line over dots shows how far it is. Who read it does not wait again on the next screens of the same thing |
| On Save, on the keyboard | The whole text is in the place of the letters, when the field has no room for it |

**What is read as one thing stays on one line,** in a name, in a value and in our words: a date, "25/12/2026" or "25 Dec 2026", and a number with its unit, "433.92 MHz". A line ends after a space first. When a word is wider than the line, it ends before the kind of a file, "firmware" and ".dfu", or after a "-", "/" or "_", and only then inside a word. A name or a value is bold unless only the regular letters keep all of that whole.

A name is never taken for another one:

- A line that ends inside a word has a "¬", so "Garage A" is not "GarageA".
- A space that nobody would see is drawn: "Gate␣". A name typed here never has one, because Save takes it away.
- One with letters we do not have ends with a number made from all of it: "□□□ #3F2A".
- What OK does when it sends or is held is never left out for lack of room, because "Open" can be, and nobody could tell the two apart.
- In a `Menu` everything is done to the thing in the title. In a `List` each row has a name of its own. What sends with no `Name` there is broken, whichever key does it: every remote has the same keys.

**Two things never have the same name.** From two equal ones nobody can tell which gate opens. Whoever saves or renames asks [`free_name`](../../crates/design/src/line.rs), in both languages, and shows what it gives before the person accepts it:

- A taken name gets a number, before the type of a file: "Garage 2", "gate 2.sub". A number that was there never changes, because "Casa 13" may be another house: the second "Casa 12" is "Casa 12 2".
- When the name was typed, Save puts the number in the field, the keyboard says "Name in use" until the next key, and the next OK saves it. That is a `Change::Corrected`.
- A text that cannot be saved as it is stays in the field, and `Keyboard::refuse` puts the reason in the place of the letters until the next key: what is wanted, and not that it is wrong. "Only A to Z and 2 to 7".
- What was only heard can be sent too, so its name has the last four digits of its code: "Princeton 3F01". The same remote heard again is the same row, with its strength brought up to date.

**What is new already has a name.** One place makes it, [`NewNames`](../../crates/ui/src/naming.rs), from the settings and a time that whoever saves gives it, so all areas call a new thing alike:

- It says what the thing is, and then when it was saved, or two words, as the person chose under "New names", which can also put the kind last: "EM4100 25-12-2026 14.32", "brave otter EM4100". The day, the month and the year are in the order of the clock of that person.
- With a clock that nobody set there is no made-up date. The two words take its place.
- It is the first of the names that are offered, before the ones of places, and it is what the keyboard begins with. [`first_free`](../../crates/ui/src/naming.rs) gives it a number when something on the card has it.
- It never has a letter that the card refuses, and is never longer than what can be typed here.
- Whoever sees something by itself, as a radio that listens, saves it with that name and asks nobody.

**The picture knows when this fails.** Every [`Frame`](../../crates/design/src/frame.rs) says how its words fit, and `cargo screens` and `cargo gallery` refuse one where our words are missing, split in the middle, in letters we do not have, or over something else. When a new piece can hold more than it shows, give it a place among the [extremes](../../crates/gallery/src/poses.rs). No other text moves: the person should not have to wait to read, and this display smears.

## What every screen has to survive

- **Nothing:** the list is still empty, and there is no SD card.
- **Too much:** 300 files, a file name of 80 letters, a value longer than the display.
- **The slow way:** it can always be stopped, and Back says so when it stops more than the screen.
- **The wrong way:** the card moved, the file is broken, the battery is low.
- **Both languages, every way to hold it.**

## Waiting, success and failure

- **At once:** a key changes the screen on the next frame. A task too slow for that shows that it started.
- **While it runs:** say what the person should do, "Hold it still", and how far it is. When the end is not known, there is a fin on the water instead of a bar.
- **When it worked:** say what was found, with the next action on OK. A result that needs no decision leaves by itself after about a second.
- **When it did not:** a heading with what happened, and a sentence with what to try. A code only helps when someone can look it up, and it goes in the details.

### How long a picture takes

A picture is drawn in one go, and nothing else in the same task gets its turn before it is done. So the goal is 8 ms for the longest texts that an app can send, which are 3,780 bytes on one screen.

What moves fast gets a picture every 33 ms, and a slow scene one every 80 ms. To send one takes 2.2 ms when all of it changed, and the next one can be drawn meanwhile. A minute of motion without a pause takes about 0.02 mAh from a battery of 2,100, and three times that if the chip never gets to rest between two pictures (**Assumed**, from the 53 µA for each MHz in its datasheet). The backlight takes far more.

**A text is laid out once for each picture, and nothing is kept for the next one.** That one pass goes through the whole text, says how long it is, and remembers where some of its lines start. Pages and the lines in sight begin again from the closest of them. To keep it from one picture to the next would not help the first one, which is the one that a person waits for. It would also need a place for it in every text that scrolls, and a way to know that the text is still the same.

[`pictures_test`](../../firmware/examples/pictures_test.rs) counts it for 33 kinds of screen, with 25 texts in up to seven places, in every way to hold the device, in our letters and in those of a theme: `scripts/pictures-test/run.py`. In the emulator, at 16 ns for each instruction and not on a chip, which also waits for its flash:

| | With what is mostly there | With the hardest texts |
| --- | --- | --- |
| Lists, menus and the launcher | 1.4 to 2.7 ms | 4.2 to 7.3 ms |
| Messages, questions and what was found | 1.1 to 1.6 ms | 4 to 6.9 ms |
| Pages to read | 1.1 to 2.3 ms | 4.5 to 7.4 ms |
| Details to read | 1.6 ms | 11.3 ms |
| Pages and details that OK runs or writes | 1.7 ms | 16.1 to 18.2 ms |
| A number with facts, and a pad | 1.3 to 1.8 ms | 11.4 to 11.8 ms |
| Words of several kinds in a bubble, and one along the edge | 2.4 ms | 14.8 ms |
| The lock | 5.4 ms | 8.7 ms |
| Everything else | 0.1 to 5.8 ms | 0.1 to 8.4 ms |

Ten shapes as large as the picture take 10 ms together.

**What a person mostly sees is within the goal, and so are the hardest texts of most kinds.** All code is made small (`opt-level = "z"`), because the firmware would not fit in the flash otherwise. Only the innermost loops are made to be quick: they are in [`crates/quick`](../../crates/quick/src/lib.rs), which has the letters, finds lines in a text and puts dots in a picture, 32 bits at once where it can. It is 10 KB at `opt-level = 2`, and to make all of the drawing larger takes 41 KB. An app, a part from the card and the updater have a copy of what they draw with and less room than time, so there the same loops are made small. The trial knows how long each kind over the goal may take, and says no when one takes longer.

Some are over it by far for a reason of their own. Details with 48 names and values lay all of them out to say how long they are. Where OK runs or writes a text, each letter that the display does not have is spelled by its number, and a text of nothing else has thousands of lines. A number with 48 facts, or a pad with hundreds of letters on each key, draws all of them although they do not fit, and says that the picture is broken. And a text of several kinds of words is measured to its end, however long it is.

### What goes on, and how it ended

A screen names it, and the design system draws it.

- **`Picture::Goes`** has a [`Scene`](../../crates/design/src/scene.rs): a card that comes near, a cable that is to go in, a file on its way into the trash. `Emitting`, `Receiving`, and an `Icon` beside a progress choose the scene that goes with their icon, and that is enough most of the time.
- **`Icon::Check`, `Icon::Warning` and `Icon::Stop`** are ends. What the picture before them showed falls together into a line, and the line becomes the mark, so the end is what became of it.
- **`Picture::Ended`** is for what is over before anybody saw it. The page falls into the trash first, and then there is the check. `Ending::Half` is for what only worked in part, and half of its check is thin.
- **How strong a signal is** goes with `Scene::Listens`, and how full the battery is with `Scene::Charges`. They change the waves and the water, and nothing begins again.
- **A gesture that shows the hands what to do** is made three times, and then it rests: the cable, and the SD card. What the device waits for goes on for as long as it waits.
- **Success is short and glad, and failure is clear and never funny.** Neither keeps a key waiting.

## Held in landscape, in the left hand, or in portrait

The device has nothing that feels which way is up, so the person chooses, in the quick panel or in the settings. Every screen works in all of them, text entry included. The keys turn with the picture: Up is always the key that is up.

| | Landscape, 128 by 64 | Portrait, 64 by 128 |
| --- | --- | --- |
| Title | Top left, one line, or three over a thing that OK acts on | Top, up to two lines, or six over a thing that OK acts on |
| Tabs | A column on the left | A row under the clock |
| Rows in sight | 5, or 4 with a line under the title or with something on Back | Up to 9, or 7 at home. A name has two lines when it needs them |
| What OK does | In the selected row, or bottom right | Always at the bottom, in the middle |
| What Back does, when it does more than go back | Bottom left | Over what OK does |
| What Down opens, or what Right does | Bottom left, after Back. When Back and Right do the same, both marks go before one word | Right over what OK does |
| A picture and its text | Side by side. The picture has three times its size, or twice when the words need the room | One over the other, a little over the middle, in the same two sizes |
| A name and its value | On one line | The value goes under when the two would be closer than a word and a half, at the right in a list and at the left in `Details`. It is there in every row, and not only in the selected one |
| The number that a screen is about | 14 dots tall | Twice that when it fits in the width, and a pair of numbers, "048 213", one over the other |

**Portrait is the way most people hold it, and it has a composition of its own.** It is narrow and tall, so what is short is the width: what stands beside something in landscape goes under it, the picture has the room that is left over, and nothing is moved in from the edge only to look apart. A blank part at the foot is better than words that are cut.

Turning the picture keeps everything: the screen, the selection, what was typed, and the place in a text, which is a [`Scroll`](../../crates/design/src/value.rs) and not a number of lines.

## Letters

![The letters, the bold letters and the icons](gallery/letters-and-icons.png)

- One alphabet, drawn for this display, in two weights. **Bold** is for titles and for the one thing the screen is about. There is no smaller size.
- Capitals are 7 dots tall, small letters 5, and tails 2. Accents have a place of their own, so a line is always 10 dots and nothing is ever cut.
- Each letter is as wide as it needs. Digits are all the same, so a number does not move as it changes.
- **Large digits,** 14 dots tall, are for the one number a screen is about: a temperature, a frequency, the time on the lock. They are twice that where there is room for it.
- **Letters that are all as wide,** 6 dots with their gap, are for a file and for what a script prints, where columns have to stay columns. They are the regular ones, each in a cell of its own: `Weight::Even`.
- A letter the alphabet does not have shows as an empty box. No two letters, and no two pairs of them, look the same, which a test checks.

## Icons

They are 9 by 9 dots. Each stands for one thing everywhere, and a picture on a message is the same icon at two or three times its size, smoothed by the code.

- An icon in a row is there to tell things and places apart. When all would have the same one, there is none. The pages of Settings have one each, and then no arrow, because every row there opens. A setting has none, because its value needs the room.
- Each external app has a picture of its own, drawn by the rules of [app icons](app-icons.md). It, and what a mod, a script or a theme brings, goes in the same place with `Row::picture`. A larger one is cut at the edges of that place.
- An icon never stands alone, except on a tab, and there the title says its name.

## Themes

A theme has letters and icons that a person chose for their Flipper, out of an [asset pack](../architecture/packs.md). It changes how a picture looks, and nothing else.

- **Our words always fit.** Where a line breaks, what is shortened and what a key does are always measured in our letters. A text is then written in those of the theme when it has all of its letters and they have room, and all of that text is in ours when not. So Portuguese has its accents with any theme, and a screen can have both kinds of letters.
- **A theme never decides what a person is told.** A question, a passcode, a pairing and a permission are always in our letters and with our icons, and so is a row or a screen where OK sends, saves or deletes. An icon of a theme could be a check where it should warn.
- **What is read letter by letter is in ours:** a page, a script, and the text that is being typed.
- **Nobody has to do anything for it.** Whoever draws takes an icon by its name, with `Canvas::icon`, and writes with `Canvas::write`. Only a screen that decides something says so, with `Canvas::plain`.

## The dark display

![The settings of the display, dark](../screens/shell/settings.display-dark.landscape.en.png)

A person can have light words on a dark display. The setting turns the whole picture over once it is drawn, in [the shell](../../crates/ui/src/shell.rs), so the display, the simulator and an agent that asks for a picture all have the same one, and no screen has to know of it.

- **What would be wrong as a negative says that it stays,** with [`Canvas::keep`](../../crates/design/src/canvas.rs): a code for the camera of a phone, with the light edge that it needs, a photo, and a view whose shadows say how far things are. It is for a rectangle, and what lies over that stays with it.
- **An animation says it in its own file,** and a theme for all of its animations: [`Dark: keep`](../architecture/packs.md#on-a-dark-display). Those of ours that go into the night keep only that part, so all of them begin and end with the same water.
- **All else is turned over,** the dolphin too. By day it is a dark dolphin on light water, and on a dark display a light one on dark water, with the same lines.

## Drawing

A game, or a tool whose picture is its own, has a `Drawing`, and this is what the [`Canvas`](../../crates/design/src/canvas.rs) gives it. Everything else is a piece, and says what it shows instead of drawing it.

![Shapes, turned things, inks and kinds of words](gallery/shapes.png)

- **One call for one thing.** There are lines, triangles, circles, frames and boxes with corners of any radius, a bubble for what somebody says, and `dim` for what steps back behind something. A thick frame is a dark box with a clear one inside. A bar with words in it is the words, and then `fill` with `Ink::Flip` over what is done.
- **Any number will do.** A shape is cut at the edge of its canvas, and what is left of it does not move, however large the numbers are. A dot is drawn only once, so `Ink::Flip` works for all of them. Nothing uses floating point, and only the rows in sight cost time.
- **The ink belongs to a canvas,** and so does the side that is up. `with_ink` and `turned` give a canvas for as long as it is needed, so nobody has to put anything back. All that is drawn there is turned, words too, and the picture still knows when those do not fit. Light letters have to be on something dark, or the picture is broken.
- **Words of several kinds in one text** are `Span`s, bold, even or light on dark, and they break into lines as one text. How a word looks is beside it and never a mark inside it, so a text from somewhere else cannot change how it looks. Bold and inverted are for a word or two.
- **An app may bring its own letters,** a `Font` of small drawings, for a score or a sign that ours do not have. Ours are for everything that has to be read.
- **A key is drawn with `Key::mark`,** so that a game that explains itself uses the marks that every screen has.
- **A scroll bar** is along the right edge or the lower one of any canvas. A list and a page have theirs already.

## Marks

| | Means |
| --- | --- |
| A black block | Selected, just pressed, or filling while a key is held |
| ● | OK does this |
| ○ | OK does this in a moment. It cannot be taken back, and there was no time yet to read what it is about |
| ◂ or ▸ with a hole | The same for Left and Right |
| A word at the foot, an answer, or a value with its arrows, light and dark changed over | The finger is on it, and it is done as the key comes up. Any other key is the way out |
| An outline around Save, on the keyboard | OK saves in a moment, as with ○ |
| On the keys of a computer: an outline | OK is on this key. Black is for what is down there |
| A black Shift, Ctrl, Alt or Cmd | It goes with the next key. With a line under it, it stays down |
| ● and a track | Holding OK does this. Beside a ● with its own word, OK has two uses |
| ↩ | Back does this |
| ◂ ▸ or ▴ ▾ around something | Those keys change it |
| ▸ at the end of a row | It opens another list |
| The arrow of Back with a track beside it, on the lock | Back has to stay down for it |
| ▾ before a word at the foot | Down does it: most of the time it opens the details |
| ▸ before a word at the foot | Right does it: it goes on with what stopped, or pauses it |
| A line that grows over dots, where the action would be | OK waits until all of a long name went by |
| A bolt in the battery | It is charging. What it has is beside it, in three parts, and the last one only comes when it is full |
| ▴▾ at the end of a row | Up and Down carry it to another place |
| A line across the end of the battery | The person set a limit, and it does not charge past that |
| By the clock: a speaker with a cross | Silent mode |
| A card with a cross | No card that can be used is there |
| A card with an arrow | The card is being read, and stays in |
| A lock, closed or open | The device is locked. Open, a cable or Bluetooth can still use it |
| The rune of Bluetooth | A phone or a computer is connected |
| A plug | A program on the cable is connected |
| A box with pins | A module on the pins is connected |
| An eye | A program sees the display. It is there whatever the person hides |
| A mark of exclamation in a circle | Something came that the person has not seen |
| 18 dots in a line, some of them large | The pins, as one sees them, and the ones to connect. Their numbers are bold |
| Small marks under a graph | One for each second, or as it says |
| The device from behind, with a card, a key or a reader at it | Where to hold it, as `Picture::Hold` and `Picture::Holding`. For every screen that asks for that, in place of an icon |
| Arcs that open away from a picture | The device is sending, typing, or answering a reader |
| Arcs that open towards it | It listens, or waits for something to come near |
| A fin along the water | Something goes on, and nobody knows how long it takes |
| A dolphin over the sea | A long job, as far along as the dolphin is |
| … | There is more of this name |
| ¬ at the end of a line | The word goes on in the next line, with no space between |
| ␣ in a name | A space that nobody would see |
| ↳ before a line of a script | It goes on from the line over it, and the mark is no part of it |
| A check at the end of a row | This is the one in use, or it was saved |
| A switch at the end of a row | On when its right side is full |
| Bars at the end of a row | How strong the signal was |
| Dashes that go round the edge, and leave out what the picture has there | An agent acts. Back stops it |

The black band with a shield is only on the firmware's own questions. Under the shield is who asks: a piece of a puzzle for a mod, a globe for a site, braces for a program on a computer, a phone and a computer for either of them by Bluetooth, a plug for whatever is at the other end of the cable, and a warning for a site the firmware has no address for, which has a number instead. Digits to compare with another display are large.

## Light, vibration and sound

One device speaks with them, so they are one family and go by the clock of the picture: a success has its light, its short push and its first note at once, with the first frame of the picture that says it, and its check is drawn while they go on. The rhythm carries the meaning and the color repeats it, for who does not tell red from green and for who does not look. A screen or a mod gives a [`Signal`](../../crates/design/src/signal.rs), never a color or a tone. What the device says beside those is a [`Cue`](../../crates/design/src/cue.rs), and only the firmware gives one. No signal is the only one to say something: the screen says it too.

Done, Failed and the bytes end by themselves, Attention and Alarm end with any key, and the others last as long as what they say. Vibration and sound come once, when it starts, but for the alarm. What comes while the work goes on, such as a remote that was heard, is said once over the light of the work: `Change::Heard`.

| | Light | Vibration | Sound |
| --- | --- | --- | --- |
| **Done** | Green, once | One short | Two notes, going up |
| **Done, with less**, where the person chose it for one kind of news | Green, once | One short, or none | None |
| **Sent**, and all of it went out | The same | The same | A slide up, away from here |
| **Read**, and it can be used | The same | The same | Three notes, going up |
| **Failed** | Red, twice | Two short | Two notes, going down |
| **Wrong**, a passcode, and the person tries again | Red, once | Two ticks | Two low notes, going down |
| **Working** | Blue, breathes slowly, while it lasts | None | None |
| **Waiting**: it works, and something that it needs has not come | Blue, two short breaths, while it lasts | None | None |
| **Sending**, answering a reader, or typing on a computer | Purple, steady, while it lasts | A tick when it starts | None |
| **One command**, a key of a remote | Purple, short | None | None |
| **Attention** | Amber, long and short, until a key is pressed | One long | One note, twice |
| **Alarm**, at the time that the person set | Amber, two short, until a key is pressed | Two, again and again | Two notes far apart, again and again |
| **A byte** out, in, or broken, on a line between two other things | Blue, green or red, a blink | None | None |
| **Asking**, only the firmware, and no mod can give it | White, steady | Short, then long | It goes up and stays there |
| **Paired** | Green, once | Two short | Four notes, a call and its answer |
| **Level up** | White, short and long | Three short | The whole chord, going up |
| **A card** goes in, or out | Green when it goes in | Short, or a tick | A slide up, or down |
| **The cable** comes, or the battery begins to fill | Red breathes, and green stays when it is full | A tick | Two notes up, or three |
| **The start** | White, fades | None | The first note as the dolphin leaps, the second as it lands |
| **Turning off** | None | A short push at the end | Three notes down as the picture closes |
| **A key**: another screen, the one before, another row, a letter, a switch | None | None | If the person wants it: a click of 8 to 50 ms that goes up or down with it |
| **A key held long enough**, and the end of a list | None | A tick, if the person wants it | The same: a slide up, or one low click |

**The sounds are one chord.** The buzzer plays one square tone at a time, and has little to give below 600 Hz (**Assumed**). So all of them are the notes of E major from 659 to 1976 Hz, which sound well in any order, and B and E, a fourth apart, are in nearly all. Up is for what comes, goes on or went well. Down is for what goes, ends or did not. The last note fades, because a square tone that is cut off sounds like an error. The alarm is outside the family: it has to wake somebody.

**Ticks are on at first and the sounds of keys are off.** A tick says something that the eye misses: the list went around, or the finger may go. A click for each key is heard by everyone in the room, hundreds of times in a day. Both are rows of the page Sound: **Ticks** and **Clicks**.

**Silent is silent.** It turns off sound and vibration, never the light or the screen. The alarm is the exception, because the person asked to be called: its pattern `insists`, so its vibration and its notes come again with each round, and the display blinks with the light.

**Nothing moves or sounds while something listens closely.** Who sends or reads pulses by the clock, has the 125 kHz field on, or records, holds [`keep_still`](../../firmware/src/held.rs). What happens then is said when that is over, unless more than 0.4 s went by.

**No light is switched on or off, it comes and goes.** The light of the display comes up in 0.1 s and goes down in 0.6 s, so who still reads has time for a key. The colored light starts at once and fades, and what lasts breathes. Every color stays for at least 100 ms, so that it is seen, also when what it says is over sooner. The lamp does that by itself, from the pattern, with the processor asleep. A mod's own color, and the color of a test, stay as they are given.

`cargo sounds` writes each of them as a file into `target/sounds`, and all in a row, with the shape of the wave that the buzzer gets. A computer's speaker makes more of the low notes than the buzzer does.

The light of the display goes off half a minute after the last key, also one that a computer sent, or once the device is locked, and not while the person waits for work that has an end. Listening goes on in the dark, and so does a badge in use, until the person stops it. What a radio hears, a screen that opens by itself and what comes behind the lock light it again. A key lights it and does what it says, because the picture is there without the light: a gate opens in the dark. Only what `commits` waits, and while something goes on only what sends and Back do anything: who looks how far a script is does not end it.

### While the device starts

There is no screen yet, so these colors are not those of the table. Each step has its own, and stays until the next one, so that a person who sees nothing but the light knows where it stopped.

| Light | The step |
| --- | --- |
| Red, green and blue, one after the other, for 0.1 s | It has power, and the part that starts everything runs |
| Green | It found the firmware, and starts it |
| White | The firmware runs, and its drivers start. It ends with the first screen |
| Purple | The theme is taken from the card, when that is so before the first screen |
| Blue | It looks for an update |
| White and blue, by turns | The [recovery](../architecture/update.md#the-recovery), ours or that of the chip. Nothing else has it |

## Motion

Motion says where a thing came from and where it went. Everything may move, in one language, so that a person who saw one screen open knows how all of them do.

**What moves in a moment** has a picture every 33 ms, `FRAME`. What a key moves is at rest after 100 to 200 ms. **What goes on slowly**, such as a wave or a fin, has one every 80 ms, `STEP`. Both go by the clock and not by a count, so a slow device shows fewer pictures and is not late. How long this display takes to change a dot is **Assumed**: nobody measured it yet, so each time is a constant that counts in `FRAME`, at the top of [`passage`](../../crates/design/src/passage.rs), [`glide`](../../crates/design/src/glide.rs) or [`ends`](../../crates/design/src/scene/ends.rs).

- **It starts fast and settles.** The first picture is already a third of the way there, and what is left gets smaller with the square of the time. Nothing overshoots, and nothing waits before it starts.
- **Areas move, and thin things do not.** This display follows slowly, so a letter that slides is a smear. An edge goes over the picture, and behind it every letter is where it stays. So most dots change once, and the person reads while it still moves.
- **It never keeps a key waiting.** What a key does is on the next picture. The next key acts on the new screen, also in the middle of the way there, and what is on the display goes on from where it is: nothing jumps, and no key is lost. A radio job with timing goes before a picture.
- **The title, the tabs and what the keys do are never late.** Within an area they are there with the first picture, and only what is between them moves. What is the same on both sides stays still.
- **One thing moves after the other.** First the screen comes, then what is on it moves, and what became of a job comes last. The bar, the marker of a tab and the arrows of a value glide to their new place, and they wait while the screen is on its way.
- **It ends.** Nothing goes on moving on a screen that waits for the person, except the dolphin, a name too long for its place, and a picture that shows them what to do. The last picture is the one that would be there without any motion, and a program and `cargo screens` only see that one. A piece that draws by time says when its next picture is due with `Canvas::moves`, and a screen where nothing does is left alone. A test of the catalog holds every screen to that.
- **The person decides.** Motion is a setting of the display. With Less, one picture is there and then the next one is, and only what goes on or takes long moves.

### From one picture to the next

| When | What the person sees |
| --- | --- |
| OK opens something | The thing that was selected grows into the screen. Where nothing is selected, the words of OK do |
| Back | The screen shrinks into the thing it came out of |
| Another tab | It comes from its side: right with Right, left with Left |
| The quick panel | It comes down from above, and goes up again. What the device does by itself lives there |
| A question, a notice, a keyboard, the passcode, the details that Down opens | They rise from below, where the keys are said, and sink again. What comes from there wants something from the person or tells more |
| A result takes the place of its work | One becomes the other, dot by dot, because nobody went anywhere |
| It locks, and opens | A heavy shutter falls, and is lifted, unless the person turned that off. The light goes off once it is down |
| It is held another way | Four blades turn the picture, the way that the device was turned |
| The start is over | The sea rises to the top, and the first screen is under it. 0.2 s |

What begins to send, and an alarm, are there at once: neither is a moment for a show.

### What goes on

| When | What moves | For how long |
| --- | --- | --- |
| The device starts | A line of water comes out of the dark, and the dolphin leaps over it. The letters of the name fall out of it and float | 1.5 s, or until any key |
| It is turned off | The picture closes to a line of water. The tail of the dolphin waves over it and goes down, and the water after it | 1 s |
| An update, or another long job | A small dolphin leaps along the sea, and the water behind it fills | While it lasts |
| Something is being looked for or loaded | A fin crosses the water | While it lasts, and only after 300 ms |
| A job whose end is known | A glint goes through what is done, and then a gap along the edge of what is not, so nobody takes a slow one for one that stopped | While it lasts |
| Sending, or answering a reader | Waves go out from the picture | While it lasts |
| Listening, or waiting for something to come near | Waves come in | While it lasts |
| OK is held on the passport | The dolphin goes down and up with the water, and blinks | While OK is held |
| Where to hold a card, a key or the device | What the hand moves comes to its place, and stays | 0.3 s |
| It worked | What went on folds into a line, the line becomes the check, and it shines | 0.6 s |
| It did not, or the passcode is wrong | The line rises to the warning, which shakes. The passcode shakes where it is | 0.6 s, or 0.3 s |
| A step of the first start | The dolphin leaps over the display, and the next step is behind it. Nothing else brings that step in | 0.6 s |
| One of [the dolphin's own moments](#the-dolphin) | A small act that says what the moment is | 1 to 2.5 s |

It says something: waves say which way a signal goes, the sea says how far, and the fin says that it did not hang. Nothing is there only to be pretty, except the dolphin in the moments that are its own.

![A picture that moves in a message, in a row and on a canvas](gallery/moving.png)

An app moves a picture with an [`Animation`](../../crates/design/src/animation.rs): its drawings, all as large, and one time for all of them. Nobody starts it, stops it or hears about it. Which drawing shows comes from the clock of the shell, which draws again by itself, so the app does not wake for it.

- **In a `Message`** it goes on for as long as the message is there, because it shows what to do, or what is going on.
- **In a row** it goes once when the row is selected, and then rests at its first drawing. The others stand still, so a list never has more than one thing that moves.
- **On a `Drawing`** it goes on with `Canvas::play`. For something that happens once, `Animation::at` takes an age that the app counts. From a package a `Drawing` crosses as the dots of one moment, so there it moves only when the app wakes ([Apps](../architecture/apps.md)).

## What belongs to the firmware

A mod can draw a picture of anything, so what protects the person is not how a screen looks. It is what a mod cannot get:

- **Back always ends what is sent, and held it always opens the quick panel.** Neither reaches a mod. A short Back goes to it only while nothing is sent, and then it goes one step back in the mod, or closes it when there is none.
- **The passcode is only asked after Back.** The real lock takes no other key, and asks for it with the display of the firmware. A mod can draw a false lock and hear a short Back on it, so whoever is not sure holds Back: over a mod that is the quick panel, and never a lock. One that was begun and left for 10 seconds has to begin again.
- **A wrong passcode costs a try, whatever is done to the device.** After three in a row none is taken for 30 seconds, and after each three more for twice as long, up to four minutes. There is one count, for the lock and for the settings, which ask for the passcode before it is changed. [The shell](shell.md#behind-the-panel-and-the-lock) says how it outlives a battery that is pulled out.
- **A permission is given by the firmware,** on a screen of its own, with the mod stopped. It takes a held key pressed after the question came up, or a press for what is asked again each time, such as a login. Back is always no. The firmware writes the sentence, which says "always" when it is for good, and says who asks, with a picture of its own for each: the name of the mod, or the address of the site. So a mod called "github.com" still looks like a mod. While either cannot be read whole, or has letters or spaces that could be taken for others, there is no way to say yes. So a mod has a name of at most 30 letters, and such a sentence is at most 40.
- **A mod asks for a signal to be sent, and the person sends it,** with OK on the firmware's screen.

The device locks itself after a minute without a key, or as the person sets it, but not while something goes on. Only Back wakes it: a press asks for the passcode and, when there is none, Back has to be held. That is what protects it in a pocket. The foot says which of the two it is, and gets dark for a moment when another key is pressed on a lit display, so the wrong key also teaches. The person finds the screen as it was. While the passcode is typed, Back takes one step of it away, and leaves when none is left. With a passcode, Back held on the lock opens a small panel: the first row, which is selected, asks for the passcode, and the others are for silence and for turning the device off.

If the person chose it, ten wrong passcodes in a row delete everything. The lock says so before the tenth, shows how far it is, and says at the end what is gone, until somebody reads it.

## The first start

A person who never saw Oxiflipper sees the dolphin say hello in each language, and goes through six short pages: the language, how they hold it, that it is unofficial, what the arrows and OK do, what Back does, and where their things are. The clock is one more when nobody set it. The language is first, because all others are in it, and what they hold is second, because the pictures of the keys are turned with it.

- **It comes with the first card that has our parts,** over home, which is there at once. A device without a card never waits for it.
- **Back leaves all of it at once,** on every page, and it never comes back by itself. A person who turns the device off halfway goes on where they were.
- **OK and Right go on, and Left goes back a page.**
- **It says only what nobody would find alone.** What a screen says by itself when it is there has no page here.
- **It is there again** in Settings, About, and then it changes nothing about where the person was.

What an update brought comes in the same way, once and with Back to leave it: see [Update](../architecture/update.md#what-the-person-sees-after-it). A picture of a package is drawn whole in portrait too, for the person to turn the device, because half its size could not be read.

## The dolphin

It comes in seldom enough to stay a gift, and each time what it does says what the moment is. It is always the same animal: [one body](../../crates/design/src/dolphin.rs) of curves that bends, turns and looks, and lies in [water](../../crates/design/src/dolphin/water.rs) that answers to it. No act is a row of pictures, so it is as large as its place, upright too, and costs few bytes.

| Moment | What it does |
| --- | --- |
| The device starts, or is turned off | It leaves the name behind it, or waves with its tail |
| The very first start | It comes up under the name and says hello in both languages, because nobody chose one yet. Then it leaps from each step to the next, with Back the other way, and out of the last one to home |
| An empty list | It comes up out of empty water, looks to both sides, and then at the words |
| No card | It looks up at the place where one would be |
| A long job is done | It leaps for joy |
| The first card, the first remote and the first gate ever saved | It throws it up and catches it on its nose, once for each of the three |
| A new level | It leaps over the old number, and its wave makes it the new one |
| Its birthday, a year after the first start | It has a hat on |
| The page of the version | It swims by and breathes out. Each version has the name of a dolphin |
| The lock | It sleeps afloat and breathes, under the moon as it is tonight. After three breaths it is still |

- **It ends where the words need it:** at rest, beside them, for as long as the screen is there. That is the picture of `cargo screens`, of an agent, and of who wants less motion.
- **It never stands between the person and what they do.** So it is not there while a badge is held to a reader, beside a list, a failure or a question, and no key waits for its act. A gift never comes over a job or a lock: it waits.
- **What was there before does not count as a first.** Whoever brings a card full of things along is not told about their first remote.
- **All acts are side by side** in [`cargo gallery`](gallery/acts.landscape.png), [upright](gallery/acts.portrait.png) too, from the first picture to the last.

It also has a screen of its own at home, one Back behind the favorites, with nothing beside it but the line of the clock and the battery. There it plays what is on the card, and without that it lives there by itself, as said below. When something is wrong, the thing itself swims beside it, and it says what it is in two or three words. Each arrow opens what the person chose for it there, pressed and held. The first visit says so, because the picture cannot. What the person does with the device makes the dolphin grow, and its passport shows how far. It has [a photo](../../crates/design/src/act.rs) there, another one for each level: the dolphin is a little larger, and one more of the ten marks beside it is full. At level 11 it is grown up and the marks begin again, and from 21 it is old and has scars. The eye says whether it is happy, calm or angry, which the words say too. It comes up into the photo once, and is still until OK is held, because it is beside words.

What it does without a card is ours to say, in [`ours.rs`](../../crates/animations/src/ours.rs):

- **It knows the person.** It comes up out of the water when they come, looks where they press, and leaps when they are back from something that worked. OK held has it leap. It is slow and heavy after days without them, and warms itself at the charger.
- **It knows the hour,** once the clock is set. It stretches in the morning, the sun goes down in the evening, and it falls asleep sooner at night.
- **It never jumps from one pose to another.** A key turns it at once, from wherever it is just then, and the water answers all that it does.
- **Two things are rare,** and nothing announces them. A person finds them.
- **It sleeps before the light goes off.** 30 seconds after the last key nothing of it moves, so the dark costs nothing.
- **With less motion** it is one still picture, and says the same.

## Words

The voice is in [Brand](brand.md#voice). On the device, also:

- **An action is a verb:** "Read", "Save", "Send". A place is a noun: "Files", "Settings".
- **Capital only on the first word.**
- **Short in both languages.** Portuguese is usually longer, so write it first. In portrait, a row with an icon has 50 dots for a line of its name, about 11 letters, and two lines. Two whole words say more than one that was cut short to fit.
- **The same word for the same thing.** We "read", "save", "send" and "delete". We do not also "scan", "store", "transmit" or "erase" in the interface.
