# The icon of an app

![Every icon, light and dark](gallery/apps.png)

A list of apps is found through by its pictures, so each app of ours has its own. It is in `icon.rs` of the app, `App::ICON` names it, and nothing that goes through all the apps compiles without it.

- **Draw what the app is about, and not a letter of its name:** a tomato for Pomodoro, a hand that taps for BPM Tapper. A game shows the thing that a person remembers of it. When the task has a picture that everybody knows, take that one.
- **One thing, or two at most.** Of a scene only specks are left. What changes something into something else is that thing over an arrow, as in iButton Converter.
- **9 by 9 dots, all of them used.** Lines are one dot wide, and whatever is apart has a clear dot between. An odd width has a middle, so what is the same on both sides uses all nine.
- **It is read in both colors.** In the row that is selected light and dark change places, so nothing may depend on which one is the ink. Give a large black shape a hole or a notch that says what it is.
- **It looks like no other.** A test counts the dots in which it differs from the other apps and from [our own icons](interface.md#icons). Two apps that do the same say what tells them apart: Hex Viewer has a lens, Hex Editor a pencil.
- **It is ours.** The picture of the app in Momentum is not copied, nor the logo of a product.

Then run `cargo gallery` and look at [the rows](gallery/apps.landscape.en.png) from as far as you hold a Flipper. If you cannot name it with the words covered, draw it again.
