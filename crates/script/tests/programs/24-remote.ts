// SPDX-License-Identifier: GPL-3.0-only
// A remote with typed buttons.
type Protocol = "NEC" | "Samsung32";
interface Button<P extends Protocol = Protocol> {
  readonly protocol: P;
  address: number;
  command: number;
}
const remote = {
  Power: { protocol: "NEC", address: 0x04, command: 0x08 },
  Mute: { protocol: "Samsung32", address: 0x07, command: 0x0f },
} as const satisfies Record<string, Button>;

type Name = keyof typeof remote;
const isName = (text: string): text is Name => text in remote;

function describe({ protocol, address, command }: Button): string {
  const digits = (n: number) => n.toString(16).toUpperCase().padStart(2, "0");
  return `${protocol} ${digits(address)} ${digits(command)} ${digits(~command & 0xff)}`;
}

for (const word of ["Power", "Volume", "Mute"]) console.log(word, isName(word) ? describe(remote[word]) : "is not on this remote");
