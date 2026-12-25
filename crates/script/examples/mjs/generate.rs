// SPDX-License-Identifier: GPL-3.0-only

//! Makes scripts up. They stay where mJS and we mean to be the same: `tests/scripts/differences.js` has the rest.

use std::fmt::Write;

/// What a name holds.
#[derive(Clone, Copy, PartialEq)]
enum Holds {
    Number,
    Text,
    Boolean,
    /// Of numbers.
    List,
    /// With numbers in `a`, `b` and `c`.
    Object,
    /// Takes two numbers and gives one.
    Function,
    Bytes,
}

struct Maker {
    state: u64,
    out: String,
    names: Vec<(String, Holds)>,
    /// Where the names of the function that is written start.
    made: usize,
    depth: usize,
    in_loop: bool,
    in_function: bool,
}

pub fn script(seed: u64) -> String {
    let mut maker = Maker {
        state: seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1,
        out: String::new(),
        names: Vec::new(),
        made: 0,
        depth: 0,
        in_loop: false,
        in_function: false,
    };
    for _ in 0..4 + maker.pick(12) {
        maker.statement();
    }
    for (name, holds) in maker.names.clone() {
        if holds != Holds::Function {
            let _ = writeln!(maker.out, "show(\"{name}\", {name});");
        }
    }
    maker.out += "print(\"end\");\n";
    maker.out
}

impl Maker {
    fn pick(&mut self, count: usize) -> usize {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        (self.state >> 20) as usize % count
    }

    fn one_of(&mut self, texts: &[&'static str]) -> &'static str {
        texts[self.pick(texts.len())]
    }

    fn name_of(&mut self, holds: Holds) -> Option<String> {
        let fitting: Vec<String> =
            self.names.iter().filter(|(_, other)| *other == holds).map(|(name, _)| name.clone()).collect();
        (!fitting.is_empty()).then(|| fitting[self.pick(fitting.len())].clone())
    }

    fn line(&mut self, text: &str) {
        let _ = writeln!(self.out, "{:width$}{text}", "", width = self.depth * 2);
    }

    fn block(&mut self, head: &str, tail: &str, statements: usize) {
        self.line(&format!("{head} {{"));
        self.depth += 1;
        let names = self.names.len();
        for _ in 0..statements {
            self.statement();
        }
        self.names.truncate(names);
        self.depth -= 1;
        self.line(&format!("}}{tail}"));
    }

    fn new_name(&mut self, holds: Holds) -> String {
        self.made += 1;
        let name = format!("{}{}", self.one_of(&["v", "name", "Q_"]), self.made);
        self.names.push((name.clone(), holds));
        name
    }

    fn statement(&mut self) {
        let is_deep = self.depth > 3;
        match self.pick(if is_deep { 16 } else { 30 }) {
            0..=3 => {
                let holds = [Holds::Number, Holds::Text, Holds::Boolean, Holds::List, Holds::Object, Holds::Bytes];
                let holds = holds[self.pick(holds.len())];
                let value = self.value(holds, 3);
                let name = self.new_name(holds);
                let word = self.one_of(&["let", "let", "var", "const"]);
                self.line(&format!("{word} {name} = {value};"));
            }
            4 | 5 => {
                if let Some(name) = self.name_of(Holds::Number) {
                    let value = self.number(2);
                    let change = self.one_of(&["=", "+=", "-=", "|=", "^=", "&="]);
                    self.made += 1;
                    // First on a line of its own: the value can change the name, and mJS then adds to the new one.
                    self.line(&format!("let n{} = {value};", self.made));
                    self.line(&format!("{name} {change} n{}; {name} = {name} & 65535;", self.made));
                }
            }
            6 => {
                if let Some(name) = self.name_of(Holds::Text) {
                    let value = self.text(1);
                    self.line(&format!("if ({name}.length < 100) {{ {name} += {value}; }}"));
                }
            }
            7 => {
                if let Some(name) = self.name_of(Holds::List) {
                    let (value, place) = (self.number(2), self.pick(6));
                    let line = match self.pick(4) {
                        0 => format!("{name}.push({value});"),
                        1 => format!("if ({name}.length > {place}) {{ {name}[{place}] = {value}; }}"),
                        2 => format!("show({name}.splice({place}, {}), {name});", self.pick(3)),
                        _ => format!("{name}.splice({}, {}, {value}, {place});", self.pick(2), self.pick(2)),
                    };
                    self.line(&line);
                }
            }
            8 => {
                if let Some(name) = self.name_of(Holds::Object) {
                    let value = self.number(2);
                    self.made += 1;
                    // On a line of its own, for the same reason as above.
                    self.line(&format!("let n{} = {value};", self.made));
                    let value = format!("n{}", self.made);
                    let line = match self.pick(4) {
                        0 => format!("{name}.{} = {value};", self.one_of(&["a", "b", "c", "extra"])),
                        1 => format!("{name}.{}++;", self.one_of(&["a", "b", "c"])),
                        2 => format!("{name}[\"{}\"] = {value};", self.one_of(&["a", "b", "x y"])),
                        _ => format!("{name}.{} += {value};", self.one_of(&["a", "b", "c"])),
                    };
                    self.line(&line);
                }
            }
            9 => {
                if let Some(name) = self.name_of(Holds::Bytes) {
                    let value = self.number(1);
                    let place = self.pick(4);
                    self.line(&format!("{name}[{place}] = ({value}) & 0xffff;"));
                }
            }
            10..=13 => {
                let holds = [Holds::Number, Holds::Text, Holds::Boolean, Holds::List, Holds::Object, Holds::Bytes];
                let (first, second) = (holds[self.pick(holds.len())], holds[self.pick(3)]);
                let (first, second) = (self.value(first, 3), self.value(second, 3));
                self.line(&format!("show({first}, {second});"));
            }
            14 if self.in_loop => {
                let condition = self.boolean(1);
                let word = self.one_of(&["break", "continue"]);
                self.line(&format!("if ({condition}) {{ {word}; }}"));
            }
            14 if self.in_function => {
                let (condition, value) = (self.boolean(1), self.number(2));
                self.line(&format!("if ({condition}) {{ return {value}; }}"));
            }
            15 if self.pick(12) == 0 => {
                let line = self.one_of(&[
                    "nobody;",
                    "nobody();",
                    "show(1 + \"a\");",
                    "let broken = null; broken.field;",
                    "let five = 5; five();",
                    "show({} - 1);",
                    "die(\"dead\");",
                    "print({});",
                ]);
                self.line(line);
            }
            14 | 15 => {
                let value = self.value(Holds::Number, 2);
                self.line(&format!("print({value} | 0);"));
            }
            16 | 17 => {
                let condition = self.boolean(3);
                let (count, has_else) = (1 + self.pick(3), self.pick(2) == 0);
                self.block(&format!("if ({condition})"), "", count);
                if has_else {
                    self.block("else", "", count);
                }
            }
            18 | 19 => {
                let was_in_loop = std::mem::replace(&mut self.in_loop, true);
                self.made += 1;
                let (name, rounds, count) = (format!("i{}", self.made), 1 + self.pick(5), 1 + self.pick(3));
                self.block(&format!("for (let {name} = 0; {name} < {rounds}; {name}++)"), "", count);
                self.in_loop = was_in_loop;
            }
            20 => {
                let was_in_loop = std::mem::replace(&mut self.in_loop, true);
                self.made += 1;
                let (name, rounds, count) = (format!("w{}", self.made), 1 + self.pick(5), 1 + self.pick(3));
                self.line(&format!("let {name} = 0;"));
                self.block(&format!("while ({name}++ < {rounds})"), "", count);
                self.in_loop = was_in_loop;
            }
            21 => {
                // The order of a list changes there with each `splice`.
                let Some(walked) = self.name_of(Holds::Object) else { return };
                self.made += 1;
                let name = format!("k{}", self.made);
                self.line(&format!("for (let {name} in {walked}) {{ show({name}, {walked}[{name}]); }}"));
            }
            22 => {
                let Some(parent) = self.name_of(Holds::Object) else { return };
                let (field, value) = (self.one_of(&["a", "b", "extra"]), self.number(1));
                let name = self.new_name(Holds::Object);
                self.line(&format!("let {name} = Object.create({parent}); {name}.{field} = {value};"));
                self.line(&format!("show({name}.a, {name}.c, {name}.__p === {parent});"));
                // With fields of its own: on mJS one of the parent cannot be counted up.
                self.line(&format!("{name}.a = 1; {name}.b = 2; {name}.c = 3;"));
            }
            23 => {
                let (value, given) = (self.number(1), self.number(1));
                self.made += 1;
                let (name, one) = (format!("m{}", self.made), format!("q{}", self.made));
                self.names.push((one.clone(), Holds::Number));
                let result = self.number(2);
                self.names.pop();
                self.line(&format!(
                    "let {name} = {{x: {value}, m: function({one}) {{ this.x = {result}; return this; }}}};"
                ));
                self.line(&format!("show({name}.m({given}).x, {name}.m.apply({{x: 1}}, [{given}]), {name});"));
            }
            24 => {
                let (first, step, rounds) = (self.number(1), self.number(1), self.pick(12));
                self.made += 1;
                let name = format!("d{}", self.made);
                self.line(&format!("let {name} = function(n) {{"));
                self.line(&format!("  if (n <= 0) {{ return {first}; }}"));
                self.line(&format!("  let step = {step};"));
                self.line(&format!("  return ({name}(n - 1) + step + n) & 65535;"));
                self.line(&format!("}}; show({name}({rounds}));"));
            }
            25 => {
                let Some(bytes) = self.name_of(Holds::Bytes) else { return };
                self.line(&format!(
                    "show(Uint8Array({bytes}.buffer), Int16Array({bytes}.buffer), {bytes}.byteLength);"
                ));
                let kind = self.one_of(&["Uint8Array", "Int16Array"]);
                let value = self.number(1);
                self.line(&format!("{kind}({bytes}.buffer)[1] = ({value}) & 0xffff; show({bytes});"));
            }
            26 => {
                let Some(name) = self.name_of(Holds::Object) else { return };
                let (key, value) = (self.pick(40), self.number(1));
                let key = if self.pick(3) == 0 { format!("{key} / 8") } else { format!("{key} - 9") };
                self.line(&format!("{name}[{key}] = {value}; show({name}[{key}], {name});"));
            }
            27 => {
                let list = self.value(Holds::List, 2);
                self.made += 1;
                let name = format!("k{}", self.made);
                self.line(&format!("for (let {name} in {list}) {{ show({name}); }}"));
            }
            28 => {
                let (value, by) = (self.number(2), 1 + self.pick(200));
                self.line(&format!("print(({value} & 1048575) / {by}, ({value} & 1023) / -{by});"));
            }
            _ => {
                let was = (self.in_loop, self.in_function, self.names.len());
                (self.in_loop, self.in_function) = (false, true);
                self.made += 1;
                let (one, two) = (format!("p{}", self.made), format!("r{}", self.made));
                let name = format!("f{}", self.made);
                self.names.push((one.clone(), Holds::Number));
                self.names.push((two.clone(), Holds::Number));
                let is_statement = self.pick(2) == 0;
                let head = if is_statement { format!("function {name}") } else { format!("let {name} = function") };
                self.line(&format!("{head}({one}, {two}) {{"));
                self.depth += 1;
                for _ in 0..1 + self.pick(3) {
                    self.statement();
                }
                let value = self.number(2);
                self.line(&format!("return {value};"));
                self.depth -= 1;
                self.line(if is_statement { "}" } else { "};" });
                (self.in_loop, self.in_function) = (was.0, was.1);
                self.names.truncate(was.2);
                self.names.push((name, Holds::Function));
            }
        }
    }

    fn value(&mut self, holds: Holds, depth: usize) -> String {
        match holds {
            Holds::Number | Holds::Function => self.number(depth),
            Holds::Text => self.text(depth),
            Holds::Boolean => self.boolean(depth),
            Holds::List => {
                let values: Vec<String> = (0..self.pick(5)).map(|_| self.number(depth.min(1))).collect();
                format!("[{}]", values.join(", "))
            }
            Holds::Object => {
                let values = [self.number(1), self.number(1), self.number(0)];
                format!("{{a: {}, \"b\": {}, c: {}}}", values[0], values[1], values[2])
            }
            Holds::Bytes => {
                let kind =
                    self.one_of(&["Uint8Array", "Int8Array", "Uint16Array", "Int16Array", "Uint32Array", "Int32Array"]);
                format!("{kind}([1, {}, {}, 4])", self.pick(70000), self.pick(300))
            }
        }
    }

    fn number(&mut self, depth: usize) -> String {
        if depth == 0 || self.pick(4) == 0 {
            return match self.pick(6) {
                0 | 1 => self.name_of(Holds::Number).unwrap_or_else(|| "3".to_owned()),
                2 => self.one_of(&["0.5", "2.25", "0x1F", "1e3", "4294967295", "2147483648", "100000"]).to_owned(),
                _ => self.pick(20).to_string(),
            };
        }
        let (a, b) = (self.number(depth - 1), self.number(depth - 1));
        match self.pick(21) {
            0..=2 => format!("({a} + {b})"),
            3 | 4 => format!("({a} - {b})"),
            // Below 2^53, and never the zero that has a sign on mJS, nor what is no number. What is left of a division and
            // a shift have 32 bits there.
            5 => format!("(({a} & 65535) * ({b} & 65535) - 5)"),
            6 => format!("({a} / ({b} | 1) + 0)"),
            7 => format!("(({a} & 1048575) % ({b} & 1023 | 1))"),
            8 => format!("({a} {} {b})", self.one_of(&["&", "|", "^"])),
            9 => format!("(({a} & 1048575) - 9 {} {})", self.one_of(&["<<", ">>", ">>>"]), self.pick(20)),
            10 => format!("(0 - {a})"),
            11 => format!("({} ? {a} : {b})", self.boolean(depth - 1)),
            12 => match self.name_of(Holds::List) {
                Some(list) => format!("({list}.length > 2 ? {list}[1] : {a})"),
                None => format!("{}.length", self.text(depth - 1)),
            },
            13 => match self.name_of(Holds::Object) {
                Some(object) => format!("{object}{}", self.one_of(&[".a", ".b", "[\"c\"]", ".a++", ".b--"])),
                None => a,
            },
            14 | 15 => match self.name_of(Holds::Function) {
                // A loop in a loop in a function that calls another one with the same takes too long.
                Some(function) if self.depth < 2 => format!("{function}({a}, {b})"),
                Some(function) => format!("{function}.length"),
                None => b,
            },
            16 => match self.name_of(Holds::Bytes) {
                Some(bytes) => format!("{bytes}[{}]", self.pick(4)),
                None => a,
            },
            17 => format!("{}.indexOf(\"a\", {})", self.text(depth - 1), self.pick(6)),
            18 => format!("{}.indexOf({})", self.text(depth - 1), self.text(0)),
            19 => match self.name_of(Holds::Function) {
                Some(function) if self.depth < 2 => format!("{function}.apply(null, [{a}, {b}])"),
                _ => format!("(1 - {a})"),
            },
            _ => format!("parseInt(({a} & 65535).toString({0}), {0})", self.one_of(&["10", "16", "2", "36", "7"])),
        }
    }

    fn text(&mut self, depth: usize) -> String {
        if depth == 0 || self.pick(3) == 0 {
            return match self.pick(4) {
                0 | 1 => self.name_of(Holds::Text).unwrap_or_else(|| "\"abc\"".to_owned()),
                _ => self.one_of(&["\"\"", "\"a\"", "'Flipper'", "\"\\x00\\n\"", "\"a b a\"", "\"0\""]).to_owned(),
            };
        }
        let a = self.text(depth - 1);
        match self.pick(7) {
            0 | 1 => format!("({a} + {})", self.text(depth - 1)),
            2 => format!("{a}.slice({}, {})", self.pick(3), self.pick(6)),
            3 => format!("{a}.toUpperCase()"),
            4 => format!("({} & 65535).toString({})", self.number(depth - 1), self.one_of(&["10", "16", "2"])),
            5 => format!("chr({})", self.pick(256)),
            _ => format!("({} ? {a} : {})", self.boolean(depth - 1), self.text(depth - 1)),
        }
    }

    fn boolean(&mut self, depth: usize) -> String {
        if depth == 0 {
            return match self.pick(3) {
                0 => self.name_of(Holds::Boolean).unwrap_or_else(|| "true".to_owned()),
                _ => self.one_of(&["true", "false"]).to_owned(),
            };
        }
        match self.pick(6) {
            0 | 1 => {
                let compare = self.one_of(&["<", ">", "<=", ">=", "===", "!=="]);
                format!("({} {compare} {})", self.number(depth - 1), self.number(depth - 1))
            }
            2 => format!("({} === {})", self.text(depth - 1), self.text(depth - 1)),
            3 => format!("(!{})", self.boolean(depth - 1)),
            4 => format!("(!({} && {}))", self.boolean(depth - 1), self.boolean(depth - 1)),
            _ => format!("(!!({} || {}))", self.boolean(depth - 1), self.boolean(depth - 1)),
        }
    }
}
