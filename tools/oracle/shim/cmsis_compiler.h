// SPDX-License-Identifier: GPL-3.0-only
// The few names that Momentum takes from ARM's compiler header.
#pragma once

#include <stdint.h>

static inline uint32_t __get_PRIMASK(void) {
    return 0;
}

static inline uint32_t __get_IPSR(void) {
    return 0;
}

static inline uint32_t __REV(uint32_t value) {
    return __builtin_bswap32(value);
}
