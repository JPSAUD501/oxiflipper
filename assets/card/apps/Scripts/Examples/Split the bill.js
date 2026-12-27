// Asks how much a bill is and how many people there are, and says what each one pays.

let loop = require("event_loop");
let gui = require("gui");
let numberInput = require("gui/number_input");
let dialog = require("gui/dialog");
let flipper = require("flipper");
let math = require("math");

// The language of the person. A firmware that does not say it gets English.
let isPortuguese = !!flipper.getLanguage && flipper.getLanguage() === "pt";
let say = function (english, portuguese) { return isPortuguese ? portuguese : english; };

let views = {
    bill: numberInput.makeWith({ header: say("The bill", "A conta"), defaultValue: 100, minValue: 1, maxValue: 99999 }),
    people: numberInput.makeWith({ header: say("How many people", "Quantas pessoas"), defaultValue: 2, minValue: 1, maxValue: 50 }),
    each: dialog.makeWith({ header: say("Each one pays", "Cada um paga"), center: "OK" }),
};
let state = { bill: 0 };

loop.subscribe(views.bill.input, function (_subscription, bill, state, views, gui) {
    state.bill = bill;
    gui.viewDispatcher.switchTo(views.people);
}, state, views, gui);

loop.subscribe(views.people.input, function (_subscription, people, state, views, gui, math) {
    // Rounded up to a cent, so that it is never too little.
    let cents = math.ceil(state.bill * 100 / people);
    let rest = cents % 100;
    let whole = (cents - rest) / 100;
    views.each.set("text", whole.toString() + "." + (rest < 10 ? "0" : "") + rest.toString());
    gui.viewDispatcher.switchTo(views.each);
}, state, views, gui, math);

loop.subscribe(views.each.input, function (_subscription, _button, loop) {
    loop.stop();
}, loop);

loop.subscribe(gui.viewDispatcher.navigation, function (_subscription, _item, loop) {
    loop.stop();
}, loop);

gui.viewDispatcher.switchTo(views.bill);
loop.run();
