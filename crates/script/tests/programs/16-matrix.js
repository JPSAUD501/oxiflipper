// SPDX-License-Identifier: GPL-3.0-only
// Conway's life on a small field.
const glider = ["......", "..#...", "...#..", ".###..", "......", "......"];
let field = glider.map(row => [...row].map(cell => cell === "#"));

const step = field =>
  field.map((row, y) =>
    row.map((isAlive, x) => {
      let near = 0;
      for (const dy of [-1, 0, 1]) for (const dx of [-1, 0, 1]) if ((dy || dx) && field[y + dy]?.[x + dx]) near++;
      return near === 3 || (isAlive && near === 2);
    }),
  );

for (let turn = 0; turn < 4; turn++) field = step(field);
console.log(field.map(row => row.map(isAlive => (isAlive ? "#" : ".")).join("")).join("\n"));
