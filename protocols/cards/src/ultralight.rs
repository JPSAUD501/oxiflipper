// SPDX-License-Identifier: GPL-3.0-only

//! Tickets and tags that are a MIFARE Ultralight or an NTAG. The reader reads every page of them, so nothing has to be
//! chosen.

pub mod all_in_one;
pub mod sonicare;
pub mod trt;
pub mod ventra;
