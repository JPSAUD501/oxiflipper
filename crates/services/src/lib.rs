// SPDX-License-Identifier: GPL-3.0-only

//! What the device goes on with while nobody looks. Time comes in as a value, and what to do comes out. The drivers in
//! `firmware` carry it out. Nothing here has words for a person: those belong to the screens.

#![no_std]
#![forbid(unsafe_code)]

pub mod colors;
