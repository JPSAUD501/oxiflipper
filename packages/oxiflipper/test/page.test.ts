import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { page, pageFile } from "./page.js";

test("the page of the modules is that of the types", () => {
  assert(readFileSync(pageFile, "utf8") === page(), "npm run page makes it again");
});
