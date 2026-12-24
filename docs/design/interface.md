# Interface

The display has 128 by 64 dots, each on or off, and there are six keys. A person holds the device in one hand, often standing, often in a hurry, with a card or a remote in the other. These rules are for that moment.

## Before drawing a screen

Answer these three, in order. If one has no answer, the screen is not ready.

1. **What did the person come here to do?** That is what the screen opens on.
2. **What do they need to see to do it?** Show that. Leave the rest one step away, or out.
3. **What will they want next?** Put it on OK.

## Principles

- **Start from the thing, not the technology.** "Read a card" and not "NFC, ISO 14443-3A". The technical name shows after it is known, for who wants it.
- **One screen, one decision.** Two questions are two screens.
- **Good defaults instead of settings.** A setting is a question we could not answer ourselves. Try to answer it.
- **Never a dead end.** An empty list says how to fill it, and an error says what to try.
- **Nothing dangerous by accident.** Erasing or overwriting asks first and names what will be lost. The selected answer is the safe one. Anything that can be undone does not ask.
- **The same thing in the same place.** A person who learned infrared already knows how to use Sub-GHz.

## Keys

| Key | Always |
| --- | --- |
| **OK** | Does the main action. The label in the bottom right corner says which |
| **Back** | Goes one step back, and stops what the screen started. It never does anything else |
| **Back**, held | Goes home from anywhere |
| **Up**, **Down** | Move through a list, or change a value. A list goes round at its ends |
| **Left**, **Right** | Change what is shown without leaving it: the next page, the other tab |

- A held key is a shortcut to something that also has a visible way. Nothing exists only behind a held key.
- Holding a key to transmit is the exception: it sends while held, as a real remote does, and the screen says so.
- A key that does nothing on a screen stays silent. No "invalid key".

## Measures

| | |
| --- | --- |
| Title | `7x13 bold`, at the top, over a line at row 14 |
| Content | From row 16, in rows of 12 dots: four of them |
| Text | `6x10`, 4 dots from the left edge: 20 characters to a line |
| Action | Bottom right, filled, one or two words |

| | |
| --- | --- |
| ![A list with the first row selected](../screens/language.en.png) | ![A title and a paragraph](../screens/about.en.png) |

- **Filled means selected or active,** and only that. No other decoration uses a filled block.
- **Text is never smaller** than the body font, and never touches an edge.
- **A long name** is cut with an ellipsis, and moves only while it is selected.
- **Every measure lives in [`components.rs`](../../crates/ui/src/components.rs).** A screen is made of components, and does not place text by hand. When none fits, make or improve one, so the next screen gets it too.

## Waiting, success and failure

- **At once:** a key changes the screen on the next frame. A task too slow for that shows that it started.
- **While it runs:** say what is happening and what the person should do: "Hold the card still". When the end is known, show how far it is. When it is not, show movement.
- **When it worked:** say what was found, by name, with the next action on OK. Success does not need a screen of its own to be dismissed.
- **When it did not:** a sentence with what happened, and one with what to try. A code only helps when someone can look it up.

## Sound, vibration and light

Three signals, the same everywhere, so a person can use the device without looking:

| | Vibration | Light | Sound |
| --- | --- | --- | --- |
| **Done** | One short | Green, once | Two notes, going up |
| **Failed** | Two short | Red, once | Two notes, going down |
| **Working** | None | Blue, slow, while it lasts | None |

Transmitting is the one state with a light of its own, purple, for as long as it transmits. No signal is the only one to say something: the screen says it too. Silent mode turns off sound and vibration, never the screen.

## Motion

Motion explains a change or shows that something is alive. It never delays a key: a press during an animation ends it. Nothing moves on a screen that is waiting for the person, except at home.

## Words

The voice is in [Brand](brand.md#voice). On the device, also:

- **An action is a verb:** "Read", "Save", "Send". A place is a noun: "Files", "Settings".
- **Capital only on the first word.**
- **Short in both languages.** Portuguese is usually longer, so write it first and see if it fits.
- **The same word for the same thing.** We "read", "save", "send" and "delete". We do not also "scan", "store", "transmit" or "erase" in the interface.

## Not decided yet

The lock screen, the status bar, themes and how the dolphin lives at home are open. Each is decided in the change that builds it, and then written here.
