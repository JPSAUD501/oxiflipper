// SPDX-License-Identifier: GPL-3.0-only
// Modules of the same person, classes, and a value that changes in another file.
import Circle, { Shape, Round, constants } from "./lib/shapes.js";
import * as all from "./lib/constants.js";

class Rectangle extends Shape {
  #sides;
  constructor(...sides) {
    super(sides[0] === sides[1] ? "square" : "rectangle");
    this.#sides = sides;
  }
  get area() {
    const [a, b = a] = this.#sides;
    return a * b;
  }
}

const shapes = [new Circle(1), new Rectangle(2, 3), new Rectangle(2, 2), new Round(0.5)];
shapes.sort((a, b) => a.area - b.area).forEach(shape => console.log(String(shape)));
console.log(Shape.count, shapes.filter(shape => shape instanceof Circle).length, constants.SIDES.square);
all.change();
console.log(all.changes, constants === all, Object.keys(all).join());
