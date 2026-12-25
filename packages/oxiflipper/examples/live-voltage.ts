// Shows the voltage of pin 16 four times a second, as a bar and as a number.

import * as eventLoop from "oxiflipper/event_loop";
import * as gpio from "oxiflipper/gpio";
import * as gui from "oxiflipper/gui";
import * as widget from "oxiflipper/gui/widget";

const highest = 2048;
const pin = gpio.get("pc0");
pin.init({ direction: "in", inMode: "analog" });

function drawing(millivolts: number): widget.Element[] {
  const width = Math.round((millivolts / highest) * 120);
  return [
    { element: "string", x: 64, y: 14, align: "cm", font: "secondary", text: "Pin 16" },
    { element: "string", x: 64, y: 32, align: "cm", font: "primary", text: `${millivolts} mV` },
    { element: "rect", x: 2, y: 46, w: 124, h: 12, radius: 2, fill: false },
    { element: "rect", x: 4, y: 48, w: width, h: 8, radius: 0, fill: true },
  ];
}

const view = widget.makeWith({}, drawing(pin.readAnalog()));
gui.viewDispatcher.switchTo(view);

eventLoop.subscribe(eventLoop.timer("periodic", 250), () => view.setChildren(drawing(pin.readAnalog())));
eventLoop.subscribe(gui.viewDispatcher.navigation, () => eventLoop.stop());
await eventLoop.run();
