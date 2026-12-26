// SPDX-License-Identifier: GPL-3.0-only
// Whether a field is what a test says, and does what its descriptor says. The one of test262 needs `Math` before the first
// test runs.
let $describe = Object.getOwnPropertyDescriptor;
let $has = Object.hasOwn;
let $check = function (is, name, what) {
  if (!is) print("FAIL", name, what);
};
let $tries = function (act) {
  try {
    act();
  } catch (error) {
    if (error.constructor !== TypeError) print("FAIL", error);
  }
};
let isWritable = function (object, name, seen, value) {
  const had = $has(object, name);
  const old = object[name];
  if (value === undefined) value = typeof old === "number" ? old + 1 || 1 : old === "one" ? "other" : "one";
  $tries(() => (object[name] = value));
  const is = $isSame(object[seen || name], value);
  if (is && had) object[name] = old;
  else if (is) delete object[name];
  return is;
};
let isEnumerable = function (object, name) {
  let is = typeof name === "symbol";
  for (const key in object) if (key === name) is = true;
  return is && Object.prototype.propertyIsEnumerable.call(object, name);
};
let isConfigurable = function (object, name) {
  $tries(() => delete object[name]);
  return !$has(object, name);
};
let verifyProperty = function (object, name, wanted, options) {
  const old = $describe(object, name);
  const label = String(name);
  if (wanted === undefined || old === undefined) return $check(wanted === old, label, "is there, or is not");
  if ("value" in wanted) {
    $check($isSame(old.value, wanted.value) && $isSame(object[name], wanted.value), label, "has another value");
  }
  for (const half in { get: 0, set: 0 }) if (half in wanted) $check(old[half] === wanted[half], label, "has another " + half);
  const does = { enumerable: isEnumerable, writable: isWritable, configurable: isConfigurable };
  for (const what in does) {
    if (wanted[what] === undefined) continue;
    $check(old[what] === wanted[what] && does[what](object, name) === wanted[what], label, "is not " + what + " as it should be");
  }
  if (options && options.restore) Object.defineProperty(object, name, old);
  return true;
};
let $verifyParts = function (value, name, length, options) {
  const how = { writable: false, enumerable: false, configurable: true };
  verifyProperty(value, "name", { __proto__: how, value: name }, options);
  verifyProperty(value, "length", { __proto__: how, value: length }, options);
};
let verifyCallableProperty = function (object, name, ofFunction, length, wanted, options) {
  const value = object[name];
  if (typeof value !== "function") return $check(false, String(name), "is no function");
  if (wanted === undefined) wanted = { writable: true, enumerable: false, configurable: true };
  if (!("value" in wanted) && !("get" in wanted)) wanted.value = value;
  verifyProperty(object, name, wanted, options);
  if (ofFunction === undefined) ofFunction = typeof name === "symbol" ? "[" + name.description + "]" : name;
  $verifyParts(value, ofFunction, length, options);
};
let verifyAccessorProperty = function (object, name, wanted, options) {
  const label = typeof name === "symbol" ? "[" + name.description + "]" : name;
  const own = $describe(object, name);
  for (const half in { get: 0, set: 0 }) {
    if (!(half in wanted)) continue;
    $check(typeof wanted[half] !== "function" || typeof own[half] === "function", label, "has no " + half);
    if (typeof own[half] === "function") $verifyParts(own[half], half + " " + label, half === "get" ? 0 : 1, options);
  }
};
let verifyEqualTo = function (object, name, value) {
  $check($isSame(object[name], value), String(name), "has another value");
};
let verifyWritable = function (object, name, seen, value) {
  if (!seen) $check($describe(object, name).writable, String(name), "is not writable");
  $check(isWritable(object, name, seen, value), String(name), "cannot be written");
};
let verifyNotWritable = function (object, name, seen, value) {
  if (!seen) $check(!$describe(object, name).writable, String(name), "is writable");
  $check(!isWritable(object, name, seen, value), String(name), "can be written");
};
let verifyEnumerable = function (object, name) {
  $check($describe(object, name).enumerable && isEnumerable(object, name), String(name), "is not enumerable");
};
let verifyNotEnumerable = function (object, name) {
  $check(!$describe(object, name).enumerable && !isEnumerable(object, name), String(name), "is enumerable");
};
let verifyConfigurable = function (object, name) {
  $check($describe(object, name).configurable && isConfigurable(object, name), String(name), "is not configurable");
};
let verifyNotConfigurable = function (object, name) {
  $check(!$describe(object, name).configurable && !isConfigurable(object, name), String(name), "is configurable");
};
let verifyPrimordialProperty = verifyProperty;
let verifyPrimordialCallableProperty = verifyCallableProperty;
let verifyPrimordialAccessorProperty = verifyAccessorProperty;
