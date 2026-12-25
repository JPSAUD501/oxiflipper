// Counts down from some minutes, and then beeps until somebody comes.

import * as eventLoop from "oxiflipper/event_loop";
import * as gui from "oxiflipper/gui";
import * as submenu from "oxiflipper/gui/submenu";
import * as widget from "oxiflipper/gui/widget";
import * as notification from "oxiflipper/notification";

const minutes = [1, 3, 5, 10, 15, 30];
const list = submenu.makeWith(
  { header: "How long?" },
  minutes.map((each) => `${each} min`),
);
const clock = widget.make();
let ends = 0;

function show(): void {
  const left = Math.max(0, Math.ceil((ends - Date.now()) / 1000));
  const text = `${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`;
  clock.setChildren([
    { element: "string", x: 64, y: 28, align: "cm", font: "big_numbers", text },
    { element: "button", button: "center", text: "Stop" },
  ]);
  if (left === 0 && doesSdkSupport(["notification-custom"])) notification.tone(1760, 300);
}

eventLoop.subscribe(list.chosen, (_subscription, row) => {
  ends = Date.now() + (minutes[row] ?? 0) * 60_000;
  show();
  gui.viewDispatcher.switchTo(clock);
});
eventLoop.subscribe(eventLoop.timer("periodic", 1000), () => {
  if (gui.viewDispatcher.currentView === clock) show();
});
eventLoop.subscribe(clock.button, (_subscription, { type }) => {
  if (type === "short") gui.viewDispatcher.switchTo(list);
});
eventLoop.subscribe(gui.viewDispatcher.navigation, () => eventLoop.stop());

gui.viewDispatcher.switchTo(list);
await eventLoop.run();
