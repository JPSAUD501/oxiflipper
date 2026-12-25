// SPDX-License-Identifier: GPL-3.0-only
// Stands in for all of the Sub-GHz app, whose screens nothing here has. This is what subghz_last_settings.c takes of it.
#pragma once

#include <furi.h>
#include <furi_hal.h>
#include <flipper_format/flipper_format.h>
#include <lib/subghz/types.h>

// From views/subghz_read_raw.h.
#define SUBGHZ_RAW_THRESHOLD_MIN -90.0f
