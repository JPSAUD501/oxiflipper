// SPDX-License-Identifier: GPL-3.0-only
// `node transpile.cjs FILE.ts...` writes what TypeScript makes of each file to FILE.ts.js, or what is wrong with it to
// FILE.ts.error.

const { readFileSync, writeFileSync } = require("node:fs");
const { join } = require("node:path");

let ts;

const transpile = path => {
  ts ??= require(join(__dirname, "../../target/judges/typescript/lib/typescript.js"));
  const compilerOptions = {
    target: ts.ScriptTarget.ESNext,
    // With `ESNext` it drops `import x = require()` and `export =` without a word.
    module: ts.ModuleKind.Preserve,
    isolatedModules: true,
    useDefineForClassFields: true,
  };
  const source = readFileSync(path, "utf8");
  const { outputText, diagnostics } = ts.transpileModule(source, { compilerOptions, fileName: path, reportDiagnostics: true });
  if (diagnostics.length === 0) return { js: outputText };
  const { file, start, messageText } = diagnostics[0];
  const line = file ? file.getLineAndCharacterOfPosition(start).line + 1 : 1;
  return { error: `line ${line}: ${ts.flattenDiagnosticMessageText(messageText, " ")}` };
};

module.exports = { transpile };

if (require.main === module) {
  for (const path of process.argv.slice(2)) {
    const { js, error } = transpile(path);
    writeFileSync(path + (error === undefined ? ".js" : ".error"), js ?? error);
  }
}
