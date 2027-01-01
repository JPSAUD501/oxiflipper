// SPDX-License-Identifier: GPL-3.0-only

let storage = require("storage");
let file = storage.openFile("/ext/kept.txt", "w", "create_always");
for (let i = 0; i < 100; i++) file.write(i.toString() + "\n");
file.close();
let size = storage.stat("/ext/kept.txt").size;
file = storage.openFile("/ext/kept.txt", "r", "open_existing");
let lines = file.read("ascii", 1000).split("\n");
file.close();
storage.remove("/ext/kept.txt");
print(lines.length, lines[99], size, storage.fileExists("/ext/kept.txt"));
