// SPDX-License-Identifier: GPL-3.0-only
// Takes the first card that has a type, and leaves the loop.
import { nfc } from "oxiflipper/nfc";

for await (const card of nfc.cards()) {
  if (!card.type) continue;
  console.log(card.type, card.pages?.at(-1), card.pages?.[9]?.length ?? "no page");
  break;
}
