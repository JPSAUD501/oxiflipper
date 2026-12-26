// SPDX-License-Identifier: GPL-3.0-only
// A made-up card for files, which is empty when a program starts.

const all = new Map([["/ext/notes.csv", "name;amount\nmilk;2\nbread;1\n\neggs;12\n"]]);

const missing = path => Object.assign(new Error(`${path} is not there`), { code: "missing" });

export const files = {
  async readText(path) {
    if (!all.has(path)) throw missing(path);
    return all.get(path);
  },
  async writeText(path, text) {
    all.set(path, text);
    print(`(${path} has ${text.length} letters)`);
  },
  async appendText(path, text) {
    all.set(path, (all.get(path) ?? "") + text);
  },
  async exists(path) {
    return all.has(path);
  },
  async remove(path) {
    if (!all.delete(path)) throw missing(path);
  },
  async list(folder) {
    return [...all.keys()].filter(path => path.startsWith(folder)).map(path => path.slice(folder.length + 1));
  },
};
