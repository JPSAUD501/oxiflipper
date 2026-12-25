// What a browser, Node or a newer engine has, and the device has not.

new Proxy({}, {}); // error 2304
Reflect.ownKeys({}); // error 2583
new WeakRef({}); // error 2304
new FinalizationRegistry(() => {}); // error 2304
new SharedArrayBuffer(8); // error 2583
Atomics.pause(); // error 2583
new Intl.NumberFormat(); // error 2304
BigInt(1); // error 2583
new BigInt64Array(1); // error 2583
eval("1"); // error 2304
new Function("return 1"); // error 2351
document.title; // error 2584
fetch("https://example.com"); // error 2304
ffi("int puts(char *)"); // error 2304

"é".normalize(); // error 2550
"b".localeCompare("a", "pt-BR"); // error 2554
(1234.5).toLocaleString("pt-BR"); // error 2554
new Date().toLocaleDateString("pt-BR", { month: "long" }); // error 2554
Array.fromAsync([]); // error 2550
new ArrayBuffer(8).resize(16); // error 2550
Promise.try(() => 1); // error 2339
new TextDecoder("latin1"); // error 2345
setTimeout("print(1)", 10); // error 2345
Symbol.species; // error 2339

// Nobody knows what a file or another script holds.
JSON.parse("{}").name; // error 2571
load("/ext/a.js").run(); // error 2571
try {
  delay(1);
} catch (error) {
  error.message; // error 18046
}

export {};
