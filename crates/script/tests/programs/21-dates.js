// SPDX-License-Identifier: GPL-3.0-only
// Days between dates, in the time of the device.
const DAY = 24 * 60 * 60 * 1000;
const from = new Date("2026-12-26T00:00:00Z");
const format = date => [date.getUTCDate(), date.getUTCMonth() + 1].map(n => String(n).padStart(2, "0")).join("/");
const next = (month, day) => {
  const date = new Date(Date.UTC(from.getUTCFullYear(), month - 1, day));
  if (date < from) date.setUTCFullYear(date.getUTCFullYear() + 1);
  return date;
};
const days = { "New Year": next(1, 1), Christmas: next(12, 25), "Leap day": new Date(Date.UTC(2028, 1, 29)) };
for (const [name, date] of Object.entries(days)) console.log(name, format(date), Math.round((date - from) / DAY), "days");
console.log(new Date(0).toISOString(), ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][from.getUTCDay()]);
