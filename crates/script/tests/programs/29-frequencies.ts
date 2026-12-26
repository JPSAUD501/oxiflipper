// SPDX-License-Identifier: GPL-3.0-only
// Groups what was heard, and shows a line for each.
interface Heard { frequency: number; level: number; name?: string }
const heard: Heard[] = [
  { frequency: 433.92e6, level: -61.5, name: "Gate" },
  { frequency: 868_350_000, level: -80 },
  { frequency: 433.92e6, level: -55.25 },
  { frequency: 315e6, level: -90.125, name: "Car" },
];
const byFrequency = Map.groupBy(heard, ({ frequency }) => frequency);
const strongest = (all: Heard[]) => all.toSorted((a, b) => b.level - a.level)[0]!;
const lines = byFrequency.entries().map(([frequency, all]) => {
  const { level, name = all.find(one => one.name)?.name ?? "?" } = strongest(all);
  return `${(frequency / 1e6).toFixed(2)} MHz ${"#".repeat(Math.max(0, Math.round((level + 100) / 10)))} ${name} (${all.length})`;
});
console.log([...lines].sort().join("\n"));
