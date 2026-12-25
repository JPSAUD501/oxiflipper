// Shows how strong the air is at 433.92 MHz. It only listens.

import * as eventLoop from "oxiflipper/event_loop";
import * as gui from "oxiflipper/gui";
import * as textBox from "oxiflipper/gui/text_box";
import * as subghz from "oxiflipper/subghz";

await subghz.setup();
subghz.setRx("AM650");
const megahertz = subghz.setFrequency(433_920_000) / 1_000_000;

const view = textBox.makeWith({ font: "hex", focus: "end" });
gui.viewDispatcher.switchTo(view);

const weakest = -100;
eventLoop.subscribe(
  eventLoop.timer("periodic", 200),
  (_subscription, _nothing, lines) => {
    const strength = subghz.getRssi() ?? weakest;
    const bar = "#".repeat(Math.max(0, Math.round((strength - weakest) / 6)));
    const latest = [...lines, `${strength.toFixed(0).padStart(4)} ${bar}`].slice(-20);
    view.set("text", [`${megahertz.toFixed(2)} MHz`, ...latest].join("\n"));
    return [latest];
  },
  new Array<string>(),
);
eventLoop.subscribe(gui.viewDispatcher.navigation, () => eventLoop.stop());

await eventLoop.run();
subghz.end();
