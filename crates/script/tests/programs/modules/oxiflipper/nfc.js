// SPDX-License-Identifier: GPL-3.0-only
// A made-up reader of cards: it sees three, and the second time that it sees the first one is the last.

const cards = [
  { uid: [0x04, 0xa3, 0x2f, 0x9b], type: "NTAG213", pages: ["04a32f9b", "00000000", "e1101200"] },
  { uid: [0xde, 0xad, 0xbe, 0xef], pages: [] },
  { uid: [0x04, 0xa3, 0x2f, 0x9b], type: "NTAG213", pages: ["04a32f9b", "00000000", "e1101200"] },
];
let seen = 0;

export const nfc = {
  read({ timeout = 5000 } = {}) {
    return new Promise((resolve, reject) => {
      const card = cards[seen++];
      if (card) setTimeout(resolve, 5, { ...card, uid: Uint8Array.from(card.uid) });
      else setTimeout(() => reject(Object.assign(new Error(`no card in ${timeout} ms`), { code: "timeout" })), 5);
    });
  },
  async *cards() {
    try {
      while (seen < cards.length) yield await nfc.read();
    } finally {
      print("(the reader is off)");
    }
  },
};
