// SPDX-License-Identifier: GPL-3.0-only
// What a `DataView` can do. The engine reads and writes the numbers, whose kinds have these places in it.

function getUint8(at) {
  return $peek(this, at, 0);
}

function setUint8(at, value) {
  $poke(this, at, value, 0);
}

function getInt8(at) {
  return $peek(this, at, 1);
}

function setInt8(at, value) {
  $poke(this, at, value, 1);
}

function getUint16(at, isLittle) {
  return $peek(this, at, 3, isLittle);
}

function setUint16(at, value, isLittle) {
  $poke(this, at, value, 3, isLittle);
}

function getInt16(at, isLittle) {
  return $peek(this, at, 4, isLittle);
}

function setInt16(at, value, isLittle) {
  $poke(this, at, value, 4, isLittle);
}

function getUint32(at, isLittle) {
  return $peek(this, at, 5, isLittle);
}

function setUint32(at, value, isLittle) {
  $poke(this, at, value, 5, isLittle);
}

function getInt32(at, isLittle) {
  return $peek(this, at, 6, isLittle);
}

function setInt32(at, value, isLittle) {
  $poke(this, at, value, 6, isLittle);
}

function getFloat32(at, isLittle) {
  return $peek(this, at, 7, isLittle);
}

function setFloat32(at, value, isLittle) {
  $poke(this, at, value, 7, isLittle);
}

function getFloat64(at, isLittle) {
  return $peek(this, at, 8, isLittle);
}

function setFloat64(at, value, isLittle) {
  $poke(this, at, value, 8, isLittle);
}
