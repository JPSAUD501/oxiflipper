import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { fileURLToPath } from "node:url";
import ts from "typescript";
import { list, modules } from "./names.js";
import { root } from "./package.js";

/** What the types say, on one page, for whoever writes a script without an editor. */
export const pageFile = join(root, "MODULES.md");

function parse(file: string): ts.SourceFile {
  return ts.createSourceFile(file, readFileSync(join(root, file), "utf8"), ts.ScriptTarget.ESNext, true);
}

/** The words of a comment, without its marks. */
const words = (comment: string): string =>
  comment
    .replace(/^\/\*\*?|\*\/$/g, "")
    .replace(/^ \* ?/gm, "")
    .trim();

/** `unique symbol` and `[mark]: true` tell apart types that look the same. No script has them. */
const isMark = (line: string): boolean => /: unique symbol;$|^\s*readonly \[\w+\]: /.test(line);

const isTold = (statement: ts.Statement): boolean =>
  !ts.isImportDeclaration(statement) && !ts.isExportDeclaration(statement) && !isMark(statement.getText());

/** A declaration with the comment right above it, as the file has it. */
function declaration(statement: ts.Statement): string {
  const { text } = statement.getSourceFile();
  const comment = (ts.getLeadingCommentRanges(text, statement.pos) ?? []).at(-1);
  const isOwn = comment !== undefined && !text.slice(comment.end, statement.getStart()).includes("\n\n");
  return text
    .slice(isOwn ? comment.pos : statement.getStart(), statement.end)
    .replace(/^(?:export )?(?:declare )?(?=(?:function|const|let|var|interface|type) )/gm, "")
    .split("\n")
    .filter((line) => !isMark(line))
    .join("\n")
    .replace(/ \{\n\}$/, " {}");
}

const code = (statements: readonly ts.Statement[]): string =>
  `\`\`\`ts\n${statements.map(declaration).join("\n\n")}\n\`\`\``;

const link = (text: string, heading: string): string => `[${text}](#${heading.replaceAll("/", "")})`;

/** What a file says about itself, in its first comment. */
function about(source: ts.SourceFile): string {
  const [first] = ts.getLeadingCommentRanges(source.text, 0) ?? [];
  return first === undefined ? "" : words(source.text.slice(first.pos, first.end));
}

/** Where the types are that a module takes from others. */
function uses(source: ts.SourceFile): string {
  const names = source.statements.filter(ts.isImportDeclaration).flatMap(({ importClause, moduleSpecifier }) => {
    if (!ts.isStringLiteral(moduleSpecifier)) return [];
    const file = basename(moduleSpecifier.text, ".js");
    const heading = `gui/${file}` in modules ? `gui/${file}` : file;
    const bindings = importClause?.namedBindings;
    if (bindings === undefined || !ts.isNamedImports(bindings)) return [];
    return bindings.elements.map(({ name }) => link(`\`${name.text}\``, heading));
  });
  return names.length === 0 ? "" : `Told in another place: ${names.join(", ")}.`;
}

function waits(name: string): string {
  const names = list(modules[name]?.exports.waits);
  return names.length === 0 ? "" : `With \`require\` the script stands still in ${names.map((each) => `\`${each}\``).join(", ")}.`;
}

function section(name: string): string {
  const source = parse(`modules/${name}.d.ts`);
  const parts = [`## ${name}`, about(source), uses(source), code(source.statements.filter(isTold)), waits(name)];
  return parts.filter((part) => part !== "").join("\n\n");
}

/** A type that several modules share. */
function shared(file: string): string {
  const source = parse(`shared/${file}`);
  const names = source.statements
    .filter(ts.isTypeAliasDeclaration)
    .flatMap(({ type }) => (ts.isUnionTypeNode(type) ? type.types.filter(ts.isLiteralTypeNode) : []))
    .map((name) => `\`${name.getText()}\``);
  // Hundreds of names are read as a text, and not one under the other.
  const body = names.length > 0 ? `${about(source)}\n\n${names.join(", ")}` : code(source.statements);
  return `## ${basename(file, ".d.ts")}\n\n${body}`;
}

export function page(): string {
  const names = Object.keys(modules).sort();
  const everywhere = parse("device.d.ts").statements.filter(
    // Only the way from the name of an old module to its file.
    (each) => !(ts.isTypeAliasDeclaration(each) && each.name.text.startsWith("Old")),
  );
  const contents = names.map((name) => {
    const [sentence] = about(parse(`modules/${name}.d.ts`)).split(/(?<=\.)\s/);
    return `- ${link(name, name)}: ${sentence}`;
  });
  return `${[
    "# The modules of a script",
    "What a script can use on a Flipper Zero with Oxiflipper beside JavaScript itself. This page is made from the types with `npm run page`: change them, and not the page.",
    '`import * as storage from "oxiflipper/storage"` gives a module as it is told here, where what takes time gives a promise. With `require("storage")`, as in Momentum, the script stands still until it is done, and the call gives the value itself. The firmware does not run the first form yet: until its engine has `import` and `await`, a script uses `require`.',
    contents.join("\n"),
    "## Without a module",
    code(everywhere),
    ...names.map(section),
    ...readdirSync(join(root, "shared")).sort().map(shared),
  ].join("\n\n")}\n`;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) writeFileSync(pageFile, page());
