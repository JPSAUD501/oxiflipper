// SPDX-License-Identifier: GPL-3.0-only
// What the files of settings name of a device and the rest of the oracle does without. The Makefile puts this before each
// of them.
#pragma once

#include <furi_hal_resources.h>

#include <stdbool.h>
#include <stdint.h>

bool furi_hal_is_normal_boot(void);
uint32_t LL_FLASH_GetUDN(void);
