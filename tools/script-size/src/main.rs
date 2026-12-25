// SPDX-License-Identifier: GPL-3.0-only

//! Calls everything that the script engine has for a host, so that the linker keeps all of it. It is only measured, and
//! never runs. When the firmware runs scripts, the firmware is what to measure, and this can go.
//!
//! ```sh
//! export RUSTFLAGS="-C link-arg=--entry=_start -C target-cpu=cortex-m4"
//! cargo build --locked --release --manifest-path tools/script-size/Cargo.toml --target-dir target/script-size \
//!     --target thumbv7em-none-eabihf
//! size -A target/script-size/thumbv7em-none-eabihf/release/script-size    # .text and .rodata
//! ```

#![no_std]
#![no_main]

use core::hint::black_box;
use core::panic::PanicInfo;

use oxiflipper_script::{
    Choice, Class, Event, Fault, Function, Host, List, Member, Object, OneOf, Reading, Script, Text, Value,
};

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

fn answer(script: &mut Script<Device>, call: Call) -> Result<Value, Fault> {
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
                let mut fields = script.fields(options);
                while let Some((name, value)) = script.next_field(&mut fields)? {
                    black_box((script.text(name), value));
                }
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

#[inline(never)]
fn run(memory: &mut [u8], scratch: &mut [u8], file: &[u8]) {
    let Ok(mut script) = Script::<Device>::new(memory) else { return };
    let timer = script.module(Module::Timer);
    let global = script.global();
    black_box(script.set(global, "timer", timer)).ok();
    let Ok(mut reader) = script.open(b"main.js", scratch, black_box(None)) else { return };
    loop {
        match script.read(&mut reader, black_box(1000)) {
            Reading::Paused => {}
            Reading::Page(at) => reader.give(file.get(at as usize..).unwrap_or_default()),
            Reading::Done => break,
        }
    }
    script.start(reader);
    loop {
        match script.run(black_box(1000)) {
            Event::Call(call) => match answer(&mut script, call) {
                Ok(value) => script.answer(value),
                Err(fault) => script.fail(fault),
            },
            Event::Returned(value) => {
                if let Some(function) = script.read_as(value) {
                    script.call(function, Value::NULL, &[value]);
                }
            }
            Event::Failed(failure) => {
                black_box((failure, script.subject()));
                let mut index = 0;
                while let Some(place) = script.place(index) {
                    black_box(place);
                    index += 1;
                }
                return;
            }
            Event::Dropped(..) => script.collect(),
            Event::Paused => {}
            Event::Idle => return,
        }
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

// SAFETY: this program has no other function with that name, and nothing calls this one.
#[unsafe(no_mangle)]
extern "C" fn _start() -> ! {
    let mut memory = [0; 4096];
    let mut scratch = [0; 4096];
    run(black_box(&mut memory), black_box(&mut scratch), black_box(b"print(1)"));
    loop {}
}
