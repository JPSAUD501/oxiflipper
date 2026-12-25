// SPDX-License-Identifier: GPL-3.0-only
export class Shape {
  static count = 0;
  constructor(name) {
    this.name = name;
    Shape.count++;
  }
  get area() {
    return 0;
  }
  toString() {
    return `${this.name} of ${this.area.toFixed(1)}`;
  }
}
export default class Circle extends Shape {
  constructor(radius) {
    super("circle");
    this.radius = radius;
  }
  get area() {
    return Math.PI * this.radius ** 2;
  }
}
export { Circle as Round };
export * as constants from "./constants.js";
