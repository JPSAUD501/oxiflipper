// SPDX-License-Identifier: GPL-3.0-only
// Shows what is on a card, page by page.
import { nfc, type Card } from "oxiflipper/nfc";
import type { Entry } from "./lib/nothing-but-types.ts";
import { hex, pad } from "./lib/text.ts";

const pages = function* (card: Card, from = 0): Generator<[number, Uint8Array]> {
  for (const [index, page] of card.pages.entries()) {
    if (index < from) continue;
    yield [index, Uint8Array.from(page.match(/../g)!, (pair: string) => parseInt(pair, 16))];
  }
};
const printable = (bytes: Uint8Array): string => String.fromCharCode(...bytes).replace(/[^ -~]/g, ".");

const card = await nfc.read();
label: for (const [index, bytes] of pages(card)) {
  if (bytes.every(byte => byte === 0)) continue label;
  console.log(pad(`${index}`, 3), hex(bytes), printable(bytes), bytes.reduce((a, b) => a ^ b, 0));
}
let entries: Entry[] | undefined;
console.log(entries?.length ?? "none", card.uid.length);
