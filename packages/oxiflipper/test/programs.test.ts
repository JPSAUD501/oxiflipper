import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync, readdirSync } from "node:fs";
import { basename, join, relative } from "node:path";
import { test } from "node:test";
import ts from "typescript";
import { modules } from "./names.js";
import { problems, program, repository, root } from "./package.js";

const folder = (path: string, ending: string): string[] =>
  readdirSync(path)
    .filter((file) => file.endsWith(ending))
    .map((file) => join(path, file));

const examples = folder(join(root, "examples"), ".ts");
const wrong = folder(join(root, "test/wrong"), ".ts");

test("the examples have no error, and use each module", () => {
  assert.deepEqual(problems(program("tsconfig.json", examples)), []);
  const imported = examples.flatMap((file) =>
    ts.preProcessFile(readFileSync(file, "utf8")).importedFiles.map(({ fileName }) => fileName),
  );
  const expected = Object.keys(modules).map((name) => `oxiflipper/${name}`);
  assert.deepEqual([...new Set(imported)].sort(), expected.sort());
});

test("the script that `oxi script new` begins with has no error", () => {
  const template = join(repository, "tools/oxi/src/script/template.ts");
  assert.deepEqual(problems(program("tsconfig.json", [template])), []);
});

test("each mistake is an error at its line, and nothing else is", () => {
  const found = problems(program("tsconfig.json", wrong));
  for (const file of wrong) {
    const expected = readFileSync(file, "utf8")
      .split("\n")
      .flatMap((text, index) => {
        const [, codes] = / \/\/ error ([\d ]+)$/.exec(text) ?? [];
        return codes === undefined ? [] : [`line ${index + 1}: ${codes}`];
      });
    const lines = new Map<number, number[]>();
    for (const { line, code } of found.filter((each) => each.file === relative(root, file))) {
      lines.set(line, [...(lines.get(line) ?? []), code]);
    }
    const errors = [...lines].map(([line, codes]) => `line ${line}: ${codes.sort().join(" ")}`);
    assert.deepEqual(errors.sort(), expected.sort(), basename(file));
  }
  assert.deepEqual(found.filter(({ file }) => !file.startsWith("test/wrong/")), []);
});

/** What cannot be known in the examples of Momentum. A script in TypeScript would say it. */
const unknown: Record<string, string[]> = {
  // The elements of a drawing are in a list first, where the word "string" is only some text for the editor.
  "gui.js": ["line 61: 2345", "line 221: 2345"],
  // What `load` gives can be anything.
  "interactive.js": ["line 85: 2345"],
  "load.js": ["line 2: 2339"],
};

test("scripts that were written for Momentum have no other error", () => {
  const scripts = join(repository, "crates/script/tests/scripts");
  const files = [...folder(join(scripts, "momentum"), ".js"), ...folder(join(scripts, "modules"), ".js")];
  const found = problems(program("old-scripts.json", files));
  for (const file of files) {
    const errors = found.filter((each) => join(root, each.file) === file);
    const expected = unknown[basename(file)] ?? [];
    assert.deepEqual(errors.map(({ line, code }) => `line ${line}: ${code}`), expected, basename(file));
  }
  assert.deepEqual(found.filter(({ file }) => !files.includes(join(root, file))), []);
});

test("the compiler that editors use now says the same", () => {
  const compiler = join(root, "node_modules/typescript-7/bin/tsc");
  const run = (config: string): string => {
    try {
      return execFileSync(process.execPath, [compiler, "--project", join(root, config), "--pretty", "false"], {
        encoding: "utf8",
      });
    } catch (error) {
      if (error instanceof Error && "stdout" in error && typeof error.stdout === "string") return error.stdout;
      throw error;
    }
  };
  assert.equal(run("examples"), "");
  // Its numbers for an error are not always the same, so the places are compared.
  const places = [...run("test/wrong").matchAll(/(\w+\.ts)\((\d+),\d+\): error/g)].map(([, file, line]) => `${file} ${line}`);
  const expected = problems(program("tsconfig.json", wrong)).map(({ file, line }) => `${basename(file)} ${line}`);
  assert.deepEqual([...new Set(places)].sort(), [...new Set(expected)].sort());
});
