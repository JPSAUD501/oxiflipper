// SPDX-License-Identifier: GPL-3.0-only
// Reads a table from the card and adds it up.
import { files } from "oxiflipper/files";

const [head, ...rows] = (await files.readText("/ext/notes.csv")).split("\n").filter(Boolean).map(line => line.split(";"));
const items = rows.map(row => Object.fromEntries(row.map((cell, i) => [head[i], cell])));
const total = items.reduce((sum, { amount }) => sum + Number(amount), 0);

for (const { name, amount } of items.sort((a, b) => b.amount - a.amount)) console.log(`${name.padEnd(6, ".")}${amount.padStart(3)}`);
console.log(`${items.length} things, ${total} in all`);
