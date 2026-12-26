# Types for scripts

An editor with these types completes and checks scripts for a Flipper Zero with Oxiflipper, in TypeScript and in JavaScript. The device runs both as they are: nothing is built, and nothing of this package goes on the card.

`oxi script new "Hello"` begins a script in a folder that has all of it. For scripts that you have already, a copy of this folder is enough. Beside them, put a `tsconfig.json` that leads to it:

```json
{ "extends": "./oxiflipper/tsconfig.json", "include": ["*.ts"] }
```

```ts
import * as storage from "oxiflipper/storage";

if (await storage.fileExists("/ext/hello.txt")) print("It is there");
```

[`examples`](examples) has a script for each module, to copy and change.

## Two forms of the modules

| Name | What takes time |
| --- | --- |
| `oxiflipper/storage` | gives a promise, and the rest of the script goes on |
| `storage`, `@next-flip/fz-sdk-mntm/storage`, `@flipperdevices/fz-sdk/storage` | the script stands still until it is done, as in Momentum |

The functions and what they give are the same in both. For scripts in JavaScript that were written for Momentum, extend `old-scripts.json` instead: it checks the names, and asks for no types.

## What the editor marks, and what it cannot

The package has a standard library of its own, so a name that the device lacks, such as `Proxy` or `Intl`, is an error in the editor. An error about a missing `ClassDecoratorContext` or `Disposable` is about a decorator or `using`. What is grammar and not a name cannot be marked: the device also refuses numbers like `1n`, `accessor`, and the flag `v` and `\p{...}` in a regular expression.

A text that has a byte above 127 written as `\xb0` or `chr(0xb0)` is one of raw bytes, and a letter such as `ã` that is joined to it becomes two. Write the letter itself, `°`, or `\u00b0`.

What comes from a file or another script is `unknown`, because nobody checked it. Look at it before you use it, as [`settings.ts`](examples/settings.ts) does.

## Working on it

```sh
npm ci
npm test
```

- `modules` has the new form, and `old` only what is not the same there. A name that the device lacks must not lead to a file: what several modules share is in `shared`, which nobody can import.
- [`test/names.ts`](test/names.ts) says what each module gives and which calls take time. A module that changes there changes in the firmware too.
- `library` follows the declarations that come with TypeScript, which are under the Apache License 2.0 ([NOTICE](library/NOTICE)). The rest is GPL 3.0, as the firmware.
