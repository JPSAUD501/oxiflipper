// SPDX-License-Identifier: GPL-3.0-only
// Stands in for the real one, which comes with the radio stack.
#pragma once

#include <ble_glue.h>
#include <stdbool.h>

bool furi_hal_bt_is_alive(void);
float furi_hal_bt_get_rssi(void);
