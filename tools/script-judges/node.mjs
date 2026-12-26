// SPDX-License-Identifier: GPL-3.0-only
// `node --import ./node.mjs FILE` runs a script of ours, in JavaScript or in TypeScript. An error that nobody takes is
// written as the last line, `= TypeError`, as our tests do.

import "./prelude.js";
import { createRequire, isBuiltin, registerHooks } from "node:module";

const { transpile } = createRequire(import.meta.url)("./transpile.cjs");

process.on("uncaughtException", error => {
  process.stdout.write(`= ${error?.name ?? error}\n`);
  process.stderr.write(`${error?.stack}\n`);
  process.exit(0);
});

registerHooks({
  /** A module without a path is one of the made-up ones in the folder that `MODULES` names. */
  resolve(name, context, next) {
    const isKnown = /^(\.|\/|file:|node:)/.test(name) || isBuiltin(name);
    return next(isKnown || !process.env.MODULES ? name : `file://${process.env.MODULES}/${name}.js`, context);
  },
  /** Node reads TypeScript in a way of its own. The judge is the compiler. */
  load(url, context, next) {
    if (!url.endsWith(".ts")) return next(url, context);
    const { js, error } = transpile(new URL(url).pathname);
    if (error !== undefined) throw new SyntaxError(error);
    return { format: "module", source: js, shortCircuit: true };
  },
});
