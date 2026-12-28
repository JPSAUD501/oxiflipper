# Films

A picture shows how a screen looks, and a film shows how it moves and how fast it answers. Each `.film` here is a script. It goes through the same shell and the same works as on the device, with a card, a radio and pins that are made up.

```sh
cargo film gate films                  # in landscape and in portrait, in English
cargo film all films --in pt-BR        # every one of them
cargo film gate films --smear          # with a display as slow as we think ours is
cargo film gate films --from 0.6 --to 1.2
cargo film gate films --held left      # and landscape or portrait
```

`--set NAME=VALUE` changes a setting before the film, by its name in the file of the settings.

It writes two kinds of picture. `gate.landscape.en.png` is the film, at true speed, for a browser or a phone. A program that knows no moving PNG shows its first picture. `gate.landscape.en.strip.1.png` has the single pictures beside each other, each with its time and with the keys that are down. The film has no picture shorter than 20 ms, because a browser slows down for those, and the strip has them all. Films are not committed, and the scripts are.

It also says how long the longest wait of a key for a new picture was, which keys had none, and where the same picture was drawn again. While something moves by itself, any new picture counts as an answer. The times are of the loop of the firmware, and leave out what the chip needs to draw and to send a picture, which only a device can tell.

`--smear` makes each point go to its new value little by little, with one number for how long, in milliseconds. The number that it comes with is Assumed.

## A script

One thing on each line, in order. What comes after `#` is for the reader.

| Line | What happens |
| --- | --- |
| `press ok down x3` | The keys, one after the other, each for 80 ms with 120 ms after it |
| `hold ok 1200` | A key for so many milliseconds |
| `down ok`, `up ok` | The two halves of a press, for keys at the same time |
| `wait 600` | Nothing, for so many milliseconds |
| `screen subghz.ready` | The film fails if another screen is on, so that a script cannot get lost |
| `film` | The film begins here, and what came before was the way to it |
| `portrait: press down` | Only when it is held like this. `landscape:` is also for who holds it in the left hand |
| `open home.more`, `open /ext/subghz/Gate.sub` | A screen by its name, or a file, as a computer does it. So the frame of a program is around it for two seconds |
| `set lock.passcode ...` | A setting, by its name in the file of the settings |
| `start`, `welcome` | It was off and starts, or it starts for the first time |
| `app tetris` | All of the film is about this app of the store |
| `remote NEC 4 8` | A remote sends this protocol, address and command |
| `gate 5A7C31` | The remote of a gate sends this |
| `badge EM4100 0A5C3F0122`, `badge blank`, `badge away` | A badge of 125 kHz is on the back, by its kind and its data, or an empty one |
| `key 0123456789ABCDEF`, `key away` | A contact key is held to the pins, with these eight bytes |
| `reader` | It is held to the reader of a door |
| `cable in`, `card out`, `battery 9` | What it is told of those. A card can also be `bad` |
| `time 23:10` | The clock says this now. `time never` is a clock that nobody set |
| `package Oxiflipper 0.2.0` | A made-up update with this name is on the card. Once it is installed, the updater has the display for 12 s, and the device starts again |
| `comes alarm` | Something comes by itself: `alarm`, `battery-low` or `battery-empty` |
| `dolphin 12 3` | The dolphin has this level, and is so angry |

The folder `card` is what is on the card at the start.
