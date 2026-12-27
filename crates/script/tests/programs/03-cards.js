// SPDX-License-Identifier: GPL-3.0-only
// Reads cards until there are none.
import { nfc } from "oxiflipper/nfc";
import { hex } from "./lib/text.ts";

const seen = new Set();
try {
  for (;;) {
    const { uid, type = "unknown" } = await nfc.read({ timeout: 100 });
    const id = hex(uid);
    console.log(seen.has(id) ? "again" : "new", id, type);
    seen.add(id);
  }
} catch ({ code, message }) {
  console.log(code, message);
} finally {
  console.log(seen.size, "cards");
}
