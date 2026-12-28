// Counts down the minutes that an egg takes. This one has types, which the device steps over.

let loop = require("event_loop");
let gui = require("gui");
let submenu = require("gui/submenu");
let dialog = require("gui/dialog");
let flipper = require("flipper");

type State = { left: number };

// The language of the person. A firmware that does not say it gets English.
let isPortuguese: boolean = !!flipper.getLanguage && flipper.getLanguage() === "pt";
let say = function (english: string, portuguese: string): string { return isPortuguese ? portuguese : english; };

let minutes: number[] = [6, 8, 11];
let views = {
    eggs: submenu.makeWith({ header: say("How is the egg", "Como é o ovo") }, [
        say("Soft", "Mole"),
        say("Creamy", "Cremoso"),
        say("Hard", "Duro"),
    ]),
    clock: dialog.makeWith({ header: say("Time left", "Tempo que falta"), center: "OK" }),
};
let state: State = { left: 0 };

let show = function (views, left: number) {
    let seconds = left % 60;
    let text = ((left - seconds) / 60).toString() + ":" + (seconds < 10 ? "0" : "") + seconds.toString();
    views.clock.set("text", text);
};

loop.subscribe(views.eggs.chosen, function (_subscription, index: number, state: State, views, gui, minutes, show) {
    state.left = minutes[index] * 60;
    show(views, state.left);
    gui.viewDispatcher.switchTo(views.clock);
}, state, views, gui, minutes, show);

loop.subscribe(loop.timer("periodic", 1000), function (_subscription, _item, state: State, views, show, ready: string) {
    if (state.left === 0) return;
    state.left--;
    show(views, state.left);
    if (state.left === 0) views.clock.set("header", ready);
}, state, views, show, say("It is ready", "Está pronto"));

loop.subscribe(views.clock.input, function (_subscription, _button, loop) {
    loop.stop();
}, loop);

loop.subscribe(gui.viewDispatcher.navigation, function (_subscription, _item, loop) {
    loop.stop();
}, loop);

gui.viewDispatcher.switchTo(views.eggs);
loop.run();
