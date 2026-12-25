// SPDX-License-Identifier: GPL-3.0-only

use core::hint::black_box;

use oxiflipper_script::{Choice, Class, Fault, Function, Host, List, Member, Object, OneOf, Script, Text, Value};

type Ours<'m> = Script<'m, Device>;

pub fn call() {
    keep![Ours::new, Ours::open, Ours::read, Ours::start, Ours::run, Ours::collect, Ours::call, answer, fail];
    keep![Ours::place, Ours::subject, Ours::handle, Ours::kind, Ours::bytes, Ours::length, Ours::room];
    keep![Ours::global, Ours::module, Ours::read_as::<f64>, Ours::read_as::<i32>, Ours::read_as::<bool>];
}

fn fail(script: &mut Ours<'_>, fault: Fault) {
    script.fail(fault);
}

#[derive(Clone, Copy)]
enum Call {
    Print,
    Load,
    Setup,
    Dropped,
}

#[derive(Clone, Copy, PartialEq)]
enum Module {
    Global,
    Timer,
}

#[derive(Clone, Copy)]
enum Parity {
    Even,
    Odd,
}

impl Choice for Parity {
    const CHOICES: &'static [(&'static str, Self)] = &[("even", Self::Even), ("odd", Self::Odd)];
}

struct Device;

impl Host for Device {
    type Function = Call;
    type Class = Module;
    type Fault = ();

    const CLASSES: &'static [Class<Module, Call>] = &[
        Class {
            name: Module::Global,
            members: &[("print", Member::Function(Call::Print)), ("load", Member::Function(Call::Load))],
            dropped: None,
        },
        Class {
            name: Module::Timer,
            members: &[
                ("setup", Member::Function(Call::Setup)),
                ("ticks", Member::Number(32.768)),
                ("name", Member::Text("timer")),
            ],
            dropped: Some(Call::Dropped),
        },
    ];
}

/// What a host does with a call, with each kind of value that it can ask for and give back.
fn answer(script: &mut Ours<'_>, call: Call) {
    match result(script, call) {
        Ok(value) => script.answer(value),
        Err(fault) => script.fail(fault),
    }
}

fn result(script: &mut Ours<'_>, call: Call) -> Result<Value, Fault> {
    match call {
        Call::Print => {
            for index in 0..script.arguments().count() {
                let value: Value = script.argument(index as u8)?;
                script.show(value, &mut |bytes| {
                    black_box(bytes);
                })?;
            }
            Ok(Value::UNDEFINED)
        }
        Call::Load => script.argument::<Text>(0).map(Value::from),
        Call::Setup => {
            let speed: u32 = script.argument(0)?;
            let options: Option<Object> = script.argument(1)?;
            if let Some(options) = options {
                let OneOf(parity) = script.field::<OneOf<Parity>>(options, "parity")?;
                black_box(parity);
                script.fields(options, |script, name, value| {
                    black_box((script.text(name), value));
                    Ok(())
                })?;
            }
            black_box((speed, script.this(Module::Timer)?));
            let callback: Function = script.argument(2)?;
            let kept = script.keep(callback.into())?;
            black_box(script.kept(&kept));
            script.release(kept);
            let list: List = script.new_list()?;
            let number = script.new_number(1.5)?;
            script.append(list, number)?;
            black_box(script.element(list, 0));
            let object = script.new_object()?;
            let text = script.new_text(b"abc")?;
            script.set(object, "name", text)?;
            script.new_buffer(&[1, 2])?;
            Ok(script.new_handle(Module::Timer, 5)?.into())
        }
        Call::Dropped => Ok(Value::NULL),
    }
}
