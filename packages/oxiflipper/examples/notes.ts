// Asks for a line, and puts it with its time at the end of a file.

import * as eventLoop from "oxiflipper/event_loop";
import * as gui from "oxiflipper/gui";
import * as popup from "oxiflipper/gui/popup";
import * as textInput from "oxiflipper/gui/text_input";
import * as storage from "oxiflipper/storage";

const path = "/ext/notes.txt";

async function keep(line: string): Promise<boolean> {
  const file = await storage.openFile(path, "w", "open_append");
  if (file === undefined) return false;
  const text = `${new Date().toISOString().slice(0, 16)} ${line}\n`;
  const written = await file.write(text);
  await file.close();
  return written === new TextEncoder().encode(text).length;
}

const question = textInput.makeWith({ header: "New note", minLength: 1, maxLength: 64, illegalSymbols: true });
const answer = popup.makeWith({ timeout: 1500 });

eventLoop.subscribe(question.input, async (_subscription, line) => {
  const kept = await keep(line);
  answer.set("header", kept ? "Kept" : "Not kept");
  answer.set("text", kept ? path : (storage.lastError ?? "The card did not take it"));
  gui.viewDispatcher.switchTo(answer);
});
eventLoop.subscribe(answer.timeout, () => gui.viewDispatcher.switchTo(question));
eventLoop.subscribe(gui.viewDispatcher.navigation, () => eventLoop.stop());

gui.viewDispatcher.switchTo(question);
await eventLoop.run();
