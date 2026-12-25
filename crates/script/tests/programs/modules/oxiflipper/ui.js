// SPDX-License-Identifier: GPL-3.0-only
// A made-up display. Whoever looks at it picks the first entry, then the second one, and so on, around the list.

let picks = 0;

export const show = async (...lines) => print(`[${lines.join(" / ")}]`);
export const notify = kind => print(`(${kind})`);
export const list = async (title, entries) => {
  const index = picks++ % entries.length;
  print(`[${title}: ${entries.map((entry, i) => (i === index ? `>${entry}` : entry)).join(", ")}]`);
  return { index, text: entries[index] };
};
export const ask = async (question, { yes = "Yes", no = "No" } = {}) => {
  const isYes = picks++ % 2 === 0;
  print(`[${question} ${isYes ? yes : no}]`);
  return isYes;
};
export default { show, notify, list, ask };
