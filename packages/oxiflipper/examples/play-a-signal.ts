// Asks for a .sub file and sends it with each press of "Send". Its page says that it transmits before it runs.

import * as eventLoop from "oxiflipper/event_loop";
import * as gui from "oxiflipper/gui";
import * as dialog from "oxiflipper/gui/dialog";
import * as filePicker from "oxiflipper/gui/file_picker";
import * as subghz from "oxiflipper/subghz";

const path = await filePicker.pickFile("/ext/subghz", ".sub");
if (path === undefined) die("No file was chosen");

await subghz.setup();

const remote = dialog.makeWith({ header: path.split("/").at(-1) ?? path, center: "Send" });
eventLoop.subscribe(remote.input, async () => {
  const sent = await subghz.transmitFile(path);
  remote.set("text", sent ? "Sent" : "Not sent");
});
eventLoop.subscribe(gui.viewDispatcher.navigation, () => eventLoop.stop());

gui.viewDispatcher.switchTo(remote);
await eventLoop.run();
subghz.end();
