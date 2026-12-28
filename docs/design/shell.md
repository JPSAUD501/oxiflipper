# The shell

What the [`Shell`](../../crates/ui/src/shell.rs) and its [`Guards`](../../crates/ui/src/guards.rs) do by themselves, for every screen. Who writes a screen does not need any of it: that is in [Interface](interface.md#what-a-screen-says). This is for who changes the shell, and says what each rule is for.

One idea is behind all of them: **a key is for the picture that was there as it went down.** The shell sees what that was from the picture itself. A [`Frame`](../../crates/design/src/frame.rs) knows what each key does on it, to what, and with which value, so two of them can be compared, and no screen has to say when its keys changed.

## One key

- **A direction answers as it goes down.** OK and Back answer as they come up, because they can also be held. Where OK is an `Action::at_once` it answers as it goes down, too, and however short the tap, one whole code goes out: a gate does not hear half of one.
- **A picture on its way is only for the eyes.** One picture becomes the next in a tenth of a second ([Motion](interface.md#motion)), and the keys go by the next one from the beginning. What is on the display meanwhile is made apart, in [`passing`](../../crates/ui/src/shell/passing.rs), and nothing else asks for it, so no key does anything else because something moves.
- **OK does what the picture says.** A screen gets `is_ok` from `Frame::offers`, asked with the picture that is on the display. While our words on it, or the name of what OK acts on, are not whole, it offers nothing that sends, `commits` or is held.
- **OK does one thing, and at most a second one when it is held.** Both are on the picture. The held one counts only when it was there as OK went down, and never on a press that was already on its way. A picture that offers two for the same touch is broken.
- **An arrow can have two uses, too, where a screen says so.** It then answers as it comes up, or after 500 ms, and not as it goes down. Everywhere else a direction answers at once.
- **Arrows can act for as long as they are down,** as a stick does. Two of them act together, and when one comes up the other goes on. Any other key ends both.
- **What sends also needs the same value.** On one remote, Up for a temperature is not Up for a timer: what comes with the number, "°" or ":", and the names of the facts beside it are a part of what the key does.
- **A hold is 500 ms, and counts from when the picture says what it does.** One that began before has to begin again, and so does one under which anything changed: another gate, or the same script with something else in it. The same goes for a press that is not up yet, also when what was there comes back before it is. Work that gets further, or something that was heard, leaves it alone while the picture says the same about OK. After a tap the mark blinks twice.
- **While OK is held the arrows do nothing,** neither on its way to 500 ms nor while it sends, because they are a ring around OK and a thumb touches them. Letting go of it ends it, and so does Back.
- **One touch at a time, and one command for each.** However many keys a thumb was on, a screen gets one touch per key or tick, so whoever does the work asks `Shell::order` in between and loses none.
- **What only makes sense once does not repeat.** A key that stays down changes the volume again and again, but turns the TV on, or the picture around, only once.

## Two keys, or two taps

- **Two quick keys both count,** even when the second goes down before the first comes up. An arrow that goes down under OK waits for OK to come up. After less than 500 ms OK was a tap, and every arrow from under it counts next, in order and up to eight, also one that came up first. One that is up by then never repeats. Otherwise OK was held, and the thumb only touched them. When something else comes to the screen by itself, they are for nothing any more. It counts on what the first one brings only when it sends nothing there, or does the same to the same thing as before.
- **Back takes back an OK that is not up yet,** and then does what it always does. Who sees the mistake with the finger still on OK reaches for Back. A key that `commits` with a press, OK or an arrow, does nothing before it is up, however long it is down, and any other key takes it back, also one that does nothing yet. That key then does what it always does, unless it sends or `commits` too: a thumb on `End` that touches Right does not go on with the script. The picture shows that the finger is on it.
- **The second half of a double tap does nothing that matters.** When a press opens a screen where the same key sends, runs, answers or types, that key waits for 300 ms after it is up, however slow the tap was. The same goes for closing the panel over one, and for OK that would stop what the first press began.
- **A finger that stays down is no tap.** Where OK sends for as long as it is down, it begins after 150 ms all the same: who knows the gate opens its screen and keeps OK down.
- **Who is in a hurry taps again and again.** So each tap that does not count makes the next one wait as long, for what `commits`. Anything else waits once: who hits OK to end the wrong script ends it, and does not run it again. After it ended the wait is 700 ms, because the same key runs it.
- **A tap on what takes a held key takes no time away from it.** On Erase it takes one letter away, also while the hold still waits. A key held for that long does nothing at all.
- **The key that skips the start does nothing else,** unless it is Back on a locked device, and the next one counts at once.

## A new picture

- **Whatever brought a screen, nothing that `commits` is done on it for 300 ms.** With a key that was down as it came, not until 300 ms after that key is up. The end of a long name waits as long, so that it is read too.
- **When something changes by itself, the keys that came to do something else do nothing for 300 ms,** and have to be pressed again if they were down. On another screen that is every key. On the same one it is only OK and the arrows that send or `commits`, each by itself, so a title or a number that never rests does not take Back or the list away from the person.
- **OK that still sends the same to the same thing is not ignored,** as after "Sent": a person whose gate did not move tries again at once.
- **A question that a press answers takes no OK for 700 ms,** because it may come while the person goes through a list.
- **When a press changes what the keys do,** as on a remote with more than one layer, the key has to be pressed again. A key that only brings up other keys does it at once. After one that sends, the layer goes back when the key is up and its mark is gone.
- **A screen never leaves by itself while a key is down.**

## What opens

Most of the code is on the SD card, so a screen may take a moment to come.

- **What was there stays for 150 ms, and then "Opening" says so.** Most screens are there by then, and a picture that only flashes makes a device look slow.
- **No key does anything meanwhile but Back,** which ends it as it goes down. The screen before is there again as it was.
- **OK that is still down sends as soon as it can,** however long that took, and stops when it is up. The person is there and waits for it.
- **OK that is up again sends once,** as a short press does, when the screen is there within a second of the press. After that the person may have put the device down, so the screen opens and waits for a key.
- **Back, the panel and the lock take that permission away.** What opens is there when they are gone, and has sent nothing.
- **What does not come says why,** and OK tries again. That key only opens it, because the picture does not say that it sends. Without a card it goes on by itself when there is one.
- **An agent waits as well,** and the picture says that it acts. Back stops it. A key of the person comes first while the last picture is still there: they press what they see.

## Work, and stopping it

- **Only the person starts what acts on something else.** No event starts to send, a gate stops when OK is up whatever is on the screen by then, and a gate or a script that a question interrupted does not go on after the answer. Listening and reading do. Apart from a paired agent, nothing else lets a signal out. What lets it is a `Permit`, which the shell makes for one work and gives once. The next key, or an event that changes the screen, takes it back when nobody took it. How the job before it ends does not.
- **A Back that goes down where work goes on always stops it,** however new that screen is: to stop is safe, and what comes next may be the part that cannot be stopped. Nothing may be sent from the moment it goes down, whether it then leaves or opens the panel. While it is down, `Shell::happened` takes no event, so a login that comes just then does not take the Stop away.
- **What breaks when it stops halfway does not stop.** During `Says::Critical` no key does anything, neither the panel nor the lock comes over it, and no event takes its screen away. It does not begin while `Shell::is_stopping`, and a build for tests stops when it does. While it still waits for the job before it to end, it has not begun, and Back takes it away.
- **A question says how it ended.** After a yes a screen says "Allowed", and when whoever asked did not wait it says "Expired", so nobody thinks that their yes came in time. The next question of the same kind takes the place of that screen, so an old answer never shows up after it. A no is silent, because the person chose it. A build for tests stops where a yes only goes back.
- **What was found and not saved is no news when it is opened again:** no light and no sound.
- **What comes of a work goes to the screen that wants it.** After the person left, or after another key began something else, it goes to nothing. How a command ended is the exception, because it goes out whole.
- **When a job is over and its screen still wants it, the shell stops it there,** as Back would. So no screen says that something goes on when nothing does, whatever ended it: a program, a cable, or a job that gave up.
- **An `End` of a pause `commits`,** so who presses OK to see a dark display does not lose the place in a script.

## What comes by itself

A `Guest` comes over the screens, and all of them are where they were when it goes. It has no room of an area, so there is place for one however deep the person is.

- **The one that matters most is on.** That is an alarm, then a question, then a notice, and among equals the one that waits longest. One that has to make room comes again.
- **None comes under a finger, over a panel, in the place of a question that is there, or while something is sent.** The person is called once, with light and vibration, for what waits because of that. A notice also waits, without a call, for a screen that shows the same by itself, such as the one of the battery. An alarm does not wait: it closes the panel and ends what is sent. Only `Says::Critical` makes it wait, too.
- **What reads, listens or runs goes on under it.** The screen there hears what comes of it, and the person sees it when the guest is gone. Back on a question is only a no to that question. When a program is what goes on, Back stops the program first, and the question stays.
- **Nobody answers a question on a locked device.** One that was there as it locks is answered with `Locked`, and one that comes later at once. A notice waits, and the lock says that something does.
- **An alarm rings over the lock, also in silent mode, and opens nothing.** Its vibration and its notes come again with each round, and the display blinks with them. Any key ends it, because who reaches for it in the dark does not look. Back is for a little later. A held Back opens the quick panel as always, and on a locked device nothing more.
- **A question that nobody should answer blindly has a row for what it is about.** OK there answers nothing: it opens a page to read, Back leads to the same question again, and the time stands still meanwhile. The settings that a card wants to change are one, and the page has each with its new value.
- **A question stands for a minute.** Whoever asked may also not wait that long. In both cases the display says "Expired", so nobody thinks that their yes came in time.
- **One that counts down shows how much time is left,** with a bar that gets shorter and with no number: in a `Message` a held OK is for every word, so none changes by itself. Its time goes on while the lock or an alarm is over it, and what happens at the end is up to whoever let it come. An empty battery is the first.
- **A guest can take a third answer, with Right,** when a no would be read in two ways. For an empty battery OK turns the device off, Right keeps it on, and Back puts the notice away while the time goes on. Back has no word there, because it only does what it does everywhere.
- **After a yes the display says so for a moment,** unless whoever asked still has something to do for it: a phone that is pairing decides too, so what is said then is how that ended. A guest says which of the two it is.
- **The code of a pairing comes over what waits for that computer,** such as a script or a remote, also with a keyboard on the screen. It is what the person looks for just then, so it does not wait as other questions do, and what waits goes on under it.
- **The key that says yes is the key for what it opens.** When a yes leads to a screen that begins something, its permit goes there with it.

## Beside the screen

- **What goes on has a mark on every screen,** in the panel and on the lock: 5 V, "Find Flipper", a disk image that the computer has, a radio that listens, a GPS. Where the title has no room for it the title comes first, and the panel still has all of them.
- **A switch has a row in the panel, right after the lock,** while it is on. The row stays until the panel closes, so a second press turns it on again and nothing else moves under the thumb.
- **5 V, "Find Flipper" and the disk go on behind the panel and the lock,** because the person turned them on for something that is not on the display. What listens for a screen pauses there with the screen, but for what the person left [listening behind the lock](#behind-the-panel-and-the-lock).
- **What an agent turned on ends with Back,** as all that it does, and with the lock when no program may work there. What the person turned on, Back never ends.
- **The dolphin behind the lock is a picture and nothing more.** It is there when the person chose that, and moves when they chose that too and somebody can see it. It never lights the display or keeps it lit, it reads nothing in the dark, and a question or the passcode over it stops it. When it may not move, its first picture is read once and stands. Upright it is above the words, because they would cover half of it.
- **The cover is only a picture.** The device is locked from before its first step, and open from before it goes up. No key and no radio waits for it: a key does what it does on the locked screen, wherever the cover is. It is one of [the ways from one picture to the next](interface.md#from-one-picture-to-the-next).
- **The light goes off once the cover is down,** because who locks the device is done with it. Back, or something that calls the person, lights it as always. After a start it stays on, because the person is about to open it.
- **"Dolphin moves" and "Cover slides" are two settings,** because a person may want the dolphin to go on behind the lock and still not wait for a cover to see the time. The first is about what is there for as long as the lock is, and the second about how it comes and goes. Without the second the cover is there, and the light off, on the next frame. With less motion on the whole device it is there at once too.

## The SD card

- **It says what it needs once, over the screen that needs it,** and goes by itself when the card is there. A card that goes in while nothing waits for it is one sound, and no screen. One that comes out is another one, so a card that worked itself loose is noticed too. Behind the lock neither says anything.
- **Two troubles are both said,** one after the other, each over the screen that has it. A third takes the place of the lowest.
- **Nothing is written because a card came back.** The person does it again.
- **Back does without the card:** it stops what waited for it, and the screen under it is there again.
- **It waits for what is critical.** Nothing about the card comes over that.

## A work that asks

A script says on its page all that it sends, and OK there is the yes for the whole run, whatever its screens show meanwhile. It is gone when the run ends, and when anything stops or covers it.

A work that only finds out on its way what it wants to send, as a login key does, is still the same work: its screen asks, and what the person says goes back to it with `Shell::lets`.

- **A yes is for one signal,** or for all of them until the end when "Mods send" is "Ask once". What writes a tag or deletes something is asked for each time.
- **The shell keeps that yes, and not the work.** It is gone with the end of the work, when the device locks, when the quick panel opens, and when Back stops a signal.
- **A no is for one signal.** The work goes on, and hears of it.

## Behind the panel and the lock

- **Back, held, gets to the quick panel from anywhere,** even as a job ends. It stops the work: nothing is sent, typed, read or asked behind the panel or the lock, but for [the switches](#beside-the-screen) and what listens behind the lock.
- **What the person left listening goes on behind the lock,** when its screen says `Nature::listens_locked`: they lock the keys to put the device in a pocket, and wait for a remote. Each thing that is heard has its light, vibration and sound, the display stays dark, and "Something is waiting" is on the lock. The device does not turn itself off meanwhile. The quick panel stops it, so a lock from there does too: the row "Lock" of the options of that screen is the way.
- **What comes up behind the panel waits until it closes.** A key that began over the panel does nothing under it that `commits`.
- **The lock says once, with light and vibration, that something came,** also when that was behind the panel before it. It has "Something is waiting" until the person opens it, but never what it is. What comes again and again does not call again for five minutes, or until Back is pressed, unless the first was only news and this one wants an answer.
- **When the device locks by itself, a question is not answered:** it waits. What comes by itself gives the person the time before the lock once more, and only once.
- **Turning the device off and on opens nothing.** With a passcode it starts locked, also after an update, unless the person turned that off and it was open when it went off.
- **A wrong passcode is kept before the screen says that it was wrong.** Until then the steps stay on the display as they are, and none is taken. So whoever pulls the battery out when they see it has lost the try. What is left to them is the few milliseconds between the last step and the end of the write: a cut there takes the try back.
- **The right one opens at once,** and that the count is back at zero is kept behind it. A cut in between leaves the device locked, with the count from before.
- **What cannot be kept is not a free try.** The lock says to wait, stays closed and takes nothing for 30 seconds. The count goes on in memory, and is offered again after that time. When the flash is broken for good, a restart takes these tries back, and nothing here can help that.
- **After a restart a wait begins again, whole.** The device cannot know how long it was off: without a battery its clock loses the time, and somebody can set it. It only knows how many were wrong. So a count that ends in a wait gives all of that wait, also to a person who had waited already, for four minutes at most.
- **Deleting after ten wrong ones begins once that is kept, and only ends when all is gone.** A restart goes on with it, whatever the settings say by then, because they may be gone. Neither the passcode nor Up at the start opens the device before that. When it fails, the lock says so and OK tries again. The next start says what is gone until somebody read it. It does not say why, because nothing is left that could.
- **A reset of the settings takes the passcode too,** and the next start says so in the same way: OK there opens the device. A cut on the way leaves it as it was, with its passcode, or like that, and never locked without one.
- **A lock that cannot be read opens nothing.** Its record is damaged, or a later firmware wrote it in a way that this one does not know. Whether there was a passcode is in that record too, so the device takes the worst. It starts locked, whatever the settings say, and Back shows "Passcode lost". No keys are asked for, because no right ones are known, and Up at the start forgets nothing. The way out costs the person their data: OK, held, deletes everything on the device and on the card, as after ten wrong ones. One that a later firmware wrote stays as it is until then, so that firmware still opens the device with the passcode. So that this is rare, the record is there twice, and one of them is enough. It cannot help when both are damaged. Damage in the first eight bytes of a record looks like a battery that came out during the write, so when both have it there, the record from before counts.

## The quick panel

- **Its order is the one of a person who has the device in the hand and does not want to look:** the lock is first, and turning it off is one Up away.
- **Left and Right change volume and light,** five at a time, and turn a switch. OK does nothing with an amount. A step of the volume turns the sound on and plays a note, and the light never goes so low that the panel cannot be read.
- **"Settings" opens over what is there,** so Back returns to it. When nothing can make room, because all that is open has something that was not saved, the title says to go back first. Nobody is ever asked what to close.
- **"Close" is there only while a mod or a script is open,** right above turning the device off, so it is two Ups away and never under the finger that wants to turn off. It gives what it closes two seconds to save, and asks nothing.
- **What the device cannot do has no row.** Whoever has the hardware says what it can in `Shell::has`.
- **An area can ask for the same things** with `around.asks`: lock, lock only the keys, turn off, open the panel. It counts only as the answer to a touch.

## A paired agent

What it can do and what it is refused is in [Agents](../architecture/agents.md#the-screen-for-an-agent). The rules for fingers are not for it: it does not wait for a long name to go by, for the end of a double tap, or with a key held down. It read all of the screen as data.

- **It does what the keys do on the picture, and nothing else.** So it cannot send from a screen that a person could not send from. Where OK or an arrow has two uses, a press is the first and `is_held` the second, and choosing a row is always the first.
- **To choose a row goes through the list at once.** No picture is drawn for the rows on the way, as nobody reads them.
- **A text that is too long for an answer has "…" in the middle.** Both ends are kept, because the names of two files are often the same until the last letter.
- **Some answers are only the person's.** On a question a program has only Back, which is a no, and it cannot move the row to another answer either. It is refused on what an area marks with `Nature::is_only_for_person`, and for a setting that is `@person`. For an operation with `needs_yes` in the protocol the shell lets its question come, and does it only with the `Yes` of that question, which a key makes and nothing can copy.
- **What it does is not for the person's next key.** A key that they were about to press as the screen changed does nothing for 300 ms, as with everything that changes by itself.
- **Each thing that goes on belongs to who asked for it, and has that with it.** A command that waits and a job say so themselves. What goes on by itself, such as listening or reading a folder, belongs to who opened that screen or began it there. When something of an agent was over it and it begins again, it is still the person's, and the other way round. Nothing goes by who acted last.
- **Back stops it at once, and takes all that it has in one step** as the key goes down: the command that nobody took yet, its job, and what would go on by itself on each screen that it opened. So whatever ends in that moment, nothing of it begins after. What the screen says about itself is not asked for that, as a screen that only reads does not say that it is at work. What the person does on the screen that it used stops too.
- **That one Back does not leave the screen, too.** It counts for an agent that acts, and for two seconds after: who sees the device do something by itself reaches for Back, and may be a moment late. Held, it still opens the panel. After it nothing of the agent is left that could take another Back, so the next one is the person's and leads on. For ten seconds nothing that the agent asks for is done.
- **Behind the lock only a job goes on that an agent asked for by its name,** and only where the person let programs work there. The screen stays dark and nothing vibrates, as the device is in a pocket: the light tells. A question that comes of the job waits under the lock. Back stops the agent, and is the key of the lock as well. Turning the device off ends the job, also on a cable, where the chip stays on.

## Typing on a computer

- **What is typed in the command line goes into the keyboard on the screen,** when there is one: letters of both cases, Left and Right in the text, Up and Down to its start and its end, Backspace, Ctrl+A to clear, and Enter to save. It is the same as with the keys of the device, so it needs no yes of its own.
- **Without a keyboard on the screen,** a key of the computer stands for one of the device where it can.
- **It counts as the person,** so the display stays on, and the lock and the turning off wait.

## A display that a program has

A program that was let in can draw on the display by itself: an app on a phone, a Video Game Module, or `oxi screen draw`.

- **The person reads who has it before the first picture,** for a second and a half that they see, whatever the program sends meanwhile. No key is for the program before that. One that never said its name is "By cable", "By Bluetooth" or "A module", which is all that the device knows.
- **The outer ring stays the device's,** with the dashes of an agent. So nothing that a program draws passes for a screen of the device.
- **Back takes it back as the key goes down,** and the screen is there where the person was. Held, it still opens the panel. The program is held off as any that Back stops.
- **The other keys are the program's,** with the long press and the repeat that programs know from upstream. Its picture and its keys stay in landscape also when the device is in portrait, as it was made that way.
- **The lock, an alarm and an empty battery come over it,** and Back is for those then. A key that was down is let go for the program. A question or a notice waits, and the person feels it once.
- **None gets it while something goes on,** or while something of the device covers the screens. The program hears that the device is busy.
- **Pictures do not keep the light on.** Only keys do, so a program that is left alone does not empty the battery or hold off the lock.

## In the dark

- **A key lights the display and does what it says,** because the picture is there without the light.
- **What `commits` does nothing until 700 ms later,** held or not, also when it was a key coming up that lit the display, so nobody does it by tapping twice at a dark display.
- **While something goes on, an arrow only lights it,** and so does OK unless it sends. Back stops the work at once.

## The way it is held

"Turn" in the quick panel goes back from portrait to the hand that used it last, also after a restart. Going past the other hand in the settings does not count as using it.
