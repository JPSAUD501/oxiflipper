// Asks a flash chip on the pins of SPI who it is.

import * as spi from "oxiflipper/spi";

const makers: Record<number, string> = { 0xef: "Winbond", 0xc8: "GigaDevice", 0xc2: "Macronix", 0x20: "Micron" };

await spi.acquire({ speed: 1_000_000, mode: 0 });
try {
  const answer = await spi.writeRead([0x9f, 0, 0, 0]);
  const [, maker, , size] = answer === undefined ? [] : new Uint8Array(answer);
  if (maker === undefined || size === undefined || maker === 0x00 || maker === 0xff) {
    print("No chip answered");
  } else {
    print(makers[maker] ?? `Maker 0x${maker.toString(16)}`, `${2 ** (size - 10)} KB`);
  }
} finally {
  spi.release();
}
