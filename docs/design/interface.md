# Interface

The display has 128 by 64 dots, each on or off, and there are six keys. A person holds the device in one hand, often standing, often in a hurry, with a card or a remote in the other. These rules are for that moment.

The pieces are in [`crates/design`](../../crates/design/src/lib.rs). Our screens and mods use the same ones. All of them are at work, in both ways to hold the device, in the gallery: [landscape](gallery/landscape.en.png), [portrait](gallery/portrait.en.png), and the same in Portuguese, [landscape](gallery/landscape.pt-BR.png) and [portrait](gallery/portrait.pt-BR.png). The same pieces with more in them than anyone would like, or nothing, are in the extremes: [landscape](gallery/extremes.landscape.en.png) and [portrait](gallery/extremes.portrait.en.png).

## Before drawing a screen

Answer these three, in order. If one has no answer, the screen is not ready.

1. **What did the person come here to do?** That is what the screen opens on.
2. **What do they need to see to do it?** Show that. Leave the rest one step away, or out.
3. **What will they want next?** Put it on OK.

## Principles

- **Start from the thing, not the technology.** "Gate" and "Badge", not "Sub-GHz" and "NFC". The technical name is in the details, for who wants it.
- **A screen says what, and the system decides where.** A screen states its title, its content and what OK does, in a [`View`](../../crates/design/src/view.rs). It never places text by itself. This is what makes both ways to hold the device work everywhere, and a mod look at home.
- **What will happen is read whole before OK does it, and the thing is told apart from the others.** Two gates whose names only differ at the end never look the same where one of them is about to open.
- **Two things never have the same name.** Whoever saves or renames looks for one that is taken, and gives the second one a number before the person accepts it: "Garage 2". A number that was already there never changes, because "Casa 13" may be another house: the second "Casa 12" is "Casa 12 2". When the name was typed, Save puts the number in the field, and the keyboard says "Name in use" until the next key, and the next OK saves it. The second half of a double tap does not, because nobody has read the number yet: the screen says `Change::Corrected`, and the shell takes no key for a moment. [`free_name`](../../crates/design/src/line.rs) does it. What was only heard can be sent too, so its name has the last four digits of its code, "Princeton 3F01", and a number after them when even that is taken: "Princeton 3F01 2". The number of a file goes before its type: "gate 2.sub". The same remote heard again is the same row, with its strength brought up to date. That holds in both languages, because the language can change after the name was given. From two equal names nobody can tell which gate opens, however long they look.
- **The gesture matches the consequence.** Volume and temperature act on the key itself, with nothing to select or confirm. What cannot be taken back, or happens on something else, takes a held key: a signal, a script, a file that is deleted.
- **Looking at a thing never uses it.** A short OK on what takes a held one opens its screen, which says how it is done, with its details on Down. So who checks the number of a badge does not answer a reader nearby.
- **From a thing there is always a way to the rest of it.** Its details, its other name, whether it is a favorite and how to delete it are one step from where it is used, and nobody has to look for its file. That is Down, or the last row under "More" when the thing needs all of its keys.
- **The end of a job says what was done, and leaves the person where they were.** After "Deleted" the list is there again, on the row that took the place. After "Renamed" it is the thing itself, with its new name. Among the signals that were heard, those that were saved have their name and a check, and open as the thing they are now. Only what was saved alone brings home, on the new thing.
- **Things stay where they were put.** A list never reorders itself, and each tab remembers its place. Only the person moves a favorite, and leaving without putting it down, also through "Home", puts it back. One taken out by mistake goes back to where it was.
- **Say only what the device knows.** "Sent", never "Opened": the gate does not answer. An air conditioner does not either, so "Turn on" and "Turn off" are two rows, and not one that guesses.
- **Good defaults instead of settings.** A setting is a question we could not answer ourselves. Try to answer it.
- **Never a dead end.** An empty list says how to fill it, and an error says what to try.

## Keys

The [`Shell`](../../crates/ui/src/shell.rs) keeps most of these rules, for every screen. A screen only says what it is like, in its `Nature`.

| Key | Always |
| --- | --- |
| **OK** | Does what the screen says next to the dot, however long the press is |
| **OK**, held | Sends, deletes or allows. The mark is a dot with a track |
| **Back** | Goes one step back. While something goes on, it stops that first, and keeps what was found |
| **Back**, held | Opens the quick panel: lock, turn the picture, sound, home |
| **Up**, **Down** | Go through what is on the screen, or change its value. Down opens the details where the screen says so |
| **Left**, **Right** | Go to the tab beside this one, or change the selected setting. In a long list with neither, go over five rows |

Whoever writes a screen chooses its actions, and the first part is all there is to know for that. The shell does the rest by itself, for every screen.

### What one key does

- **A direction answers as it goes down,** and repeats after 300 ms while it stays down. OK and Back answer as they come up, because they can also be held.
- **A press goes round at the ends of a list,** and a key that stays down stops there.
- **OK does what the picture says, and nothing else.** Drawing the action is what makes OK do it: a screen asks [`Frame::offers`](../../crates/design/src/frame.rs) about each touch, with the picture that is on the display. While our words on it, or the name of what OK acts on, are not whole, an action that takes a held key is neither drawn nor done.
- **OK does one thing.** A picture that offers two different ones is broken.
- **An action says that it sends.** What makes a radio, a reader or a computer notice is an `Action::sends`, whether it takes a press or a held key. It needs the whole name of what it acts on, as a held one does. Every remote has the same keys, so an arrow that sends also needs a `Name`, in the title or in its row: with only our words there the picture is broken, and `cargo gallery` says so. On one remote, Up for a temperature is not Up for a timer: what comes with the number, "°" or ":", and the names of the facts beside it are a part of what the key does. The arrows of a `Pad`, of a `Value` that `sends`, and of a choice whose action does, send as well. They wait for the name in the title, as OK does, and are not there until then. Who saw the whole name in the list that the remote was opened from does not wait. Around a choice whose action is held the arrows only choose, and OK sends. Nothing else lets a signal out. Allowing a login does not send what the login interrupted.
- **A hold is 500 ms.** The action turns clear and fills with black from left to right while it lasts. Letting go before the end does nothing, and after a tap the mark blinks twice. Any other key ends a hold, so whatever was being sent stops.
- **What only makes sense once does not repeat.** A key that stays down changes the volume again and again, but turns the TV on, or the picture around, only once.
- **A key that does nothing on a screen stays silent.** No "invalid key".

### When the picture changes

- **When something changes by itself, the keys that came to do something else do nothing for 300 ms,** and have to be pressed again if they were down. On another screen, or when the work ends and Back leaves instead of stopping it, that is every key. On the same screen it is only OK and the arrows that send, each by itself. So a title or a number that never rests does not take Back or the list away from the person. Nothing lands on what was not there yet. The shell sees it by itself, from what the two pictures offer, and it is the same for the time and for what a radio or a computer brings. Only Back, if it stays down, still gets to its hold: it opens the quick panel from anywhere, even as a job ends. When OK still sends the same to the same thing, as after "Sent", it is not ignored, also when another screen came back: a person whose gate did not move tries again at once.
- **A key only speaks to the screen it was pressed on.** One that goes down before the last one is up counts on what the last one brings only when it sends nothing there, or does the same to the same thing as before. The shell sees that on the two pictures: what a key sends, at once, late or again and again, is what it was for as it went down, or nothing. When a press changes what the keys do, as on a remote with more than one layer, the key has to be pressed again. A key that only brings up other keys does it at once. After one that sends, the layer goes back when its mark is gone, and until then a key does what is on the display.
- **A hold counts from when the picture says what it does,** and only for what was there then. One that began before has to begin again, and so does one under which anything changed: another gate, or the same script with something else in it. Work that gets further, or something that was heard, leaves it alone while the picture says the same about OK.
- **A screen never leaves by itself while a key is down.**
- **Two quick keys both count,** even when the second goes down before the first comes up.

### Work, and stopping it

- **What acts on something else only starts with the person.** No event starts to send, a gate stops when OK is up whatever is on the screen by then, and a gate or a script that was interrupted by a question does not go on after the answer. Listening and reading do.
- **Only the person starts to send.** After a question that came over it, it does not go on by itself.
- **A question says how it ended.** After a yes a screen says "Allowed", with the signal of something that is done, and leaves by itself. When whoever asked did not wait, it says "Expired" instead, so nobody thinks that their yes came in time. A no is silent, because the person chose it. The shell stops a build for tests where a yes only goes back.
- **Stopping is not leaving.** The first Back stops a reading or a listening, and what was found stays, with a way to go on. The second one leaves, and what was not saved, or not read to its end, waits as the last row of "Read" until it is saved or another one of its kind is read. Opened from there it is no news: no light and no sound. So who caught a signal and wants to turn the picture does not lose it. A badge that was in use stays on its own screen, one step from using it again.
- **Holding Back stops the work too.** Nothing is sent, typed, read or asked behind the quick panel or the lock. What comes up behind the panel waits until it closes. The lock says once, with light and vibration, that something came, also when that was behind the panel before it. What comes again and again does not call again for five minutes, or until Back is pressed, unless the first was only news and this one wants an answer. It has "Something is waiting" until the person opens it, but never what it is.

## Held in landscape, in the left hand, or in portrait

The device has nothing that feels which way is up, so the person chooses, in the quick panel or in the settings. Every screen works in all of them, text entry included. The keys turn with the picture: Up is always the key that is up.

| | Landscape, 128 by 64 | Portrait, 64 by 128 |
| --- | --- | --- |
| Title | Top left, one line, or three over a thing that OK acts on | Top, up to two lines, or six over a thing that OK acts on |
| Tabs | A column on the left | A row under the clock |
| Rows in sight | 5, or 4 with a line under the title or with something on Back | 9, or 7 at home |
| What OK does | In the selected row, or bottom right | Always at the bottom, in the middle |
| What Back does, when it does more than go back | Bottom left | Over what OK does |
| What Down opens | Bottom left, after Back | Right over what OK does |
| A picture and its text | Side by side | One over the other |
| A name and its value | On one line | The value goes under, if it has to |

Turning the picture keeps everything: the screen, the selection, what was typed, and the place in a text, which is a [`Scroll`](../../crates/design/src/value.rs) and not a number of lines. "Turn" in the quick panel goes back from portrait to the hand that used it last, also after a restart. Going past the other hand in the settings does not count as using it.

## Letters

![The letters, the bold letters and the icons](gallery/letters-and-icons.png)

- One alphabet, drawn for this display, in two weights. **Bold** is for titles and for the one thing the screen is about. There is no smaller size.
- Capitals are 7 dots tall, small letters 5, and tails 2. Accents have a place of their own, so a line is always 10 dots and nothing is ever cut.
- Each letter is as wide as it needs. Digits are all the same, so a number does not move as it changes.
- **Large digits,** 14 dots tall, are for the one number a screen is about: a temperature, a frequency, the time on the lock.
- A letter the alphabet does not have shows as an empty box. No two letters, and no two pairs of them, look the same, which a test checks.

**Our own words always fit whole, in both languages and in both ways to hold the device.** A [`Name`](../../crates/design/src/letters.rs) is different: it comes from a person, a file or a radio, and can be of any length. The selected one takes the lines it needs, and so does a long value, which shows under its name. On a row that is not selected such a value is only "…". Where there is still no room, the middle gives way to "…", because names that are alike differ at the end: "controle…201.sub". It gives way at the end of a word when it can: "Ar…quarto". In a `Menu`, whatever the rows say, everything is done to the thing in the title, so its name has two lines, or three in portrait. In a `List` under the name of a folder each row has a name of its own, and one that sends without it is broken. Where OK sends, runs or deletes the thing, a long name is not bold, and may break anywhere, to take less room. What a held OK does is written after the end of the name, on a line of its own when it has to be, and is never left out. A line that ends inside a word has a "¬", so "Garage A" is never taken for "GarageA". Nearly every name of up to 64 letters, the most that can be typed here, is then whole at once. A longer one, from a file of other firmware, goes by one line each second and stays at its end, and OK only has the action from then on, with the words that say what to do. Until then a bar in the place of the action shows how much of the name went by. Who read it to its end does not wait for it again on the next screens of the same thing, until the panel or the lock comes over them. A text that is only ours has no way to tell such things apart, so a picture where OK needs one with letters we do not have, or with spaces or empty lines that nobody would see, is broken, and its author sees that before any person does: what came from somewhere else is a `Name`, or a value in `Details`. In a name, a space that nobody would see is drawn, "Gate␣", and a name with letters we do not have ends with a number made from all of it, "□□□ #3F2A". A name typed here never has such spaces.

The picture knows when this fails. Every [`Frame`](../../crates/design/src/frame.rs) says how its words fit, and `cargo screens` and `cargo gallery` refuse one where our words are missing, split in the middle, in letters we do not have, or over something else. When a new piece can hold more than it shows, give it a place among the [extremes](../../crates/gallery/src/poses.rs). No other text moves: the person should not have to wait to read, and this display smears.

## Icons

They are 9 by 9 dots. Each stands for one thing everywhere, and a picture on a message is the same icon at twice the size, smoothed by the code.

- An icon in a row is there to tell things and places apart. When all would have the same one, there is none. A setting has none either, because its value needs the room.
- An icon never stands alone, except on a tab, and there the title says its name.

## Marks

| | Means |
| --- | --- |
| A black block | Selected, just pressed, or filling while a key is held |
| ● | OK does this |
| ● and a track | Holding OK does this |
| ↩ | Back does this |
| ◂ ▸ or ▴ ▾ around something | Those keys change it |
| ▸ at the end of a row | It opens another list |
| ▾ before a word at the foot | Down does it: most of the time it opens the details |
| A bolt in the battery | It is charging. What it has is beside it, in three parts, and the last one only comes when it is full |
| ▴▾ at the end of a row | Up and Down carry it to another place |
| A speaker with a cross, by the clock | Silent mode: nothing vibrates or sounds |
| Arcs around a picture | The device is sending, or answering a reader |
| … | There is more of this name |
| ¬ at the end of a line | The word goes on in the next line, with no space between |
| ␣ in a name | A space that nobody would see |

The black band with a shield is only on the firmware's own questions. Under the shield is who asks: a piece of a puzzle for a mod, a globe for a site, and a warning for a site the firmware has no address for, which has a number instead.

## Pieces

Pick by what the person is doing.

| They are | Use | Notes |
| --- | --- | --- |
| Choosing from things | `List` | Each `Row` says what OK does with it, and the screen gets it from there. Say what an empty list shows. Where rows can go away, ask `within` which one is selected |
| Choosing something to do | `List` with `Row::of` | The name is the action |
| What to do with one thing, or the buttons of a remote | `Menu` | The title is its `Name`, and everything acts on it |
| Putting things in order | `List` with `Carried` | Up and Down carry the row, OK leaves it there, and Back takes it to where it was |
| Changing settings | `List` with `Choice` or `Switch` | They change on the spot, with no screen of their own. `Row::fact` is for what can only be read there |
| Using a remote | `Pad` | The keys, each with what it does. `Adjust` for more and less of one thing, `Pair` for two different ones, or only one when the remote has no other. Each `Side` of a `Pair` says whether its key sends `once`, such as Power, sends `repeated` while it is down, or only `shows` other keys, and the shell keeps to that. Until the name of the remote was read, a bar is in the place of OK and no arrow is there |
| Setting one amount | `Value` | It is sent as it changes, and the screen says so. All four directions are taken, so OK opens a list with the rest. Whatever the values become, the keys stay: what has no room gives up its air, then its bold letters, and at last its middle, with "…", the one that Left and Right change after all the others. `pressed` shows the key that was used, also when the number is at its end |
| Setting an exact number | `Dial` | Digit by digit. The number is a part of what OK does: a key that went down for one never sends another. While the number cannot be used, a note says why and there is nothing on OK |
| Waiting, or being told something | `Message` | One picture, one heading, one sentence, and how far it is. A held OK is for every word there, so what counts by itself goes in `progress`, never in the words. `Invite` is the same for how to use what is in the title. Both can have `more`, which Down opens. In landscape there is no room for it beside both Back and OK |
| Deciding | `Question` | The title says what cannot be taken back, and the thing is under it by its name. At most three answers, and the first is the safe one |
| Reading what is known | `Details` | A long value goes under its name, line by line. The names are ours, and a value can come from anywhere. Where OK writes or sends them, no two values look the same, as in a `Page` that OK runs. A name that takes more than one line breaks the picture, wherever the person is in it |
| Reading a text | `Page` | When OK runs it, no two texts look the same: a line that goes on from the one over it starts with an arrow, spaces that could be missed are drawn, and a letter we do not have has its number |
| Watching something live | `Graph`, which can have `more` as a `Message` does, or a `List` with `Strength` or `News` | What changes several times a second is `News`: a held key gets to its end while it does. A number that OK sends has to rest first, so stop the work and then offer to use what was found. New rows go to the end, and the selection stays on its row |
| Typing | `Keyboard` | Offer names first: most of the time nobody has to type. What only has some lengths says so with `with_lengths`, and is not saved with another |
| Playing, or anything else | `Drawing` | The whole display, and the way it is held |

When none fits, make or improve a piece, so that the next screen gets it too.

**Typing.** The letters are in the order of the alphabet, seven to a row, the same in both ways to hold the device. "Portão" with its accent takes fewer than 30 presses in both, counting Save. Holding OK on a letter gives its accents, the commonest first, or its capital when it has none, and holding it on Erase clears everything. What a held OK gives is always written beside the text. A number has no accents, and Save shows once there is something to save. Up from the first row goes into the text, to change something in the middle, so renaming never starts over. A name longer than what is typed here is never cut in silence: the screen says that it can only be typed again. A password shows a letter for a second after it is typed, and never again. No key leads to a place with nothing in it. How many letters there are shows when they cannot be counted by eye, and near the end. While the text is selected it is where the cursor is, "5/30", because the dots of a password do not say it. Who leaves a name before saving it finds it there on the way back.

## What every screen has to survive

- **Nothing:** the list is still empty, and there is no SD card.
- **Too much:** 300 files, a file name of 80 letters, a value longer than the display.
- **The slow way:** it can always be stopped, and Back says so when it stops more than the screen.
- **The wrong way:** the card moved, the file is broken, the battery is low.
- **Both languages, both ways to hold it.**

## Waiting, success and failure

- **At once:** a key changes the screen on the next frame. A task too slow for that shows that it started.
- **While it runs:** say what the person should do, "Hold it still", and how far it is. When the end is not known, the bar moves instead of filling.
- **When it worked:** say what was found, with the next action on OK. A result that needs no decision leaves by itself after about a second.
- **When it did not:** a heading with what happened, and a sentence with what to try. A code only helps when someone can look it up, and it goes in the details.

## Light, vibration and sound

The same few signals everywhere, so that a person can use the device without looking. The rhythm carries the meaning and the color repeats it, for who does not tell red from green. A screen or a mod gives a [`Signal`](../../crates/design/src/signal.rs), never a color or a tone. Done and Failed end by themselves, Attention ends with any key, and the others last as long as what they say. Vibration and sound only come once, when it starts. What comes while the work goes on, such as a remote that was heard, is said once over the light of the work: `Change::Heard`.

| | Light | Vibration | Sound |
| --- | --- | --- | --- |
| **Done** | Green, once | One short | Two notes, going up |
| **Failed** | Red, twice | Two short | Two notes, going down |
| **Working** | Blue, slow, while it lasts | None | None |
| **Sending**, answering a reader, or typing on a computer | Purple, steady, while it lasts | A tick when it starts | None |
| **One command**, a key of a remote | Purple, short | None | None |
| **Attention** | Amber, long and short, until a key is pressed | One long | One note |
| **Asking**, only the firmware, and no mod can give it | White, steady | Short, then long | One note |

The light of the display goes off half a minute after the last key, and not while the person waits for work that has an end. Listening goes on in the dark. What it hears, a screen that opens by itself and what comes behind the lock light it again. What is sent without an end, such as a badge in use, stops after five minutes without a key, whatever else comes in between, on its own screen and one held key from going on. A key lights it and does what it says, because the picture is there without the light. What cannot be taken back takes a held key, so there is half a second to see it first.

No signal is the only one to say something: the screen says it too. Silent mode turns off sound and vibration, never the light or the screen.

## Motion

The display takes a moment to change a dot, so motion is in few and large steps. It shows that something is alive, and it never delays a key. Nothing moves on a screen that is waiting for the person, except a name too long for it.

## What belongs to the firmware

A mod can draw a picture of anything, so what protects the person is not how a screen looks. It is what a mod cannot get:

- **Back never reaches a mod.** It always leaves, and held it always opens the quick panel.
- **The passcode is only asked after Back.** On a false lock, Back leaves the mod, so a passcode is never typed into one. After three wrong ones in a row, none is taken for 30 seconds, and for twice as long each time after that, up to four minutes. One that was begun and left for 10 seconds has to begin again.
- **A permission is given by the firmware,** on a screen of its own, with the mod stopped. It takes a held key pressed after the question came up, and Back is always no. The firmware writes the sentence, and says who asks, with a picture of its own for each: the name of the mod, or the address of the site. So a mod called "github.com" still looks like a mod. While either cannot be read whole, or has letters or spaces that could be taken for others, there is no way to say yes. So a mod has a name of at most 30 letters, and such a sentence is at most 40.
- **A mod asks for a signal to be sent, and the person sends it,** with a held key on the firmware's screen.

The device locks itself after a minute without a key, or as the person sets it, but not while something goes on. What comes by itself gives the person that time once more, and only once. Only Back wakes it and lights the display: a press asks for the passcode and, when there is none, Back has to be held. That is what protects it in a pocket. The person finds the screen as it was. When it locks by itself, a question is not answered: it waits.

## The dolphin

It is on the lock, at the first start, where a list is still empty, and at the end of a long job. Never beside a list, a failure or a question.

## Words

The voice is in [Brand](brand.md#voice). On the device, also:

- **An action is a verb:** "Read", "Save", "Send". A place is a noun: "Files", "Settings".
- **Capital only on the first word.**
- **Short in both languages.** Portuguese is usually longer, so write it first. In portrait, a row with an icon has 50 dots for its words, about 11 letters.
- **The same word for the same thing.** We "read", "save", "send" and "delete". We do not also "scan", "store", "transmit" or "erase" in the interface.
