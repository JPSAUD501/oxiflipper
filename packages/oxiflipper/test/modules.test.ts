import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import ts from "typescript";
import { list, modules, type Names } from "./names.js";
import { program, repository, root } from "./package.js";

const files = (folder: string): string[] =>
  readdirSync(join(root, folder), { recursive: true, encoding: "utf8" })
    .filter((file) => file.endsWith(".d.ts"))
    .map((file) => file.slice(0, -".d.ts".length))
    .sort();

const names = Object.keys(modules).sort();
const old = files("old");
const all = program("tsconfig.json", [
  ...files("modules").map((name) => join(root, "modules", `${name}.d.ts`)),
  ...old.map((name) => join(root, "old", `${name}.d.ts`)),
]);
const checker = all.getTypeChecker();

interface Form {
  /** The file of the module in this form. */
  file: string;
  waiting: "promise" | "value";
}

function forms(name: string): Form[] {
  const file = old.includes(name) ? `old/${name}.d.ts` : `modules/${name}.d.ts`;
  return [
    { file: `modules/${name}.d.ts`, waiting: "promise" },
    { file, waiting: "value" },
  ];
}

function moduleOf(file: string): { source: ts.SourceFile; symbol: ts.Symbol } {
  const source = all.getSourceFile(join(root, file));
  assert(source, file);
  const symbol = checker.getSymbolAtLocation(source);
  assert(symbol, file);
  return { source, symbol };
}

const resolve = (symbol: ts.Symbol): ts.Symbol =>
  symbol.flags & ts.SymbolFlags.Alias ? checker.getAliasedSymbol(symbol) : symbol;

/** What a script can use by a name: the values that the module gives, or the fields of one kind of object. */
function members(file: string, scope: string): Map<string, ts.Type> {
  const { source, symbol } = moduleOf(file);
  const exported = checker.getExportsOfModule(symbol);
  if (scope === "exports") {
    const values = exported.filter((each) => each.name !== "default" && resolve(each).flags & ts.SymbolFlags.Value);
    return new Map(values.map((each) => [each.name, checker.getTypeOfSymbolAtLocation(resolve(each), source)]));
  }
  const kind = exported.find((each) => each.name === scope);
  assert(kind, `${file} has no ${scope}`);
  const type = checker.getDeclaredTypeOfSymbol(resolve(kind));
  const parts = type.isUnion() ? type.types : [type];
  // A name that begins with "__@" is a symbol: the mark that only the types have.
  const fields = parts.flatMap((part) => checker.getPropertiesOfType(part)).filter((each) => !each.name.startsWith("__@"));
  return new Map(fields.map((field) => [field.name, checker.getTypeOfSymbolAtLocation(field, source)]));
}

const isPromise = (type: ts.Type): boolean => type.symbol?.name === "Promise";

test("every module of the ledger is in the package, and no other", () => {
  const ledger = readFileSync(join(repository, "docs/product/parity/scripts.jsonl"), "utf8");
  const ids = [...ledger.matchAll(/"id": "javascript\.types-([a-z0-9-]+)"/g)].map(([, id]) => id);
  // These lines are about types that are not a module.
  const others = ["event-callback", "event-contract", "event-subscription", "global", "partial", "raw-pointer"];
  const expected = ids.filter((id) => id !== undefined && ![...others, "repository-config"].includes(id));
  const known = names.map((name) => name.replaceAll(/[/_]/g, "-"));
  assert.deepEqual(known.sort(), expected.sort());
});

test("the folders, the settings and require have the same modules", () => {
  assert.deepEqual(files("modules"), names);
  const read = ts.readConfigFile(join(root, "tsconfig.json"), ts.sys.readFile);
  const paths: Record<string, string[]> = read.config.compilerOptions.paths;
  for (const name of names) {
    const expected = forms(name)[1]?.file;
    const own = paths[name] ?? paths["gui/*"]?.map((path) => path.replace("gui/*", name));
    const found = own?.map((path) => path.replace("./", "")).find((path) => existsSync(join(root, path)));
    assert.equal(found, expected, `the name "${name}" leads to another file`);
  }

  const device = all.getSourceFile(join(root, "device.d.ts"));
  assert(device);
  const required = new Map<string, string>();
  const visit = (node: ts.Node): void => {
    if (ts.isPropertySignature(node) && node.type !== undefined && ts.isImportTypeNode(node.type)) {
      const name = ts.isStringLiteral(node.name) ? node.name.text : node.name.getText(device);
      required.set(name, node.type.argument.getText(device).replace(/^"\.\/(.*)\.js"$/, "$1.d.ts"));
    }
    ts.forEachChild(node, visit);
  };
  visit(device);
  assert.deepEqual([...required.keys()].sort(), names);
  for (const name of names) assert.equal(required.get(name), forms(name)[1]?.file);
});

for (const [name, scopes] of Object.entries(modules)) {
  test(`${name} has the names of its table, and waits where the table says so`, () => {
    for (const { file, waiting } of forms(name)) {
      for (const [scope, table] of Object.entries<Names>(scopes)) {
        const found = members(file, scope);
        const expected = [...list(table.momentum), ...list(table.ours)];
        assert.deepEqual([...found.keys()].sort(), expected.sort(), `${file}, ${scope}`);

        for (const [member, type] of found) {
          const calls = type.getCallSignatures().map((call) => checker.getReturnTypeOfSignature(call));
          const promises = calls.length > 0 && calls.every(isPromise);
          const expects = waiting === "promise" && list(table.waits).includes(member);
          assert.equal(promises, expects, `${file}, ${member}`);
        }
      }
    }
  });
}

test("both forms of a call take and give the same", () => {
  // Momentum takes the modifiers of a key in any place.
  const different = ["badusb press"];
  // `File` is itself in two forms, which the test above looks at name by name.
  const twoForms = ["storage openFile"];
  for (const name of old) {
    const [ours, theirs] = [members(`modules/${name}.d.ts`, "exports"), members(`old/${name}.d.ts`, "exports")];
    for (const waits of list(modules[name]?.exports.waits)) {
      if ([...different, ...twoForms].includes(`${name} ${waits}`)) continue;
      const print = (type: ts.Type | undefined): string => (type === undefined ? "" : checker.typeToString(type));
      const unwrapped = print(ours.get(waits)).replace(/Promise<(.*)>$/, "$1");
      assert.equal(unwrapped, print(theirs.get(waits)), `${name}.${waits}`);
    }
  }
});

/** The words of a line of the ledger, and the type that has to take them. */
const words: [ledger: RegExp, module: string, type: string][] = [
  [/^badusb-key-/, "badusb", "KeyCode"],
  [/^storage-access-/, "storage", "AccessMode"],
  [/^storage-mode-/, "storage", "OpenMode"],
  [/^gui-(button-menu|button-panel)-input-/, "gui", "InputType"],
  [/^gui-widget-button-event-type$/, "gui", "InputType"],
  [/^gui-font-|-label-font$|^gui-widget-font$/, "gui", "Font"],
];

test("the words of the ledger are taken", () => {
  const ledger = readFileSync(join(repository, "docs/product/parity/scripts.jsonl"), "utf8");
  const lines: { id: string; values?: string[] }[] = ledger.trim().split("\n").map((line) => JSON.parse(line));
  for (const [pattern, module, name] of words) {
    const { symbol } = moduleOf(`modules/${module}.d.ts`);
    const alias = checker.getExportsOfModule(symbol).find((each) => each.name === name);
    assert(alias, name);
    const type = checker.getDeclaredTypeOfSymbol(resolve(alias));
    const taken = (type.isUnion() ? type.types : [type]).flatMap((each) => (each.isStringLiteral() ? [each.value] : []));
    const expected = lines
      .filter(({ id }) => pattern.test(id.replace("javascript.", "")))
      .flatMap(({ values }) => values ?? []);
    assert.notEqual(expected.length, 0, String(pattern));
    assert.deepEqual(expected.filter((word) => !taken.includes(word)), [], name);
  }
});

test("nothing in the package is any", () => {
  for (const source of all.getSourceFiles()) {
    const visit = (node: ts.Node): void => {
      assert.notEqual(node.kind, ts.SyntaxKind.AnyKeyword, `${source.fileName}: ${node.parent?.getText(source)}`);
      ts.forEachChild(node, visit);
    };
    visit(source);
  }
});
