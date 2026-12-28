// SPDX-License-Identifier: GPL-3.0-only
// A door as a machine with states.
enum State { Closed, Opening = 10, Open, Closing = Opening * 2 }
type Event = { type: "press" } | { type: "arrived"; at: number };

class Door {
  static readonly all: Door[] = [];
  constructor(public readonly name: string, private state = State.Closed) {
    Door.all.push(this);
  }
  send(event: Event): this {
    switch (event.type) {
      case "press":
        this.state = this.state === State.Open || this.state === State.Opening ? State.Closing : State.Opening;
        break;
      case "arrived":
        this.state = event.at! > 0 ? State.Open : State.Closed;
    }
    console.log(this.name, State[this.state], this.state as number);
    return this;
  }
}

new Door("gate").send({ type: "press" }).send({ type: "arrived", at: 1 }).send({ type: "press" });
new Door("garage", State.Open).send({ type: "press" }).send(<Event>{ type: "arrived", at: 0 });
console.log(Door.all.map((door): string => door.name).join());
