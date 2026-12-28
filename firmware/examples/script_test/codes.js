// SPDX-License-Identifier: GPL-3.0-only
let found = /(?<year>\d{4})-(?<month>\d\d)/.exec("since 2026-12-26");
print(found.groups.month, "key=Garage; key=Gate".replace(/key=(\w+)/g, "<$1>"), "a, b;c".split(/[,;] */).length);
