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
    Choice, Class, ClassId, Classes, Device, Event, Fault, File, Function, List, Loaded, Member, Object, OneOf, Reading, Script, Text,
    TypeScript, Value, Values,
};

#[derive(Clone, Copy)]
enum Parity {
    Even,
    Odd,
}

impl Choice for Parity {
    const CHOICES: &'static [(&'static str, Self)] = &[("even", Self::Even), ("odd", Self::Odd)];
}

static GLOBAL: &[Class] =
    &[Class { name: "global", members: &[("print", Member::Function), ("load", Member::Function)], is_owned: false }];

static DEVICE: Device = Device { random: || 4, now: || None, ahead: |_| 0 };

static TIMER: &[Class] = &[Class {
    name: "timer",
    members: &[("setup", Member::Function), ("ticks", Member::Number(32.768)), ("name", Member::Text("timer"))],
    is_owned: true,
}];

fn answer(values: &mut dyn Values, timer: ClassId, class: ClassId, item: u8) -> Result<Value, Fault> {
    if class == timer {
        let speed: u32 = values.argument(0)?;
        let options: Option<Object> = values.argument(1)?;
        if let Some(options) = options {
            let OneOf(parity) = values.field::<OneOf<Parity>>(options, "parity")?;
            black_box(parity);
            let mut fields = values.fields(options);
            while let Some((name, value)) = values.next_field(&mut fields)? {
                black_box((values.text(name), value));
            }
        }
        black_box((speed, values.this(timer)?));
        let callback: Function = values.argument(2)?;
        let kept = values.keep(callback.into())?;
        black_box(values.kept(&kept));
        values.release(kept);
        let list: List = values.new_list()?;
        let number = values.new_number(1.5)?;
        values.append(list, number)?;
        black_box((values.element(list, 0), values.length(list)));
        let object = values.new_object()?;
        let text = values.new_text(b"abc")?;
        values.set(object, "name", text)?;
        values.new_buffer(&[1, 2])?;
        return Ok(values.new_handle(timer, 5)?.into());
    }
    if item == 1 {
        return values.argument::<Text>(0).map(Value::from);
    }
    let mut index = 0;
    while let Some(value) = values.given(index) {
        values.show(value, &mut |bytes| {
            black_box(bytes);
        })?;
        index += 1;
    }
    Ok(Value::UNDEFINED)
}

#[inline(never)]
fn run(memory: &mut [u8], scratch: &mut [u8], source: &[u8]) -> Option<()> {
    let classes = Classes::new(GLOBAL);
    classes.use_device(&DEVICE);
    let timer = classes.register(TIMER)?;
    let mut script = Script::new(memory, &classes).ok()?;
    let values = script.values()?;
    let global = values.global();
    black_box(values.set(global, "timer", timer.into())).ok();
    while !script.ready_to_read() {
        script.run(black_box(1000));
    }
    let mut file = File::<TypeScript>::open(script.pause(), b"main.ts", scratch, black_box(None))?;
    loop {
        match file.read(black_box(1000)) {
            Reading::Paused => {}
            Reading::Page(at) => file.give(source.get(at as usize..).unwrap_or_default()),
            Reading::Done => break,
        }
    }
    let mut script = Script::resume(file.close(), &classes)?;
    black_box(script.start());
    loop {
        match script.run(black_box(1000)) {
            Event::Call(call, class, item) => match answer(script.values()?, timer, class, item) {
                Ok(value) => {
                    script.answer(call, value);
                }
                Err(fault) => {
                    script.park(call);
                    if script.promise(call) {
                        script.settle(call, Err(fault)).ok()?;
                    }
                }
            },
            Event::Returned(call, value) => {
                black_box(call);
                let function = script.values()?.read_as(value)?;
                if !script.room_for(black_box(100), 2).ok()? {
                    script.run(black_box(1000));
                }
                script.call(function, Value::NULL, &[value]).ok()?;
            }
            Event::Failed(fault) => {
                black_box((fault, fault.error(), script.subject(), script.thrown()));
                let mut index = 0;
                while let Some(place) = script.place(index) {
                    black_box(place);
                    index += 1;
                }
                return None;
            }
            Event::Dropped(..) => script.collect(),
            Event::Left(call) => {
                black_box(call);
                script.end(Fault::Busy);
            }
            Event::Paused { .. } => {}
            Event::Needs(part) => {
                script.offer(part, black_box(false));
                script.room_for_part(black_box(1000)).ok()??.copy_from_slice(black_box(&[0; 1000]));
                script.start_part(part);
            }
            Event::NeedsCode(_) => classes.bring(black_box(Loaded::default())),
            Event::Idle => return Some(()),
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
