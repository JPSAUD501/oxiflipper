// A menu with pictures, and a list behind one of its rows.

import * as eventLoop from "oxiflipper/event_loop";
import * as gui from "oxiflipper/gui";
import * as emptyScreen from "oxiflipper/gui/empty_screen";
import * as icon from "oxiflipper/gui/icon";
import * as menu from "oxiflipper/gui/menu";
import * as submenu from "oxiflipper/gui/submenu";

const colors = ["Red", "Green", "Blue"];
const main = menu.makeWith({}, [
  { icon: icon.getBuiltin("125_10px"), label: "Colors" },
  { icon: icon.getBuiltin("sub1_10px"), label: "Nothing" },
]);
const list = submenu.makeWith({ header: "Colors" }, colors);
const nothing = emptyScreen.make();

eventLoop.subscribe(main.chosen, (_subscription, row) => gui.viewDispatcher.switchTo(row === 0 ? list : nothing));
eventLoop.subscribe(list.chosen, (_subscription, row) => {
  print("You chose", colors[row]);
  eventLoop.stop();
});
eventLoop.subscribe(gui.viewDispatcher.navigation, () => {
  if (gui.viewDispatcher.currentView === main) eventLoop.stop();
  else gui.viewDispatcher.switchTo(main);
});

gui.viewDispatcher.switchTo(main);
await eventLoop.run();
