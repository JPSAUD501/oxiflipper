// SPDX-License-Identifier: GPL-3.0-only

//! How deep the stack goes, read from the instructions.
//!
//! A function takes stack where it starts, and calls others by their address, so both are in the code. What is not
//! there is who is called through a pointer, such as a method of a `dyn`. [`Depth::is_open`] says when there was one, and
//! what that one takes comes on top of the number.

use std::collections::{HashMap, HashSet};
use std::iter;

use serde::{Deserialize, Serialize};

use crate::built::{Function, Program};

/// What the core puts on the stack for a moment when a short call goes through its handler: 26 words, from the architecture
/// manual. Without floats it is 8, and nobody can say here when that is.
const EXCEPTION: u64 = 26 * 4;

/// How much one function takes for itself, and whom it calls.
#[derive(Default, Debug, PartialEq, Eq)]
struct Frame {
    bytes: u64,
    calls: Vec<u64>,
    /// Whom it goes on to when its own stack is already given back.
    ends_in: Vec<u64>,
    has_pointer: bool,
    /// Some of its calls go through the handler of an exception.
    has_short: bool,
    /// It moves the stack in a way that is not understood here.
    is_unclear: bool,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Depth {
    pub bytes: u64,
    /// Someone is called through a pointer on the way, or calls itself again. That is not in the number.
    pub is_open: bool,
}

/// On the way from one function to another.
#[derive(Clone, Copy)]
struct Step {
    /// From here to the other one.
    bytes: u64,
    own: u64,
    after: Option<u64>,
}

/// How deep the stack goes from each function on.
pub struct Stack {
    depths: HashMap<u64, Depth>,
    /// What the deepest way takes in each function, and where it goes from there.
    steps: HashMap<u64, (u64, Option<u64>)>,
    called: HashSet<u64>,
    frames: HashMap<u64, Frame>,
}

impl Stack {
    /// `ends` says which functions end the program, such as a panic. What comes after them is not counted.
    pub fn of(program: &Program, ends: impl Fn(&Function) -> bool) -> Self {
        let mut frames: HashMap<u64, Frame> = program
            .functions
            .iter()
            .map(|function| (function.address, Frame::read(function, &program.short_calls)))
            .collect();
        for function in program.functions.iter().filter(|function| ends(function)) {
            for frame in frames.values_mut() {
                frame.calls.retain(|call| *call != function.address);
                frame.ends_in.retain(|call| *call != function.address);
            }
        }
        let called = frames.values().flat_map(|frame| frame.calls.iter().chain(&frame.ends_in).copied()).collect();
        let mut walk = Walk {
            frames: &frames,
            order: HashMap::new(),
            open: Vec::new(),
            depths: HashMap::new(),
            steps: HashMap::new(),
        };
        for function in &program.functions {
            walk.visit(function.address);
        }
        Self { depths: walk.depths, steps: walk.steps, called, frames }
    }

    pub fn from(&self, address: u64) -> Depth {
        self.depths.get(&address).copied().unwrap_or_default()
    }

    /// The deepest way from this function on: whom it goes through, and what each of them takes for itself. One that gives
    /// its stack back before it goes on takes nothing.
    pub fn way(&self, address: u64) -> Vec<(u64, u64)> {
        let mut next = Some(address);
        iter::from_fn(|| {
            let at = next?;
            let (bytes, after) = self.steps.get(&at).copied()?;
            next = after;
            Some((at, bytes))
        })
        .collect()
    }

    /// Whether another function calls it by its address, and not only through a pointer.
    pub fn is_called(&self, address: u64) -> bool {
        self.called.contains(&address)
    }

    /// The deepest way from one function to another, without calls through a pointer. What the other one takes for itself
    /// is in it, and what it calls is not. It goes through none of `but`. None when it does not get there.
    pub fn between(&self, from: u64, to: u64, but: &[u64]) -> Option<Vec<(u64, u64)>> {
        let mut steps = but.iter().map(|address| (*address, None)).collect();
        self.reach(from, to, &mut steps)?;
        let way = iter::successors(Some(from), |at| steps.get(at).copied().flatten().and_then(|step| step.after));
        Some(way.map(|at| (at, steps.get(&at).copied().flatten().map_or(0, |step| step.own))).collect())
    }

    fn reach(&self, from: u64, to: u64, known: &mut HashMap<u64, Option<Step>>) -> Option<Step> {
        if let Some(known) = known.get(&from) {
            return *known;
        }
        let frame = self.frames.get(&from)?;
        // For one that leads back here, which adds nothing.
        known.insert(from, None);
        let step = if from == to {
            Some(Step { bytes: frame.bytes, own: frame.bytes, after: None })
        } else {
            let mut deepest = |calls: &[u64], own: u64| {
                let steps = calls.iter().filter_map(|call| {
                    Some(Step { bytes: own + self.reach(*call, to, known)?.bytes, own, after: Some(*call) })
                });
                steps.max_by_key(|step| step.bytes)
            };
            let within = deepest(&frame.calls, frame.bytes);
            within.into_iter().chain(deepest(&frame.ends_in, 0)).max_by_key(|step| step.bytes)
        };
        known.insert(from, step);
        step
    }
}

impl Depth {
    /// With the other one below it.
    pub const fn on(self, other: Self) -> Self {
        Self { bytes: self.bytes + other.bytes, is_open: self.is_open || other.is_open }
    }

    pub fn deepest(depths: impl Iterator<Item = Self>) -> Self {
        depths.reduce(Self::or).unwrap_or_default()
    }

    pub fn or(self, other: Self) -> Self {
        Self { bytes: self.bytes.max(other.bytes), is_open: self.is_open || other.is_open }
    }
}

/// Finds the functions that call one another in a circle, by Tarjan's algorithm. Each circle is walked once.
struct Walk<'a> {
    frames: &'a HashMap<u64, Frame>,
    order: HashMap<u64, usize>,
    open: Vec<u64>,
    depths: HashMap<u64, Depth>,
    steps: HashMap<u64, (u64, Option<u64>)>,
}

impl Walk<'_> {
    /// The earliest function that this one leads back to.
    fn visit(&mut self, address: u64) -> usize {
        if let Some(order) = self.order.get(&address) {
            return if self.depths.contains_key(&address) { usize::MAX } else { *order };
        }
        let Some(frame) = self.frames.get(&address) else { return usize::MAX };
        let own = self.order.len();
        self.order.insert(address, own);
        self.open.push(address);
        let mut earliest = own;
        for next in frame.calls.iter().chain(&frame.ends_in) {
            earliest = earliest.min(self.visit(*next));
        }
        if earliest == own {
            let from = self.open.iter().rposition(|open| *open == address).unwrap_or(0);
            let circle = self.open.split_off(from);
            let (depth, step) = self.depth_of(&circle);
            self.steps.extend(circle.iter().map(|address| (*address, step)));
            self.depths.extend(circle.into_iter().map(|address| (address, depth)));
        }
        earliest
    }

    /// With what the circle takes of it, and where the deepest way leaves it.
    fn depth_of(&self, circle: &[u64]) -> (Depth, (u64, Option<u64>)) {
        let frames = || circle.iter().filter_map(|address| self.frames.get(address));
        let known = |call: &u64| self.depths.get(call).map(|depth| (*depth, *call));
        let deepest =
            |calls: &mut dyn Iterator<Item = &u64>| calls.filter_map(known).max_by_key(|(depth, _)| depth.bytes);
        let own = frames().map(|frame| frame.bytes).sum();
        let within = deepest(&mut frames().flat_map(|frame| &frame.calls));
        let behind = deepest(&mut frames().flat_map(|frame| &frame.ends_in));
        let bytes = |way: Option<(Depth, u64)>| way.map_or(0, |(depth, _)| depth.bytes);
        let exception = if frames().any(|frame| frame.has_short) { EXCEPTION } else { 0 };
        // What a handler takes is gone when the function begins.
        let within = within.filter(|(depth, _)| depth.bytes >= exception);
        let inside = bytes(within).max(exception);
        let (all, step) = if bytes(behind) > own + inside {
            (bytes(behind), (0, behind.map(|(_, call)| call)))
        } else {
            (own + inside, (own, within.map(|(_, call)| call)))
        };
        let is_open = frames().any(|frame| {
            let mut calls = frame.calls.iter().chain(&frame.ends_in).filter_map(known);
            let calls_itself = frame.calls.iter().any(|to| circle.contains(to));
            frame.has_pointer || frame.is_unclear || calls_itself || calls.any(|(depth, _)| depth.is_open)
        });
        (Depth { bytes: all, is_open }, step)
    }
}

impl Frame {
    fn read(function: &Function, short_calls: &[u32]) -> Self {
        let mut frame = Self::default();
        let within = function.address..function.address + function.size;
        for (start, bytes) in &function.code {
            let mut at = 0;
            let half = |at: usize| bytes.get(at..at + 2).map(|pair| u16::from_le_bytes([pair[0], pair[1]]));
            while let Some(first) = half(at) {
                let address = start + at as u64;
                // These start an instruction of 32 bits.
                if first >= 0xe800 {
                    let Some(second) = half(at + 2) else { break };
                    frame.long(first, second, address, &within);
                    at += 4;
                } else {
                    frame.short(first, short_calls);
                    at += 2;
                }
            }
        }
        frame
    }

    fn short(&mut self, code: u16, short_calls: &[u32]) {
        match code {
            // push {..}, with the return address in the bit after the 8 registers.
            0xb400..=0xb5ff => self.bytes += 4 * u64::from((code & 0x1ff).count_ones()),
            // sub sp, #n
            0xb080..=0xb0ff => self.bytes += 4 * u64::from(code & 0x7f),
            // What firmware/src/short.rs takes for a call: svc, udf, and what is no instruction. svc 0 is none, and neither are
            // the two of udf that the compiler uses.
            0xdf01..=0xdfff | 0xde01..=0xdefd | 0xb700..=0xb8ff => {
                let number = match code {
                    0xdf00.. => code - 0xdf00,
                    0xde00.. => code - 0xde00 + 256,
                    _ => code - 0xb700 + 512,
                };
                self.has_short = true;
                match short_calls.get(usize::from(number)) {
                    Some(to) if to & 1 == 1 => self.calls.push(u64::from(to & !1)),
                    Some(to) => self.ends_in.push((*to).into()),
                    // Of a piece, whose numbers are in the firmware.
                    None => self.has_pointer = true,
                }
            }
            // blx register
            _ if code & 0xff87 == 0x4780 => self.has_pointer = true,
            // bx register, but not the return address
            _ if code & 0xff87 == 0x4700 && code != 0x4770 => self.has_pointer = true,
            // add sp, register
            _ if code & 0xff87 == 0x4485 => self.is_unclear = true,
            _ => {}
        }
    }

    fn long(&mut self, first: u16, second: u16, address: u64, own: &std::ops::Range<u64>) {
        let small = u64::from(second & 0xff);
        match (first, second) {
            // push {..} of any register
            (0xe92d, _) => self.bytes += 4 * u64::from(second.count_ones()),
            // str register, [sp, #-n]!
            (0xf84d, _) if second & 0x0f00 == 0x0d00 => self.bytes += small,
            // strd registers, [sp, #-n]!
            (0xe96d, _) => self.bytes += 4 * small,
            // vpush {..}
            (0xed2d | 0xed6d, _) if second & 0x0e00 == 0x0a00 => self.bytes += 4 * small,
            // sub sp, sp, #n in its two forms
            (0xf1ad | 0xf5ad, _) if second & 0x8f00 == 0x0d00 => {
                self.bytes +=
                    spread(u32::from(first & 0x400) << 1 | u32::from(second >> 4 & 0x700) | u32::from(second & 0xff));
            }
            (0xf2ad | 0xf6ad, _) if second & 0x8f00 == 0x0d00 => {
                self.bytes += u64::from(first & 0x400) << 1 | u64::from(second >> 4 & 0x700) | small;
            }
            // sub sp, sp, register
            (0xebad, _) if second & 0x0f00 == 0x0d00 => self.is_unclear = true,
            // bl
            (0xf000..=0xf7ff, _) if second & 0xd000 == 0xd000 => self.calls.push(target(first, second, address)),
            // b to another function
            (0xf000..=0xf7ff, _) if second & 0xd000 == 0x9000 => {
                let to = target(first, second, address);
                if !own.contains(&to) {
                    self.ends_in.push(to);
                }
            }
            _ => {}
        }
    }
}

/// Where a long branch goes.
fn target(first: u16, second: u16, address: u64) -> u64 {
    let (first, second) = (u32::from(first), u32::from(second));
    let sign = first >> 10 & 1;
    let bit = |place: u32| (second >> place & 1 ^ sign ^ 1) & 1;
    let offset = sign << 24 | bit(13) << 23 | bit(11) << 22 | (first & 0x3ff) << 12 | (second & 0x7ff) << 1;
    let offset = (offset << 7) as i32 >> 7;
    (address + 4).wrapping_add_signed(offset.into())
}

/// A number that an instruction has in 12 bits: a byte that is repeated, or eight bits at any place.
fn spread(code: u32) -> u64 {
    let byte = code & 0xff;
    let number = match code >> 8 {
        0 => byte,
        1 => byte << 16 | byte,
        2 => byte << 24 | byte << 8,
        3 => byte * 0x0101_0101,
        _ => (byte | 0x80).rotate_right(code >> 7),
    };
    number.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn function(address: u64, halves: &[u16]) -> Function {
        let bytes: Vec<u8> = halves.iter().flat_map(|half| half.to_le_bytes()).collect();
        let size = bytes.len() as u64;
        Function { name: String::new(), address, size, file: None, code: vec![(address, bytes)] }
    }

    /// The instructions and what they do are from objdump.
    #[test]
    fn every_way_to_take_stack_is_read() {
        for (halves, bytes) in [
            (&[0xb580][..], 8),              // push {r7, lr}
            (&[0xb082], 8),                  // sub sp, #8
            (&[0xe92d, 0x0f00], 16),         // stmdb sp!, {r8, r9, sl, fp}
            (&[0xf84d, 0xbd04], 4),          // str.w fp, [sp, #-4]!
            (&[0xed2d, 0x5b08], 32),         // vpush {d5-d8}
            (&[0xf5ad, 0x5d3b], 11_968),     // sub.w sp, sp, #11968
            (&[0xf2ad, 0x5d8c], 1_420),      // subw sp, sp, #1420
            (&[0xf6ad, 0x2d44], 2_628),      // subw sp, sp, #2628
            (&[0xb580, 0xb082, 0x4770], 16), // both, and bx lr
        ] {
            let frame = Frame::read(&function(0x0800_0000, halves), &[]);
            assert_eq!(frame, Frame { bytes, ..Frame::default() }, "{halves:04x?}");
        }
    }

    #[test]
    fn a_circle_is_walked_once_and_what_comes_after_the_stack_is_given_back_does_not_add() {
        let functions = vec![
            // push {r7, lr}, and bl to 0x08008fe4, as objdump has it at this address.
            function(0x0800_0bcc, &[0xb580, 0xf008, 0xfa09]),
            // sub sp, #8, and bl back to the first.
            function(0x0800_8fe4, &[0xb082, 0xf7f7, 0xfdf1]),
            // push {r7, lr}, and b.w to 0x08009b84, as objdump has it at this address.
            function(0x0800_01d2, &[0xb580, 0xf009, 0xbcd6]),
            // sub sp, #8
            function(0x0800_9b84, &[0xb082]),
        ];
        let program = Program { functions, ..Program::default() };
        let stack = Stack::of(&program, |_| false);
        assert_eq!(stack.from(0x0800_0bcc), Depth { bytes: 16, is_open: true });
        assert_eq!(stack.from(0x0800_8fe4), Depth { bytes: 16, is_open: true });
        assert_eq!(stack.from(0x0800_01d2), Depth { bytes: 8, is_open: false });
        assert_eq!(stack.way(0x0800_01d2), [(0x0800_01d2, 8)]);
        assert!(stack.is_called(0x0800_9b84) && !stack.is_called(0x0800_01d2));
        assert_eq!(stack.between(0x0800_0bcc, 0x0800_8fe4, &[]), Some(vec![(0x0800_0bcc, 8), (0x0800_8fe4, 8)]));
        assert_eq!(stack.between(0x0800_01d2, 0x0800_9b84, &[]), Some(vec![(0x0800_01d2, 0), (0x0800_9b84, 8)]));
        assert_eq!(stack.between(0x0800_0bcc, 0x0800_9b84, &[]), None);
    }

    #[test]
    fn a_short_call_takes_what_its_handler_needs_or_what_the_function_needs() {
        let functions = vec![
            // svc 1, which calls the next one.
            function(0x0800_0100, &[0xdf01]),
            // sub sp, #8, and udf 1, which goes on to the last.
            function(0x0800_0200, &[0xb082, 0xde01]),
            // sub sp, #256
            function(0x0800_0300, &[0xb0c0]),
        ];
        let mut short_calls = vec![0; 258];
        (short_calls[1], short_calls[257]) = (0x0800_0201, 0x0800_0300);
        let stack = Stack::of(&Program { functions, short_calls, ..Program::default() }, |_| false);
        assert_eq!(stack.from(0x0800_0200), Depth { bytes: 256, is_open: false });
        assert_eq!(stack.way(0x0800_0100), [(0x0800_0100, 0), (0x0800_0200, 0), (0x0800_0300, 256)]);
    }
}
