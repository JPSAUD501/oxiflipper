// What the device is, how full its battery is, and how much room is on the card.

import * as flipper from "oxiflipper/flipper";
import * as storage from "oxiflipper/storage";

const megabytes = (bytes: number): string => `${(bytes / 1024 / 1024).toFixed(0)} MB`;

print(flipper.getName(), "is a", flipper.getModel());
print("Firmware:", flipper.firmwareName ?? flipper.firmwareVendor);
print("Modules:", flipper.jsSdkVersion.join("."));
print("Battery:", `${flipper.getBatteryCharge()}%`);

const card = await storage.fsInfo("/ext");
print("Card:", card === undefined ? "none" : `${megabytes(card.freeSpace)} of ${megabytes(card.totalSpace)} free`);
