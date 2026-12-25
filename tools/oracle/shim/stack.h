// SPDX-License-Identifier: GPL-3.0-only
// The radio stack of the second core. It sends nothing and writes down all that Momentum asks of it, one line each.
#pragma once

#include <stdint.h>

/** Adds a line of our own, for what Momentum does at the same time and does not ask of the stack. */
void stack_note(const char* format, ...) __attribute__((format(printf, 1, 2)));
void stack_forget_lines(void);
/** Puts the lines into the answer. */
void stack_put_lines(const char* key);
/** The other side writes to a characteristic. Its UUID is as in the lines. */
void stack_write(const char* uuid, const void* bytes, uint8_t size);
/** The last value of a characteristic, or NULL. */
const uint8_t* stack_value(const char* uuid, uint8_t* size);
