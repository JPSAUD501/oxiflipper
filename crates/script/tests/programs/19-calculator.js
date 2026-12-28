// SPDX-License-Identifier: GPL-3.0-only
// Works out sums that are given as text.
const tokens = text => text.match(/\d+(?:\.\d+)?|[-+*/()]/g) ?? [];

const calculate = text => {
  const list = tokens(text);
  const value = () => {
    const token = list.shift();
    if (token === "-") return -value();
    if (token !== "(") {
      if (token === undefined || Number.isNaN(Number(token))) throw new SyntaxError(`${token ?? "the end"} is no number`);
      return Number(token);
    }
    const inner = sum();
    if (list.shift() !== ")") throw new SyntaxError("a bracket is open");
    return inner;
  };
  const product = () => {
    let left = value();
    while (list[0] === "*" || list[0] === "/") left = list.shift() === "*" ? left * value() : left / value();
    return left;
  };
  const sum = () => {
    let left = product();
    while (list[0] === "+" || list[0] === "-") left = list.shift() === "+" ? left + product() : left - product();
    return left;
  };
  return sum();
};

for (const text of ["1 + 2 * 3", "(1 + 2) * 3", "0.1 + 0.2", "-(4 - 6) / 8", "1 / 0", "2 * (3", "2 *"]) {
  try {
    console.log(text, "=", calculate(text));
  } catch ({ name, message }) {
    console.log(text, name, message);
  }
}
