// SPDX-License-Identifier: GPL-3.0-only
// The few names that Momentum takes from ARM's headers.
#pragma once

#include <stdint.h>

static inline uint32_t __get_PRIMASK(void) {
    return 0;
}

static inline uint32_t __get_IPSR(void) {
    return 0;
}

// The counter of the processor's cycles.
typedef struct {
    uint32_t CYCCNT;
} Cycles;

uint32_t cycles_now(void);
#define DWT (&(Cycles){cycles_now()})

static inline uint32_t __REV(uint32_t value) {
    return __builtin_bswap32(value);
}
