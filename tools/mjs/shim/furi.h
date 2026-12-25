// SPDX-License-Identifier: GPL-3.0-only
// What mJS takes from the Flipper's system, on a computer.
#pragma once

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define UNUSED(x) (void)(x)
#define furi_crash(...) abort()
#define furi_check(x, ...) \
    do {                   \
        if(!(x)) abort();  \
    } while(0)
#define furi_assert(x, ...) furi_check(x)

// From newlib, which printf_tiny is written for.
#define _ATTRIBUTE(attributes) __attribute__(attributes)
