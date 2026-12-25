// SPDX-License-Identifier: GPL-3.0-only
// Counts the words of a text, with accents.
const text = `A chave abre a porta. A porta não abre a chave; a chave, sim, é que abre!`;
const counts = new Map();
for (const [word] of text.toLowerCase().matchAll(/[a-zà-ú]+/g)) counts.set(word, (counts.get(word) ?? 0) + 1);
const top = [...counts].sort(([a, x], [b, y]) => y - x || a.localeCompare(b)).slice(0, 4);
for (const [word, count] of top) console.log(`${word}: ${"*".repeat(count)}`);
console.log(counts.size, "words", text.replace(/\b(\w)(\w*)/g, (_, first, rest) => first.toUpperCase() + rest).slice(0, 21));
