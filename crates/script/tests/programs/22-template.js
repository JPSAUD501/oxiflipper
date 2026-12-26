// SPDX-License-Identifier: GPL-3.0-only
// Templates with a tag that makes what is put in safe.
const escape = text => String(text).replace(/[&<>]/g, sign => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" })[sign]);
const html = ({ raw }, ...values) => String.raw({ raw }, ...values.map(value => (Array.isArray(value) ? value.join("") : escape(value))));

const names = ["<Ana>", "Tom & Co"];
console.log(html`<ul>${names.map(name => html`<li>${name}</li>`)}</ul>`);
console.log(`${`nested ${`twice ${1 + 1}`}`}`, String.raw`\n is ${"two"} letters`);
