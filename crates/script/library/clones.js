// SPDX-License-Identifier: GPL-3.0-only
// `structuredClone`.

const ERRORS = [Error, EvalError, RangeError, ReferenceError, SyntaxError, TypeError, URIError];
const wrong = (what) => {
  const error = new Error(`${what} cannot be cloned`);
  error.name = "DataCloneError";
  throw error;
};

function structuredClone(value) {
  // What was cloned already, so a circle stays one.
  const done = new Map();
  const keep = (old, made) => {
    done.set(old, made);
    return made;
  };
  const copyFields = (from, to) => {
    for (const key in $walk(from, 0)) $define(to, key, copy(from[key]), undefined, 7);
    return to;
  };
  const copyError = (from) => {
    const made = ERRORS.find((make) => make.name === from.name) ?? Error;
    const error = new made(`${from.message}`);
    if ("cause" in from) $define(error, "cause", copy(from.cause), undefined, 5);
    return error;
  };
  const copy = (from) => {
    if (typeof from === "function" || typeof from === "symbol") wrong(`a ${typeof from}`);
    if (typeof from !== "object" || from === null) return from;
    if (done.has(from)) return done.get(from);
    const kin = $kin(from);
    if (kin === Object) return copyFields(from, keep(from, {}));
    if (kin === Array) {
      const list = keep(from, []);
      list.length = from.length;
      return copyFields(from, list);
    }
    if (kin === Map || kin === Set) {
      const table = keep(from, new kin());
      const at = [from, null, 0, null, null];
      const all = [];
      while ($step(at)) all.push(at[3], at[4]);
      for (let i = 0; i < all.length; i += 2) {
        if (kin === Map) table.set(copy(all[i]), copy(all[i + 1]));
        else table.add(copy(all[i]));
      }
      return table;
    }
    if (kin === ArrayBuffer) return keep(from, from.slice(0));
    if (ArrayBuffer.isView(from)) {
      return keep(from, new kin(copy(from.buffer), from.byteOffset, kin === DataView ? from.byteLength : from.length));
    }
    if (from instanceof Date) return keep(from, new Date(from.getTime()));
    if (kin === Error) return keep(from, copyError(from));
    if (kin === Number || kin === String || kin === Boolean) return keep(from, Object(from.valueOf()));
    return wrong("this object");
  };
  return copy(value);
}
