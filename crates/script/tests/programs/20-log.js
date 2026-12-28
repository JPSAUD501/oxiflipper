// SPDX-License-Identifier: GPL-3.0-only
// Keeps a log, and shows how much of it there is.
import { files } from "oxiflipper/files";
import { ask, show } from "oxiflipper/ui";

const LOG = "/ext/log.txt";
const log = async (level, message, extra = undefined) =>
  files.appendText(LOG, `${level.toUpperCase()} ${message}${extra ? ` ${JSON.stringify(extra)}` : ""}\n`);

await log("info", "started");
await Promise.all(["a", "b"].map((name, index) => log("debug", name, { index })));
const lines = (await files.readText(LOG)).trimEnd().split("\n");
await show(...lines);
if (await ask("Delete the log?", { yes: "Delete", no: "Keep" })) await files.remove(LOG);
console.log(await files.exists(LOG), (await files.list("/ext")).join());
await files.remove(LOG).catch(error => console.log(error.code));
