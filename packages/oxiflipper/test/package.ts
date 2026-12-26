import { readFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import ts from "typescript";

export const root = join(dirname(fileURLToPath(import.meta.url)), "..");
export const repository = join(root, "../..");

function settings(config: string): ts.CompilerOptions {
  const read = ts.readConfigFile(join(root, config), (path) => readFileSync(path, "utf8"));
  const parsed = ts.parseJsonConfigFileContent(read.config, ts.sys, dirname(join(root, config)));
  const [first] = parsed.errors.filter((error) => error.code !== noInputs);
  if (first !== undefined) throw new Error(ts.flattenDiagnosticMessageText(first.messageText, "\n"));
  return parsed.options;
}

/** "No inputs were found in config file", which is right for settings that are only there to be extended. */
const noInputs = 18003;

/** Files under the settings of the package, or under those of old scripts. */
export function program(config: "tsconfig.json" | "old-scripts.json", files: readonly string[]): ts.Program {
  return ts.createProgram(files, { ...settings(config), skipLibCheck: false });
}

export interface Problem {
  file: string;
  line: number;
  code: number;
  message: string;
}

export function problems(of: ts.Program): Problem[] {
  return ts.getPreEmitDiagnostics(of).map(({ file, start, code, messageText }) => ({
    file: file === undefined ? "" : relative(root, file.fileName),
    line: file === undefined ? 0 : file.getLineAndCharacterOfPosition(start ?? 0).line + 1,
    code,
    message: ts.flattenDiagnosticMessageText(messageText, "\n"),
  }));
}
