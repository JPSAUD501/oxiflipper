let eventLoop = require("event_loop");
let kept = { list: [1, 25, "three"], sum: 0 };
let add = function (number) { kept.sum += number; };

eventLoop.subscribe(eventLoop.timer("periodic", 10), function (_sub, _item, count) {
    let part = load("part.js");
    add(part.twice(count) - count);
    if (count === 100) eventLoop.stop();
    return [count + 1];
}, 1);

eventLoop.run();
print(kept.sum, kept.list[1], kept.list[2]);
