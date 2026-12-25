// SPDX-License-Identifier: GPL-3.0-only
// A serial port of the header, and what a module reaches through it: the 5 V and a session. What Momentum does with them is
// written into the list that is open in the answer, as `[milliseconds, what, value]`.
#pragma once

#include <stddef.h>
#include <stdint.h>

// Events for worker_plan.
/** A byte came in. */
void header_hear(void* nothing, uint32_t byte);
/** The port heard noise. */
void header_noise(void* nothing, uint32_t value);

typedef struct {
    size_t size;
    uint8_t bytes[];
} Message;

/** The session says something, on a thread of its own. Nothing happens when none is open. */
void header_say(void* message, uint32_t value);

typedef struct {
    /** There is no place for one more. */
    bool refuses;
    /** After this many bytes it takes no more. */
    size_t takes;
} SessionManners;

extern SessionManners session_manners;

/** Writes that something happened now. */
void header_did(const char* what);
