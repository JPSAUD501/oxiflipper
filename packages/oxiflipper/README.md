# Types for scripts

An editor with these types completes and checks scripts for a Flipper Zero with Oxiflipper, in TypeScript and in JavaScript. The device runs both as they are: nothing is built, and nothing of this package goes on the card.

`oxi script new "Hello"` begins a script in a folder that has all of it. For scripts that you have already, a copy of this folder is enough. Beside them, put a `tsconfig.json` that leads to it:

```json
{ "extends": "./oxiflipper/tsconfig.json", "include": ["*.ts"] }
```

```js
const storage = require("storage");

if (storage.fileExists("/ext/hello.txt")) print("It is there");
```

[`MODULES.md`](MODULES.md) tells every module and function, for whoever has no such editor. [`examples`](examples) has a script for each module, to copy and change.

## Two forms of the modules

| Name | What takes time |
| --- | --- |
| `oxiflipper/storage` | gives a promise, and the rest of the script goes on |
| `storage`, `@next-flip/fz-sdk-mntm/storage`, `@flipperdevices/fz-sdk/storage` | the script stands still until it is done, as in Momentum |

The firmware does not run the first form yet: until its engine has `import` and `await`, a script uses `require`. The functions and what they give are the same in both. For scripts in JavaScript that were written for Momentum, extend `old-scripts.json` instead: it checks the names, and asks for no types.

## What a version number means

The first two numbers of the package are the version of the modules that it tells about, which is the one that a script reads in `jsSdkVersion`. They are those of Momentum's modules, 1.0, so a script asks both firmwares in the same way.

| What changed | What it means for a script |
| --- | --- |
| The first number: 1.4 to 2.0 | Something that was there is gone or does another thing. A script for 1 may not work on 2. |
| The second: 1.0 to 1.1 | Something is new, and all the rest is as before. A script for 1.0 works on 1.1, and one for 1.1 may miss something on 1.0. |
| The third: 1.0.0 to 1.0.1 | Only the types got better. Nothing changes on the device. |

So a script works where the first number is the same as its own, and the second is the same or larger:

```js
checkSdkCompatibility(1, 0); // when it does not fit, the person says whether to go on
if (isSdkCompatible(1, 1)) print("Here is what came with 1.1");
print(sdkCompatibilityStatus(2, 0)); // "firmwareTooOld"
```

What only some firmwares have is not in these numbers. It has a name of its own, and `doesSdkSupport(["gui-widget"])` says whether it is there. Ask before you use it, or call `checkSdkFeatures` at the start when nothing works without it.

## What the editor marks, and what it cannot

The package has a standard library of its own, so a name that the device lacks, such as `Proxy` or `Intl`, is an error in the editor. An error about a missing `ClassDecoratorContext` or `Disposable` is about a decorator or `using`. What is grammar and not a name cannot be marked: the device also refuses numbers like `1n`, `accessor`, and the flag `v` and `\p{...}` in a regular expression.

A text that has a byte above 127 written as `\xb0` or `chr(0xb0)` is one of raw bytes, and a letter such as `ã` that is joined to it becomes two. Write the letter itself, `°`, or `\u00b0`.

What comes from a file or another script is `unknown`, because nobody checked it. Look at it before you use it, as [`settings.ts`](examples/settings.ts) does.

## Working on it

```sh
npm ci
npm test
```

- `npm run page` makes `MODULES.md` again from the types, and `npm test` fails when it is not that of today.
- `modules` has the new form, and `old` only what is not the same there. A name that the device lacks must not lead to a file: what several modules share is in `shared`, which nobody can import.
- [`test/names.ts`](test/names.ts) says what each module gives and which calls take time. A module that changes there changes in the firmware too.
- `library` follows the declarations that come with TypeScript, which are under the Apache License 2.0 ([NOTICE](library/NOTICE)). The rest is GPL 3.0, as the firmware.
