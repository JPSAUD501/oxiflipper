# Jobs

A job is what the device does for a person or a program for a while: learn a signal, save a remote, send it for as long as a key is held. [`crates/app`](../../crates/app) runs them, [`crates/ports`](../../crates/ports) is what they may ask of the device, and [`crates/pretend`](../../crates/pretend) is a device in memory to test them on.

Nothing here ran on a device yet. Which driver is behind which port is said in one place, [`ports/given.rs`](../../firmware/src/ports/given.rs), and [`areas.rs`](../../firmware/src/areas.rs) is where an area gets its own. The areas that are open there have no job so far, so the firmware runs a made-up one, in [the trial](#tests). What the jobs of an area get from the drivers is in [`firmware/src/jobs`](../../firmware/src/jobs), one file for each, and only examples run them. One has the whole area of Sub-GHz over its radio in the emulator, and [`run.py`](../../scripts/subghz-jobs/run.py) uses it as a person does.

## How a job lives

**One is in front, and it ends in one way.** However a job ends, everything it had was given back before anybody hears that it is over. So the next one never finds a radio still in use, and no screen shows "stopped" while something is still sent. Each port rests when what holds it is dropped, but for [a link that lasts](#the-shape-of-a-port), so this needs no care from who writes a job, and it holds for one that is dropped halfway.

**What is wanted is decided in one place, and that is the shell.** It gives each work once, and says after every key and every piece of news whether that is still wanted, by the screen that is on and the key that is held. So a way out of a screen that somebody adds later cannot forget to stop a job. The runner starts and stops what it is told and compares nothing. If it did, a held key would send a signal that has an end over and over, and a job that fails at once would start again without end. [`crates/foreman`](../../crates/foreman/src/lib.rs) joins the two.

**What the person opens gets its room, and nobody has to close anything first.** What is in its way is told to stop, whether it goes on beside the screen or was begun by a program, and the job begins as soon as that has given everything back. An agent never pushes away what a person does: it hears `BUSY`.

**A key that is let go is not Back.** What sends ends the code that is on its way when the key goes up, because half a code is one that no receiver understands. That holds before the job had its first turn too, or it would be up to the order of the tasks whether a short tap opens the gate. Back, the lock and a lost link stop it at once, in the middle of a pulse if need be. The shell only says that a work is no longer wanted, so whoever joins it to the runner says why: `LetGo` when a key came up, and `Person` for Back and the lock. Something that writes to a tag ends between two blocks. Whatever was told to stop has one second, a starting point, and is dropped then. Only a job that would leave the device or a tag broken is not stopped, and it is marked as `Critical` from the start. The link knows that too, so a program that wants to stop it hears that it goes on.

**One number for each job, whoever started it.** The link counts them, for a person with `Link::begin`. So a program that asks what goes on sees the person's job too, and is told `BUSY` with its number when that is in the way. It may also stop it, as it may do whatever a person can. When the link stops a job it says why, and that reason goes with the job to its end. So the screen and the program hear the same one. The lock and the end of a connection do not stop a person's job through the link, since only the shell knows whether they should. Whoever counts hears the end of each order, also of one that was refused or never began, or the link would be busy for good.

**What fits together is counted, not listed.** A job names the parts of the chip that it needs, by the table of [who takes turns](hardware.md#who-takes-turns), and two fit when they share none. So Sub-GHz runs beside a GPS on the header, and not beside another radio. [`Runners`](../../crates/app/src/runners.rs) has the one in front and a place for each that goes on beside it. When the one in front needs a part that another has, what only listens gives way, with `Why::GaveWay`, and what does more, such as 5 V on a pin, keeps it: then the one in front is told who has it. In the firmware the drivers borrow the parts themselves, and two that want the same do not compile together. This is the same rule for who has to say "in use" before it comes to that.

**There are four places beside the front, and each is for one thing:** the 5 V on the header, the beacon, what a program asked for that has no screen, and a radio that listens under its options. Nothing listens behind the lock, so what moves there has that last place. [`Side`](../../crates/foreman/src/side.rs) names them and says what happens when one is taken. What the person wants begins by itself as soon as it can, and nobody hears that it waits, because there is nothing that they could do for it. What a program asked for does not wait: the program hears `BUSY`, since later the person may be doing something else.

**What an area keeps goes with one of its jobs at a time.** The shell lends it with the order and has it back after the end, whether the job ended, was dropped halfway or never began. A job that waits for another one of its area gets it then, before its first turn.

**No work and no find is handed over by value.** The largest take thousands of bytes, and each queue and each step between two tasks would have room for that. On the device a work is a [`Slip`](../../firmware/src/slips.rs): a block of the arena with the work and four places for what it finds. The foreman and the runner pass its address on, and are there once for all areas. The block is free when neither the job nor the shell has anything of it, and a job that found four things waits until the shell let go of one. When there is no block for a work, its job is over before it began, and the screen says that too much is open. What [lasts](areas.md#beside-the-screen) needs no block, so it can begin while an app has all of the arena.

**A job can go on with another value.** `Runner::change` leaves it with the job, which takes it with `Running::changes` where that is safe: between two codes, or between two frequencies. Only the last one counts, so whoever turns a frequency quickly does not wait for each step. What it is for is said [where areas are](areas.md#a-work-that-changes).

## The end of the device

**There is one way to turn off, to start again and to erase, whoever asks:** the person, an empty battery, nobody at the keys, an update. [`Ending`](../../crates/whole/src/ending.rs) has the order and the limits, and [`ending.rs`](../../firmware/src/platform/ending.rs) of the firmware the parts. Each step begins when the one before it is over, or took too long. So what hangs costs its limit and nothing else, and the device is off after 11 seconds at the latest, or after 68 when something critical hangs. A restart also waits until OK and Left are up, for ten seconds at most, because they choose how the device starts.

| Step | At most |
| --- | ---: |
| All that goes on hears of the end at the same moment. A job stops | 1.5 s from then |
| An app or a script is asked to end | 2.5 s from then |
| What is `Critical` finishes, such as a card that is being formatted | 60 s from then |
| The settings are written, or erased | 3.5 s |
| The card is let go of | 3 s |
| The radio chips and Bluetooth rest | 1 s |
| The battery is cut off, or the device starts again | |

- **Nothing new begins once the end has begun.** Whoever starts something asks `begin` for a `Working` and gets none. What has none is cut in the middle.
- **The first who asks decides what comes next, and what a person wants erased is erased all the same.** So an empty battery in the middle of an erase does not leave the settings there.
- **A radio that somebody still has at the end could go on sending,** because a cable feeds the chips while the device is off. Then the device starts again instead, and the start stops both chips.
- **All of the limits are starting points.** The one of the settings has room for the three seconds that a write may wait for the second core.

**The device as a whole is a port too.** [`Machine`](../../crates/ports/src/machine.rs) says what the device and its card are, and formats, erases, restarts and installs. One task does one thing at a time, and an erase goes on when the job that asked is gone. An erase has no word for the keys of the factory, the one-time memory, the radio stack or the option bytes. A card is only formatted when its serial number is the one that the person said yes to. An erase of everything leaves a word beside the clock before it begins, so a start after a cut says that it was not finished.

## The shape of a port

**A driver writes `poll_*`, and a job calls `async`.** A port is a trait that works behind `dyn`, with functions that answer or promise to wake the one who asked. Beside it is a small type with `async` calls, such as `Files` over `Card`, and that is all a job sees. An area may be a module that is loaded from the SD card, and this costs least in both cases: a module has the thin side in it, and the driver stays in the firmware, once. If each module were generic over the drivers instead, it would have a copy of all of them. A copy has its own wakers, which no interrupt knows, so it would also not work.

**A buffer is of the one who asks,** and no port keeps it from one call to the next. The types see to it, as the borrow ends with the call. A driver that uses DMA copies to and from a buffer of its own.

**A silence is an answer.** Most codes are only over once nothing follows, and a job that listens cannot tell that by itself.

**A signal is asked for as late as it can be,** about 50 ms before it has to go out. When the sender took as many pulses as there was room for, a key that was let go went on for 1.7 seconds, since a repeat of NEC is only four pulses in 108 ms.

**What sends takes a `Permit`.** It is made where a key or a paired agent is known to have asked. It cannot be copied, so it moves with the work through the runner to the task that has the drivers, and is gone with the job. That task has no way to make one, and without one there is no `Sender`. `ports` only says that there is such a thing. The type itself is of the shell.

**Only one thing runs outside of the tasks: the device as a card.** Its reader wants the answer within 86 µs, and a task that draws keeps the others waiting for milliseconds. So `Near::act` lends the work, which is one future, to [`Urgent`](../../firmware/src/urgent.rs), and that polls it in an interrupt that stands above every driver and every task. The job still waits in its task, and to whoever writes one it is a call like any other. The rest of the ports knows of one thread, and stays that way. This is why it holds, by the types and not by care:

- **What goes there is `Send`,** the card as well: `act` takes a `dyn Card + Send`. A `Cell`, a `RefCell` or a `&dyn Clock` in a card does not compile. What a card shares with its screen is an atomic number, or a channel or a cell with a lock of `embassy-sync`.
- **Nobody else has it meanwhile.** The future is borrowed for as long as the wait lasts, and the chip and the wires with it. The job can look at what the card left for it, and touches nothing of the card itself.
- **Who lends takes back.** The guard of the loan is not `Send`, so the wait cannot move to another executor. It is dropped by a task, and every task is less urgent than the interrupt, so no poll is halfway then. It turns the interrupt off first, and only then does the task drop the work, which puts the chip to rest. Without a heap, a future that is waited for cannot be leaked either.
- **There is one.** The right to it is a part of the bench, so a second one waits for its turn. Nothing keeps the first waiting but the interrupts of the signals.

**Nothing in that interrupt waits for a port.** Random numbers come the other way: the task that waits asks the port for the next one before the card needs it, and it is in a queue when a reader chooses the card or its field goes. A card that is chosen more often than that goes on from the last one until the next is there.

What a card does keeps the drivers waiting too, for as long as [measured](hardware.md#the-nfc-chip). So it answers from memory and notes there what was said, byte for byte. The lines of the log, the picture and the file are left to the task.

**A link can last longer than a job.** With [`Computer`](../../crates/ports/src/computer.rs) there is a new job for nearly every key of the person, and a computer needs seconds to accept a keyboard. So this port does not rest at once when what holds it is dropped. What is down comes up after 50 ms, which leaves time for the next job to keep it down, and the cable and the radio are given back after 5 seconds. Both times are starting points. A job that ends lets go of what it pressed itself. What the person holds on purpose, such as Shift or a drag, comes up with those 50 ms when no other job asks for it.

**Whoever asks for the cable or the radio says for whom.** When the person opens a remote, the driver ends what else has them, and nobody is asked what to close. Only what would break waits for its end, such as a card that a computer writes to, and then the remote goes on by itself. A program takes nothing away, and hears BUSY.

## The card

**One task has the card, and jobs leave questions on a desk.** The calls of `crates/storage` borrow the storage and the buffer until they end, which cannot cross a `dyn` without a heap. So `serve` borrows the storage from whoever has it, for one question at a time, and each one who asks has a `Desk`, with room for one question and one block of 512 bytes. It costs a copy of each block. For that, a job, a program on the link and a script can have files at the same time, and they take turns by the question. Two hold it for longer. Who saves has the card until the file is whole or given up, as `crates/storage` can only save one at a time, and who measures how fast the card is would measure the others too. Nothing limits how long that is. So only what is at hand is saved like this. What comes slowly, such as an upload or what a script writes, goes to a file of its own, and `Files::replace` puts it in its place at the end.

**A question that takes long is answered in pieces.** `serve` asks the storage for calls that are [short](../../crates/storage/src/storage.rs): one that is not over does a part and says `Unfinished`, the desk keeps the question, and the others have their turn before its next part. Nobody above the desk ever hears that word. The longest part is meant to be no longer than writing 8 KB in two or three pieces, about 20 ms in the model of a card that the tests have, which is **Assumed** and was never measured. Without that a new folder on a card of 64 GB held it for 88 ms, what a large file leaves for 0.4 s, and an image of 16 MB for half a minute, in the same model. A format goes in pieces too, a turn for each, and meanwhile the files are `InUse`. What stays as long as it is: finding a name, which reads its folder up to there, and letting go of the card.

**A file gets its size with zeros in it.** `Files::lengthen` makes room for an image of a disk, a part for each call, so that whoever waits sees how far it is. exFAT keeps how much of a file was written, and what comes after that reads as zeros, so there it only takes the clusters. FAT cannot say that. It would be as fast to leave there what the card held before, and Momentum does. But an image goes to a computer, and with it would go what somebody deleted, without a word. So with FAT the zeros are written, 8 KB at a time. `Files::create_image` writes them on both: the first write near the end of an exFAT file has to fill all that is before it, and a computer that has the image as its disk does not wait for that.

**What was not whole goes when the card comes again.** The firmware gives a file a name of its own until all of it is there: `.oxiflip-`, what it is for, and `.part`, in the root of the card or in the folder of an app. [`is_draft`](../../crates/storage/src/draft.rs) knows them, and nobody else has such names. The [`Keeper`](../../crates/card/src/lib.rs) deletes those in the root before anyone has the files, so none is being written. Those of the apps go after that, and never while an app is open, because it goes on with its own when the card is back. Other files that are not whole stay. An update needs its folder `update/.new` after the device started again. What a program on a computer sends has a name that the program chose, and can be the only copy. A draft of the person, such as a signal that they did not save yet, is theirs.

**Nobody waits for the card without an answer.** Beside `serve`, `refuse_late` tells whoever waited three seconds, a starting point, that the card is in use. The one who saves goes on and hears nothing of it. The device does not ask the person what to close: the job ends with a reason that can be tried again. Two things are not late. A job that has the card itself is only slow. A card that is being prepared, with its free space counted, is waited for, since the screen says that it is being read. When the device starts, a question waits until the slot was looked at, or it would hear that there is no card. The desk of the device itself is never refused in the firmware: nobody looks at what it keeps meanwhile, and it has nothing better to do than to wait.

**A file that somebody holds is nobody else's.** A disk of the computer is a file of the card, and two who write to it at once would break what is in it. So [`Storage::hold`](../../crates/storage/src/file.rs) takes a file for one user, and every other call that would read, change, move or delete it, from whatever desk, gets `InUse`. There is one hold for the whole card, and it is where all calls go through, so no job has to ask first. It is over when the one who holds it drops it, and with the card. The person reads that the file is in use, and that a computer may have it, wherever they open, rename, delete or save it, and a program hears `FILE_IN_USE`.

**A disk image takes turns by the call.** Its files are asked at a desk of its own, and the code is the one of the card. Who copies out of an image writes to the card between two reads of it. So `serve_image` has the card for one call of the image, and gives it back before the next one.

**Who lends a disk keeps nothing from anybody else.** It goes on beside the screen, maybe for hours. So [`Lends`](../../areas/files/src/disks.rs) is a worker of its own in `areas/files`: it needs neither a desk of the card nor the `Workspace` for packed files, of which there is one, and its task is small. All of them share one port, in a `RefCell`, so a second one that wants to lend hears that the cable is busy. The same job may also be in front, and that is how a program asks for it.

**A desk is of one user, not of one job.** There are eight: for the screen that is on, for what listens beside it, for an operation without a screen, for the beacon, for the settings that a card brings, for the app or script that is open, for the pairings of Bluetooth, and for what the device keeps for itself. The firmware lends the way to the files from a desk to one job at a time, by a `&mut`, because a desk with two questions would mix them up.

**A change of the card is heard once.** The shell, the link and whatever shows how the card is each have a `Listener` of the [`Keeper`](../../crates/card/src/lib.rs). It first says how the card is, and then each change, in words that all of them share. Who did not listen for a while hears only what is true by then.

**A question that nobody waits for any more is stopped,** wherever the card is with it. That is safe because of what [`crates/storage` promises](overview.md#decisions). But who gave up the last step of a save does not know if the file is there. So a job that saves can be stopped until then, and does not give up that step by itself.

**A path cannot leave its folder.** A `Path` is made of the folder of the area, which is a constant, and of a rest that is checked: no `..`, nothing empty, and nothing that is too long.

**Settings are not on the card.** `Settings` keeps them in a store of the device, so that taking the card out changes nothing about how it behaves. That store is [in the flash](update.md#the-store). What a card can change about them is [little, and said there](update.md#what-a-card-brings).

## What it costs in RAM

Measured with the compiler for the chip, `-Zprint-type-sizes`, on the three jobs of the infrared test. A later change of the compiler or of a job moves these.

| What | Bytes |
| --- | --- |
| Learn, save, send: the job while it goes on | 760, 2,384, 872 |
| The task that runs any of them, with the runner's part. Only the largest counts | 2,536 |
| The runner, with room for four facts | 160 |
| A desk of the card, of which the firmware has eight, and the sheet that all of them share | 256 and 512 |
| The storage, and beside it the task that answers the desks | 3,388 and 4,064 |
| The task that keeps what the person has at home, and the table between it and the screens | 3,448 and 2,176 |

The lengths of a raw signal, 4,112 bytes for the 1,024 that a file can have, are not of the job. They stay with the area, because the next job saves or sends them.

**What takes a future takes the closure that makes it.** The compiler keeps an argument of an `async` function beside the variable that it was moved to, so each layer that takes a future has it twice. With two layers around it, the task that saves a remote takes 9,272 bytes instead of 2,536. The same goes for anything else that is large: lend it.

## Tests

`crates/pretend` has a card with a real file system that can be pulled out, a clock that a test moves, pulses that are given and collected, and faults to plant. A job is stopped there after each step that it takes, in each way that it can be stopped. After every one, nothing may be sending or listening, and the remote on the card has to be the old one or the new one, whole.

[`jobs-test`](../../scripts/jobs-test/run.py) runs the whole firmware in the emulator, with a made-up area that listens with the CC1101 and with the chip for NFC. It presses the keys, and looks at both chips from outside: they rest before anybody asks, after Back, and after a panic with one of them on.

[`files-test`](../../scripts/files-test/run.py) runs the desks of the firmware in the emulator: five jobs that ask without a pause, a save that takes five seconds, and a card that is pulled out in the middle. [`disk.py`](../../scripts/usb-test/disk.py) gives a file of the card to a computer there, while another desk wants it in every way that there is, and ends that with an eject, with Back, with the cable and with the card. [`screen.py`](../../scripts/usb-test/screen.py) does that from the screens of `areas/files`, with the keys, and reads what the person is told each time. [`whole-test`](../../scripts/whole-test/run.py) ends the device there while a job saves, while everything hangs, and while a card is formatted, and erases all of it. [`infrared-test`](../../scripts/infrared-test/run.py) has the shell, the runner, the real drivers and the area of infrared together, and presses the keys. [`file-jobs-test`](../../scripts/file-jobs-test/run.py) presses the keys of the real area of Files over them, and dosfstools and mtools read what it left on the card and in the disk images on it.
