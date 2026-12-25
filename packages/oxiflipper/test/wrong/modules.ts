// Mistakes with the modules in their new form.

import * as badusb from "oxiflipper/badusb";
import * as eventLoop from "oxiflipper/event_loop";
import * as gpio from "oxiflipper/gpio";
import * as gui from "oxiflipper/gui";
import * as dialog from "oxiflipper/gui/dialog";
import * as icon from "oxiflipper/gui/icon";
import * as menu from "oxiflipper/gui/menu";
import * as submenu from "oxiflipper/gui/submenu";
import * as textBox from "oxiflipper/gui/text_box";
import * as widget from "oxiflipper/gui/widget";
import * as i2c from "oxiflipper/i2c";
import * as notification from "oxiflipper/notification";
import * as serial from "oxiflipper/serial";
import * as spi from "oxiflipper/spi";
import * as storage from "oxiflipper/storage";
import * as subghz from "oxiflipper/subghz";
import "oxiflipper/gui/slider"; // error 2307
import type { Bytes } from "oxiflipper/shared/bytes"; // error 2307

// Forgetting to wait.
if (storage.fileExists("/ext/a.txt")) print("there"); // error 2801
const size: number = subghz.transmitFile("/ext/a.sub"); // error 2322
storage.openFile("/ext/a.txt", "r", "open_existing").read("ascii", 10); // error 2339

// Forgetting that it can fail.
const file = await storage.openFile("/ext/a.txt", "r", "open_existing");
file.size(); // error 18048
const line: string = await serial.readln(); // error 2322

// A word that is not one of those.
await storage.openFile("/ext/a.txt", "r", "open"); // error 2345
await file?.read("text", 10); // error 2769
eventLoop.timer("once", 100); // error 2345
gui.viewDispatcher.sendTo("background"); // error 2345
notification.blink("white", "short"); // error 2345
subghz.setRx("AM"); // error 2345
icon.getBuiltin("Wifi_10px"); // error 2345
doesSdkSupport(["gui-widgets"]); // error 2820
await badusb.media("LOUDER"); // error 2345

// Pins, wires and numbers that do not go together.
gpio.get(8); // error 2345
gpio.get("pa13"); // error 2345
gpio.get(7).init({ direction: "in", inMode: "plain_digital", edge: "rising" }); // error 2353
gpio.get(7).init({ direction: "out", inMode: "analog" }); // error 2353
serial.setup("usart", 9600, { dataBits: "6" }); // error 2769
serial.setup("usart", 9600, { dataBits: "9", parity: "even" }); // error 2769
serial.setup("lpuart", 9600, { stopBits: "1.5" }); // error 2769
await i2c.isDeviceReady(0x20, 1, { speed: 50000 }); // error 2322
await spi.acquire({ mode: 4 }); // error 2322
await badusb.press("a", "b"); // error 2345
await badusb.press(); // error 2345

// Screens.
textBox.make().chosen; // error 2339
textBox.make().set("header", "Title"); // error 2345
textBox.make().set("focus", "middle"); // error 2345
menu.make().addChild("Row"); // error 2345
menu.make().addChild({ icon: "Ok_btn_9x9", label: "Row" }); // error 2322
submenu.make().setChildren([1, 2]); // error 2322 2322
widget.make().addChild({ element: "string", x: 0, y: 0, align: "tl", text: "No font" }); // error 2345
widget.make().addChild({ element: "string", x: 0, y: 0, align: "lt", font: "primary", text: "Align" }); // error 2322
widget.make().addChild({ element: "ellipse", x: 0, y: 0 }); // error 2322
gui.viewDispatcher.switchTo("dialog"); // error 2345
gui.viewDispatcher.currentView = null; // error 2540

// Events.
const question = dialog.make();
eventLoop.subscribe(question.input, (_subscription, answer) => {
  if (answer === "centre") eventLoop.stop(); // error 2367
});
eventLoop.subscribe(question, () => {}); // error 2345
eventLoop.subscribe(eventLoop.timer("periodic", 100), (_subscription, _item, count) => [count, count], 0); // error 2322
eventLoop.subscribe(eventLoop.timer("periodic", 100), (_subscription, _item, count) => [`${count}`], 0); // error 2322
eventLoop.queue<number>(4).send("one"); // error 2345
