// Says when the device was turned by 90 degrees. Needs the Video Game Module.

import * as notification from "oxiflipper/notification";
import * as vgm from "oxiflipper/vgm";

if (vgm.getYaw() === undefined) die("The Video Game Module is not there");

print("Turn it to the left by 90 degrees");
const turned = await vgm.deltaYaw(90, 10_000);
if (turned === undefined) {
  print("That was not 90 degrees");
} else {
  notification.success();
  print(`Turned by ${turned.toFixed(0)}, and it leans by ${(vgm.getRoll() ?? 0).toFixed(0)}`);
}
