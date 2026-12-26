// Settings that are still there the next time: rows with values, kept in a file.

import * as eventLoop from "oxiflipper/event_loop";
import * as gui from "oxiflipper/gui";
import * as viList from "oxiflipper/gui/vi_list";
import * as storage from "oxiflipper/storage";

const path = "/ext/apps_data/settings-example.json";
const choices = {
  Sound: ["Off", "Quiet", "Loud"],
  Color: ["Red", "Green", "Blue"],
} as const;
type Name = keyof typeof choices;
const names: readonly Name[] = ["Sound", "Color"];

// A file can hold anything, so each value is looked at before it is used.
function read(text: string): Record<Name, number> {
  const chosen: Record<Name, number> = { Sound: 0, Color: 0 };
  let saved: unknown;
  try {
    saved = JSON.parse(text);
  } catch {
    return chosen;
  }
  if (typeof saved !== "object" || saved === null) return chosen;
  for (const [name, value] of Object.entries(saved)) {
    const known = names.find((each) => each === name);
    if (known !== undefined && typeof value === "number" && value in choices[known]) chosen[known] = value;
  }
  return chosen;
}

async function open(): Promise<Record<Name, number>> {
  const file = await storage.openFile(path, "r", "open_existing");
  if (file === undefined) return read("");
  const text = await file.read("ascii", file.size());
  await file.close();
  return read(text);
}

async function save(chosen: Record<Name, number>): Promise<void> {
  const file = await storage.openFile(path, "w", "create_always");
  if (file === undefined) return;
  await file.write(JSON.stringify(chosen));
  await file.close();
}

const chosen = await open();
const list = viList.makeWith(
  {},
  names.map((name) => ({ label: name, variants: choices[name], defaultSelected: chosen[name] })),
);

eventLoop.subscribe(list.valueUpdate, (_subscription, { itemIndex, valueIndex }) => {
  const name = names[itemIndex];
  if (name !== undefined) chosen[name] = valueIndex;
});
eventLoop.subscribe(gui.viewDispatcher.navigation, () => eventLoop.stop());

gui.viewDispatcher.switchTo(list);
await eventLoop.run();
await save(chosen);
