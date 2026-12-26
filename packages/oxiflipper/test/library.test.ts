import assert from "node:assert/strict";
import { dirname, join } from "node:path";
import { test } from "node:test";
import ts from "typescript";
import { problems, program, root } from "./package.js";

/** What the standard of TypeScript 5.8 has and the device has not: whole names, or `Name.member`. */
const missing = new Set(
  [
    "Proxy Reflect Intl WeakRef FinalizationRegistry SharedArrayBuffer Atomics eval escape unescape",
    "BigInt BigInt64Array BigUint64Array DataView.getBigInt64 DataView.getBigUint64 DataView.setBigInt64",
    "DataView.setBigUint64",
    // One value of 16 bits, decorators, and the end of a block that calls something: none is in ES2023.
    "Float16Array DataView.getFloat16 DataView.setFloat16 Math.f16round SuppressedError DisposableStack",
    "AsyncDisposableStack Iterator",
    // Large tables of letters.
    "String.normalize",
    // Of old browsers.
    "String.anchor String.big String.blink String.bold String.fixed String.fontcolor String.fontsize String.italics",
    "String.link String.small String.strike String.sub String.sup",
    "RegExpConstructor.$1 RegExpConstructor.$2 RegExpConstructor.$3 RegExpConstructor.$4 RegExpConstructor.$5",
    "RegExpConstructor.$6 RegExpConstructor.$7 RegExpConstructor.$8 RegExpConstructor.$9 RegExpConstructor.$&",
    "RegExpConstructor.$_ RegExpConstructor.$` RegExpConstructor.$' RegExpConstructor.$+ RegExpConstructor.input",
    "RegExpConstructor.lastMatch RegExpConstructor.lastParen RegExpConstructor.leftContext",
    "RegExpConstructor.rightContext RegExp.compile",
    "Function.arguments Function.caller",
    // Few scripts need these.
    "PromiseConstructor.try ArrayConstructor.fromAsync SymbolConstructor.keyFor RegExp.unicodeSets",
    "ArrayBuffer.maxByteLength ArrayBuffer.resizable ArrayBuffer.resize ArrayBuffer.detached ArrayBuffer.transfer",
    "ArrayBuffer.transferToFixedLength",
    "SymbolConstructor.match SymbolConstructor.matchAll SymbolConstructor.replace SymbolConstructor.search",
    "SymbolConstructor.species SymbolConstructor.split SymbolConstructor.isConcatSpreadable",
    "SymbolConstructor.unscopables SymbolConstructor.dispose SymbolConstructor.asyncDispose",
    "SymbolConstructor.metadata",
  ].flatMap((line) => line.split(" ")),
);

/** The names that scripts get from outside the standard of the language, and the device itself. */
const outside = /library\/outside\.d\.ts$|device\.d\.ts$/;

type Members = Map<string, Set<string>>;

const esnext = join(dirname(ts.getDefaultLibFilePath({})), "lib.esnext.d.ts");
const standard = ts.createProgram([esnext], {
  target: ts.ScriptTarget.ESNext,
  lib: ["lib.esnext.d.ts"],
  types: [],
});
const entry = join(root, "types/oxiflipper/index.d.ts");
const ours = program("tsconfig.json", [entry]);

/** `@@iterator` for `__@iterator@123`: the number is another one in each program. */
const symbolName = (name: string): string => name.replace(/^__@(\w+)@\d+$/, "@@$1");

function members(of: ts.Program): Members {
  const checker = of.getTypeChecker();
  const from = of.getSourceFiles().find((file) => !outside.test(file.fileName));
  assert(from);
  const values: Members = new Map();
  for (const symbol of checker.getSymbolsInScope(from, ts.SymbolFlags.Value)) {
    const place = symbol.declarations?.[0]?.getSourceFile().fileName;
    if (place === undefined || outside.test(place)) continue;
    const type = checker.getTypeOfSymbolAtLocation(symbol, from);
    const collect = (name: string, each: ts.Type): void => {
      const names = checker.getPropertiesOfType(each).map((property) => symbolName(property.name));
      values.set(name, new Set([...(values.get(name) ?? []), ...names]));
    };
    values.set(symbol.name, new Set());
    if (type.flags & ts.TypeFlags.Object) collect(symbol.name, type);
    // What the objects have that this name makes.
    if (!checker.getPropertiesOfType(type).some((each) => each.name === "prototype")) continue;
    values.delete(symbol.name);
    collect(`${symbol.name}Constructor`, type);
    const instance = checker.resolveName(symbol.name, from, ts.SymbolFlags.Interface, false);
    assert(instance, symbol.name);
    collect(symbol.name, checker.getDeclaredTypeOfSymbol(instance));
  }
  return values;
}

/** Each name of `first` that `second` does not have. A name that is missing whole is not told again for its members. */
function without(first: Members, second: Members): string[] {
  return [...first].flatMap(([name, names]) => {
    const others = second.get(name);
    if (others === undefined) return name.endsWith("Constructor") ? [] : [name];
    return [...names].filter((each) => !others.has(each)).map((each) => `${name}.${each}`);
  });
}

test("the library is that of TypeScript without what the device lacks", () => {
  const [theirs, mine] = [members(standard), members(ours)];
  // What a type has under a symbol that is missing is missing with it.
  const absent = without(theirs, mine).filter((name) => {
    const [, symbol] = /@@(\w+)$/.exec(name) ?? [];
    return symbol === undefined || !missing.has(`SymbolConstructor.${symbol}`);
  });
  assert.deepEqual(absent.filter((name) => !missing.has(name)).sort(), [], "not in the package");
  assert.deepEqual([...missing].filter((name) => !absent.includes(name)).sort(), [], "said to be missing, and is not");
  assert.deepEqual(without(mine, theirs), [], "not in the standard");
});

test("the library itself has no error", () => {
  assert.deepEqual(problems(ours), []);
});
