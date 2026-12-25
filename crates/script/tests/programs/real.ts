// SPDX-License-Identifier: GPL-3.0-only
// Keeps the cards that are read, tells the new ones, and writes a table on the card.
import { nfc, type Card } from "oxiflipper/nfc";
import { files } from "oxiflipper/files";
import { show, list, notify } from "oxiflipper/ui";
import { hex, pad } from "./lib/text.ts";

interface Entry { uid: string; name: string; seen: number; first: Date }
enum Sort { Newest, Name, Often }

const PATH = "/ext/apps_data/cards/log.json";

class Book {
  #entries = new Map<string, Entry>();
  constructor(private readonly path: string, public sort: Sort = Sort.Newest) {}

  get size(): number { return this.#entries.size; }

  async load(): Promise<void> {
    try {
      const saved = JSON.parse(await files.readText(this.path)) as Entry[];
      for (const { first, ...entry } of saved) this.#entries.set(entry.uid, { ...entry, first: new Date(first) });
    } catch (error) {
      if ((error as { code?: string }).code !== "missing") throw error;
    }
  }
  async add(card: Card): Promise<boolean> {
    const uid = hex(card.uid);
    const known = this.#entries.get(uid);
    if (known) known.seen++;
    else this.#entries.set(uid, { uid, name: `${card.type ?? "Card"} ${this.size + 1}`, seen: 1, first: new Date() });
    await files.writeText(this.path, JSON.stringify([...this.#entries.values()]));
    return !known;
  }
  *rows(): Generator<string> {
    const order: Record<Sort, (a: Entry, b: Entry) => number> = {
      [Sort.Newest]: (a, b) => b.first.getTime() - a.first.getTime(),
      [Sort.Name]: (a, b) => a.name.localeCompare(b.name),
      [Sort.Often]: (a, b) => b.seen - a.seen,
    };
    for (const { name, seen, uid } of [...this.#entries.values()].sort(order[this.sort])) {
      yield `${pad(name, 12)} ${seen}x ${uid.replace(/(..)(?=.)/g, "$1:")}`;
    }
  }
}

const book = new Book(PATH);
await book.load();
let running = true;
while (running) {
  const card = await nfc.read({ timeout: 10_000 }).catch(() => undefined);
  if (card) {
    const isNew = await book.add(card);
    notify(isNew ? "success" : "blink");
  }
  const picked = await list(`Cards (${book.size})`, [...book.rows(), "Sort", "Leave"]);
  switch (picked?.text) {
    case "Sort": book.sort = (book.sort + 1) % 3; break;
    case "Leave": case undefined: running = false; break;
    default: await show(picked!.text);
  }
}
console.log("done", { cards: book.size });
