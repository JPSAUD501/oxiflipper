// SPDX-License-Identifier: GPL-3.0-only
// Settings with defaults, which are kept on the card.
import { files } from "oxiflipper/files";

const PATH = "/ext/apps_data/demo/settings.json";
const defaults = { volume: 5, sounds: { key: true, end: false }, names: ["a"] };

const load = async () => {
  try {
    return { ...defaults, ...JSON.parse(await files.readText(PATH)) };
  } catch (error) {
    if (error.code !== "missing") throw error;
    return structuredClone(defaults);
  }
};

const settings = await load();
settings.volume ||= 1;
settings.sounds.end ??= true;
settings.sounds.key &&= false;
settings.names.push("b");
await files.writeText(PATH, JSON.stringify(settings, null, 2));
const again = await load();
console.log(again.volume, again.names.join(), JSON.stringify(again.sounds), defaults.names.length);
delete again.sounds;
console.log("sounds" in again, Object.entries(again).map(([key, value]) => `${key}=${value}`).join("&"));
