// SPDX-License-Identifier: GPL-3.0-only
// The two pins that Momentum moves by hand while it counts microseconds: the 1-Wire bus of an iButton, and the field of
// the RFID reader. Their time only passes when Momentum waits or looks at the clock.
#pragma once

#include <stdbool.h>
#include <stdint.h>

/** As fine as Momentum sees time while it waits for a pin: it looks at the clock about this often. */
#define WIRE_TICKS_IN_A_MICROSECOND 4

/** What is at the other end of the bus. It is asked in each tick whether it pulls the wire down, and hears whether
    Momentum does. */
typedef bool (*WireOther)(void* context, uint32_t now, bool flipper_pulls);

void wire_connect(WireOther other, void* context);
void wire_wait_ticks(uint32_t ticks);

/** What the field of the reader did since it was turned on: how long it was on (positive) or off (negative), in
    microseconds. */
typedef void (*FieldChange)(void* context, int32_t microseconds);

void field_connect(FieldChange change, void* context);
