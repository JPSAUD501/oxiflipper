# Who judges the script engine

[`crates/script`](../../crates/script) runs JavaScript and TypeScript. Four programs that others wrote say if it does it
right: Node, QuickJS, the TypeScript compiler, and test262, the tests of the standard. mJS judges the scripts of Momentum,
and has a page of its own: [`tools/mjs`](../mjs/README.md).

[`fetch.sh`](fetch.sh) puts them into `target/judges`, each at one version, and nothing of them is committed. What they
answered is in [`crates/golden/recorded/script`](../../crates/golden/recorded/script), so `cargo test` needs none of this.

| Who | Version | License |
| --- | --- | --- |
| Node | 24.24.0 | MIT |
| QuickJS | 2026-06-04 | MIT |
| TypeScript | 5.8.3 | Apache-2.0 |
| test262 | `3bdf15a6` | BSD-3-Clause |

## Use it

On Linux, on x86:

```sh
tools/script-judges/fetch.sh                                    # once: 500 MB
alias judges='cargo run --release -p oxiflipper-script --example judges'
judges ask FILE                 # the same script on Node, on QuickJS or TypeScript, and on our engine
judges record                   # records every answer again; `judges record values` only that file
judges failing                  # writes the list of our scripts that do not work yet
judges test262                  # test262 against its lists: half a minute
judges test262 record           # writes those lists again
judges test262 why language/statements/for    # what fails in a folder, and why
judges test262 theirs language/statements/for # with the harness of test262, and not with ours
```

## Our scripts

They are in [`crates/script/tests`](../../crates/script/tests):

- `modern`: short scripts, many in one file, each after a line `//-- its name`. Node and QuickJS answer them. Where the two
  differ, the standard decides, and a line under the script says what it wants: `//> as Node`, or the text. In
  `modern/ours.js` it says what we do on purpose.
- `types/table.ts`: the places where it is hard to say what is a type. The answer is what Node does with what TypeScript made
  of it. `types/ts-blank-space` has the files that ts-blank-space is tested with, under the Apache License 2.0. Our reader
  has to take them, and they are not run.
- `programs`: 31 programs as people write them today. Their modules `oxiflipper/...` are made up, and are scripts too, in
  `programs/modules`. Whoever gives our engine `import` gives it these too.

A script prints with `print` or `console.log`, which here do the same: every value as `String` gives it. An error that nobody
takes is the last line, as `= TypeError`.

[`failing.txt`](../../crates/script/tests/failing.txt) has the names of those that do not work yet. `cargo test` fails when
another one breaks, and also when one of them works, so that the list is always true. **It only gets shorter.**

## test262

Out are loose mode, `eval` and the other things that the engine leaves out on purpose. They are listed at the top of
[`test262.rs`](../../crates/script/examples/judges/test262.rs). 20,604 of the 23,987 tests of the language stay, and 13,285 of
the 24,008 tests of the library.

The files that fail are in [`tests/test262`](../../crates/script/tests/test262). A line that ends with a star is a folder
where every test fails.

- `language.txt` and `built-ins.txt` only get shorter.
- `taken.txt` has the files that make no sense and are taken all the same. An engine that does not know classes refuses every
  wrong class, so this list grows with the grammar before it gets shorter.

The harness of test262 needs `Math`, `JSON` and other parts of the library before the first test runs. So there is a small
one of ours, in what the engine has had from the start and in `Object`, in `tests/test262/harness`. A test gets only the pieces that it
uses, and `assert.sameValue(` becomes `assert_sameValue(` before it runs. Its other files are taken as test262 has them. The
moment theirs runs on our engine, ours can go.

## How long a step takes

[`tools/script-count`](../script-count/src/main.rs) counts the instructions of a script or a session on a model of the chip:
the longest `read(1)` and `run(1)`, and all of it. The scripts in
[`hostile.js`](../../crates/script/tests/scripts/hostile.js) are written to make a step long. None may come to 100,000.
