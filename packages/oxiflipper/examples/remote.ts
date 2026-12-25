// The face of a remote control: a panel of buttons, and a list of the same commands for those who want words.

import * as eventLoop from "oxiflipper/event_loop";
import * as gui from "oxiflipper/gui";
import * as buttonMenu from "oxiflipper/gui/button_menu";
import * as buttonPanel from "oxiflipper/gui/button_panel";
import * as icon from "oxiflipper/gui/icon";
import * as notification from "oxiflipper/notification";

const commands = ["Power", "Volume up", "Volume down"];
const up = icon.getBuiltin("ButtonUp_7x4");
const down = icon.getBuiltin("ButtonDown_7x4");
const ok = icon.getBuiltin("Ok_btn_9x9");

const panel = buttonPanel.makeWith({ matrixSizeX: 1, matrixSizeY: 3 }, [
  { type: "label", x: 8, y: 12, font: "primary", text: "Remote" },
  { type: "button", x: 28, y: 24, matrixX: 0, matrixY: 0, icon: ok, iconSelected: ok },
  { type: "button", x: 28, y: 48, matrixX: 0, matrixY: 1, icon: up, iconSelected: up },
  { type: "button", x: 28, y: 72, matrixX: 0, matrixY: 2, icon: down, iconSelected: down },
]);
const list = buttonMenu.makeWith({ header: "Remote" }, [
  ...commands.map((label) => ({ type: "common" as const, label })),
  { type: "control", label: "Buttons" },
]);

function act(index: number, type: gui.InputType): void {
  // A command that is held goes on, and one that is tapped goes once.
  if (type !== "short" && type !== "repeat") return;
  notification.blink("blue", "short");
  print(commands[index]);
}

eventLoop.subscribe(panel.input, (_subscription, { index, type }) => act(index, type));
eventLoop.subscribe(list.input, (_subscription, { index, type }) => {
  if (index < commands.length) act(index, type);
  else if (type === "short") gui.viewDispatcher.switchTo(panel);
});
eventLoop.subscribe(gui.viewDispatcher.navigation, () => {
  if (gui.viewDispatcher.currentView === panel) gui.viewDispatcher.switchTo(list);
  else eventLoop.stop();
});

gui.viewDispatcher.switchTo(list);
await eventLoop.run();
