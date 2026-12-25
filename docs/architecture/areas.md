# How to add an area

An area is one thing that a person uses the device for: remotes, badges, settings. Each has a crate in [`areas`](../../areas) and one line in [the registry](../../crates/catalog/src/lib.rs), and knows no other area. So many can be written at the same time: they meet only in that line and in `Cargo.lock`.

An area is one definition, the trait [`Area`](../../crates/ui/src/area.rs), for the keys, a paired agent, a shortcut and a script. None of them has a list of its own, so none can be forgotten. [`areas/settings`](../../areas/settings/src/lib.rs) is the smallest whole one, and [`areas/infrared`](../../areas/infrared/src/lib.rs) has files, work and an operation.

## The steps

1. **Begin.** The crate is there, with `pub type Nfc = Planned`, which shows nothing. Put a type of your own in its place and write `begun` at the end of its line in the registry. Then the simulator and the tests have it, and the firmware does not.
2. **Fill the `Card`:** the name, the title, the icon, the files that it opens, its entries and its operations. An entry is a screen that a shortcut or a program opens by name, such as `infrared.learn`. The name is for good, because shortcuts and scripts keep it.
3. **Make the area a value.** It is an enum of its screens with what each one needs, and it is the whole state: there is nothing beside it. It has at most 4 KB, which the compiler checks, because every open area takes the room of the largest. What is longer stays on the card, and the area keeps where it is. When something has no room, a screen says so.
4. **Show it.** `show` gives one `View` with a name, `to.view("learned", &view)`. The picture and what an agent reads both come from it. The name is the same in every language, and the first screen has an empty one. [Interface](../design/interface.md) says which piece to pick.
5. **Write its words** as `Both("Test", "Testar")`, next to where they are used. There is no way to have only one language. Those that every area needs are in [`words::common`](../../crates/ui/src/words.rs). A text that came from a file, a radio or a person is a `Name`, and then an agent is told that it is not ours.
6. **Answer the keys.** `touch` does what OK does when `is_ok` says so, and never because of the key. It gives a `Step`: a change here, `Leave`, or `Go` to another area by its name or by a file.
7. **Say what is to be done, and do not do it.** An area knows no hardware. `work` gives a value with all that whoever does it needs, such as the file and the place of the key in it, and `heard` gets what came of it. To stop is to have another `work`, or none.
8. **Answer a program.** `ask` gets one operation of the card and opens the area where its screen shows that. The `work` is the same as for a key, and so is the code that does it. `found` is what it gave.
9. **Keep settings with [`options!`](../../crates/ui/src/options.rs).** Each one is a choice between values with names, so it can go to a file and come back.
10. **Give its `scenes`,** one for each screen and for each way that it can go wrong, with made-up things in it. The pictures of `cargo screens` come from there, and so do [the checks](../../crates/catalog/tests/screens.rs) for all areas: the words fit in both languages and both ways to hold the device, also after a child pressed anything, Back leads out, and what an agent is told is what the person sees.
11. **Test what it does,** with a pretend port in the place of the hardware, as [infrared does](../../crates/catalog/tests/infrared.rs): the same thing with keys and as an agent.
12. **Finish.** When what is there is of use to a person, take `begun` away.

An operation or a kind of thing found that the protocol does not have yet goes into the `.proto` files first ([Agents](agents.md#one-source-for-every-type)).

## What does the work

Whoever has the hardware asks the shell after every key, every tick and every event, and needs to know nothing else about an area:

- **`Shell::order`** gives what to begin now, once, with a `Permit` when it sends, writes or erases.
- **`Shell::wants`** says whether it is to go on. When it does not, the work ends at once. A command, such as one press of a key of a remote, still goes out whole.
- **`Shell::tell`** brings back what was found, how far it is and how it ended. What comes of a work that nobody wants any more goes to nothing.

**A `Permit` is the only way to send, write or erase.** Whatever does one of these takes a reference to it. Only the shell makes one, from a key whose picture said so or from a paired agent, it cannot be copied, and it goes with its work. It says who did it, for the record. A test gets one the same way, by pressing the key.

## An area on the card

An area whose code is loaded from the card ([why](overview.md)) has to fit the same definition. So what crosses it is a value, or a call that is over when it returns, and a line of the registry can stand for code that is somewhere else. An area gives a `View` and never draws: one with a `Content::Drawing` would need a copy of all of `crates/design` in its module. That this is enough is **Assumed**, as no area is loaded yet.
