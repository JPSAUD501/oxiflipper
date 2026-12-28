// Prints a few lines about the device.

let flipper = require("flipper");

// The language of the person. A firmware that does not say it gets English.
let isPortuguese = !!flipper.getLanguage && flipper.getLanguage() === "pt";
let say = function (english, portuguese) { return isPortuguese ? portuguese : english; };

print(say("Hello! I am", "Oi! Eu sou"), flipper.getName());
print(say("My battery has", "Minha bateria tem"), flipper.getBatteryCharge(), "%");

for (let left = 3; left > 0; left--) {
    print(left);
    delay(1000);
}
print(say("That is all", "Isso é tudo"));
