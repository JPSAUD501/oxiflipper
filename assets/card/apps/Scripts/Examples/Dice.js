// Throws a die each time that OK is pressed.

let loop = require("event_loop");
let gui = require("gui");
let dialog = require("gui/dialog");
let flipper = require("flipper");
let math = require("math");

// The language of the person. A firmware that does not say it gets English.
let isPortuguese = !!flipper.getLanguage && flipper.getLanguage() === "pt";
let say = function (english, portuguese) { return isPortuguese ? portuguese : english; };

let screen = dialog.makeWith({
    header: say("Dice", "Dado"),
    text: say("Press OK to throw it", "Aperte OK para jogar"),
    center: say("Throw", "Jogar"),
});

loop.subscribe(screen.input, function (_subscription, _button, screen, math) {
    let side = math.floor(math.random() * 6) + 1;
    screen.set("text", side.toString());
}, screen, math);

// Back pauses a script. "Screen before", in its menu, comes here.
loop.subscribe(gui.viewDispatcher.navigation, function (_subscription, _item, loop) {
    loop.stop();
}, loop);

gui.viewDispatcher.switchTo(screen);
loop.run();
