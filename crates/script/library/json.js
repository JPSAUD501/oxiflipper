// SPDX-License-Identifier: GPL-3.0-only
// `JSON`. The engine reads a text itself, and this file writes one.

const LONGEST = 10;

// The names of an object, before a function of the script can take some away.
const namesIn = (value) => {
  const names = [];
  for (const name in $walk(value, 0)) names.push(name);
  return names;
};
const revive = (holder, key, act) => {
  const value = holder[key];
  if ($kin(value) !== undefined) {
    const names = Array.isArray(value) ? undefined : namesIn(value);
    const count = (names ?? value).length;
    for (let i = 0; i < count; i++) {
      const name = names ? names[i] : `${i}`;
      const made = revive(value, name, act);
      const own = $own(value, name);
      // What the function has locked stays, and that is no error.
      if (own && !own.configurable) continue;
      if (made === undefined) delete value[name];
      else $define(value, name, made, undefined, 7);
    }
  }
  return act.call(holder, key, value);
};
const quote = (text) => `"${$change(text, 8)}"`;
// A number or a text that is an object, as what it is.
const plain = (value) => {
  const kin = $kin(value);
  return kin === Number || kin === String ? kin(value) : kin === Boolean ? value.valueOf() : value;
};
const gapOf = (space) => {
  space = plain(space);
  if (typeof space === "number") return " ".repeat(space >= 1 ? (space < LONGEST ? space : LONGEST) : 0);
  return typeof space === "string" ? space.slice(0, LONGEST) : "";
};
const namesOf = (list) => {
  const names = [];
  for (let i = 0; i < list.length; i++) {
    const kin = $kin(Object(list[i]));
    if (kin !== Number && kin !== String) continue;
    const name = `${list[i]}`;
    if (!names.includes(name)) names.push(name);
  }
  return names;
};

let JSON = {
  parse(text, act) {
    text = `${text}`;
    // The text, the byte that is next, what may come there, and the value.
    const state = [text, 0, 0, null];
    const at = $parse(state);
    if (at !== undefined) {
      throw new SyntaxError(at < text.length ? `this is no JSON: ${quote(text[at])} at ${at}` : "this JSON has no end");
    }
    return typeof act === "function" ? revive({ "": state[3] }, "", act) : state[3];
  },

  stringify(value, by, space) {
    const act = typeof by === "function" ? by : undefined;
    const names = Array.isArray(by) ? namesOf(by) : undefined;
    const gap = gapOf(space);
    // Short pieces are put together first, so a long text is not copied for each of them.
    const all = [];
    let some = "";
    const say = (text) => {
      some += text;
      if (some.length > 255) {
        all.push(some);
        some = "";
      }
    };
    const open = [];
    // Writes what comes before a value, and the value, and says whether there is something to write.
    const write = (holder, key, before, indent) => {
      let value = holder[key];
      if ($kin(value) !== undefined && typeof value.toJSON === "function") value = value.toJSON(`${key}`);
      if (act) value = act.call(holder, `${key}`, value);
      value = plain(value);
      const kind = typeof value;
      if (kind === "string") say(before + quote(value));
      else if (kind === "number") say(before + (value - value === 0 ? value : "null"));
      else if (kind === "boolean" || value === null) say(before + value);
      if (kind !== "object" || value === null) return kind !== "undefined" && kind !== "function" && kind !== "symbol";

      if (open.includes(value)) throw new TypeError("an object that is in itself cannot be JSON");
      open.push(value);
      const isList = Array.isArray(value);
      const inside = indent + gap;
      const line = gap ? `\n${inside}` : "";
      let count = 0;
      const add = (name) => {
        const start = `${count > 0 ? "," : ""}${line}${quote(name)}:${gap ? " " : ""}`;
        if (write(value, name, start, inside)) count++;
      };
      say(before + (isList ? "[" : "{"));
      if (isList) {
        for (; count < value.length; count++) {
          const start = (count > 0 ? "," : "") + line;
          if (!write(value, count, start, inside)) say(start + "null");
        }
      } else if (names || act) {
        const some = names ?? namesIn(value);
        for (let i = 0; i < some.length; i++) add(some[i]);
      } else for (const name in $walk(value, 0)) add(name);
      open.pop();
      say((gap && count > 0 ? `\n${indent}` : "") + (isList ? "]" : "}"));
      return true;
    };
    return write({ "": value }, "", "", "") ? all.join("") + some : undefined;
  },
};
$define(JSON, "parse", JSON.parse, undefined, 5);
$define(JSON, "stringify", JSON.stringify, undefined, 5);
$define(JSON, Symbol.toStringTag, "JSON", undefined, 4);
