// A button between pin 7 and GND switches an LED on pin 2 on and off.

import * as eventLoop from "oxiflipper/event_loop";
import * as gpio from "oxiflipper/gpio";

const led = gpio.get(2);
const button = gpio.get("pc3");
led.init({ direction: "out", outMode: "push_pull" });
button.init({ direction: "in", inMode: "interrupt", edge: "falling", pull: "up" });

eventLoop.subscribe(
  button.interrupt(),
  (_subscription, _high, on) => {
    led.write(!on);
    print(on ? "off" : "on");
    // What a callback gives back is what it gets the next time.
    return [!on];
  },
  false,
);

print("Press the button. Back ends it.");
await eventLoop.run();
