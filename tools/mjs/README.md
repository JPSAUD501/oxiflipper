# mJS, to compare with

The engine that runs scripts on Momentum, built for a computer as a program of its own. It judges our
[`crates/script`](../../crates/script): the same script has to do the same on both.

**mJS is GPL 2 only, and Oxiflipper is GPL 3, so none of it can come here.** Whoever works on our engine does not open
`lib/mjs/*.c`: they run a script, and look at what it does. [`main.c`](main.c) and [`world.c`](world.c) need the headers that
mJS has for other programs, `*_public.h`, and nothing else. What they build stays in `target`, and is never linked with our
code.

The answers that our tests need are recorded in [`crates/golden/recorded/script`](../../crates/golden/recorded/script). So
`cargo test` needs none of this.

## Use it

On Linux with gcc:

```sh
tools/oracle/fetch.sh    # once: Momentum at its pinned commit, in target/oracle
make -C tools/mjs -j8    # builds target/mjs/mjs
target/mjs/mjs FILE      # runs one script
target/mjs/mjs session FILE    # runs a session, from crates/script/tests/scripts
```

And to compare:

```sh
cargo run -p oxiflipper-script --example mjs run FILE               # the same script on our engine
cargo run -p oxiflipper-script --example mjs record                 # records every answer again
cargo run -p oxiflipper-script --example mjs compare FILE           # every script of a file with `//--` lines, on both
cargo run -p oxiflipper-script --example mjs generated FIRST COUNT  # makes scripts up, and shows where the two differ
```

A script has `print`, `show`, `delay`, `load`, `require`, `parseInt` and `console`. `delay` does not wait, and `require`
finds no module. `show` is ours: it shows a value whole, with every byte of a text and everything in an object.

The scripts are in [`tests/scripts`](../../crates/script/tests/scripts). A line that starts with `//--` starts the next one
in the same file. Those in `momentum` and `modules` are examples of Momentum, GPL-3.0. After a change, record them again.
`template.js` and `template.min.js` are the template of its SDK, `create-fz-app`, after TypeScript 5.6.3 and esbuild 0.24.0
with the options of its `sdk.js`.

## Sessions

A session runs one of Momentum's examples in a made-up Flipper: [`world.c`](world.c) here, and
[`world.rs`](../../crates/script/tests/shell/world.rs) for our engine. Its modules do nothing. They write down each call with
the time, and answer from a list, so the record says what the script showed, called and printed. The event loop, the files,
`math.floor` and the view that is on the display work for real, because the scripts count on them. All 23 examples have at
least one session. What a real module does is not proven here.

They are in [`tests/sessions`](../../crates/script/tests/sessions), with a thing in each line:

| Line | |
| --- | --- |
| `script modules/gui.js` | The script, from `tests/scripts`. A second one is a file beside it on the card. |
| `file /ext/a.txt "text"` | A file that is on the card before it starts. |
| `answer serial.readBytes 1000 buffer(01ff)` | What a function gives, and how many milliseconds it takes. The first call gets the first line of that function, and so on. The last one stays. Without one it gives `undefined` at once. |
| `event 100 dialog0.input "center"` | What somebody does, and when. The first dialog of a script is `dialog0`. |
| `stop 5000` | When the person stops it. |

| `#> 1500 > PC0 is at 3299.5 mV` | A line of ours that mJS has in another way, on purpose, in the order of the record. |

A value is written as in JSON, or as `undefined` or `buffer(00ff)`. The record shows the fields of an object in the order of
their names.

## Where the two differ

On purpose, and each time with a script that shows it. Most of them are there because ours does what the standard of
JavaScript says. What a script that runs to its end on Momentum can notice of that is in
[`noticed.js`](../../crates/script/tests/modern/noticed.js): numbers print as they are, a text has letters and not bytes, and
values turn into one another. The rest is in [`differences.js`](../../crates/script/tests/scripts/differences.js), or with
what we do under a script of another file.

Some things stop the whole device there, and are an error or just work here. They are seen on a computer, and not on a
device: `Uint8Array(-1)`, a `return` outside of a function in a file that is loaded, and `toString(2)` of a number with 30
digits or more in base 2.

Ours has limits of its own: 63 KB of code in one file, 255 arguments written in a call, 64 files at a time, and 256 KB
of memory. No script in use comes near the others: 1024 digits in a number of the file, and as many brackets and statements
inside one another as the reader has memory for. A script that goes past one ends with an error.

## What it is not

It has 32 bits, unsigned `char`, the `printf` of Momentum and the `itoa` of newlib, but it is x86. A number that does not fit
the whole one that C turns it into comes out in another way than on ARM.
