// SPDX-License-Identifier: GPL-3.0-only
// One thread of Momentum and a clock that jumps from one event to the next, so that a script that waits for an hour is
// over at once, and always in the same way.
#pragma once

#include <stdint.h>

typedef void (*Event)(void* context, uint32_t value);

/** Milliseconds since the thread began. */
uint32_t worker_now(void);
/** The events have to come in the order in which they happen. */
void worker_plan(uint32_t at, Event event, void* context, uint32_t value);
/** Does something on a second thread, after what it does already. It can wait for a semaphore while the worker goes on. */
void worker_aside(Event event, void* context, uint32_t value);
/** Forgets the second thread, wherever it is. */
void worker_end_aside(void);
/** Runs the thread that was started last until it ends. When it waits and nothing is planned any more, it gets these
    flags, or this message from its queue. */
void worker_run(uint32_t last_flags);
/** An event after which nothing that is planned happens, for a thread that would go on for ever. */
void worker_end(void* context, uint32_t value);
