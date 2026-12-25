// SPDX-License-Identifier: GPL-3.0-only
// Stands in for the real one, which comes with the radio stack.
#pragma once

#include <furi_ble/profile_interface.h>

void furi_hal_bt_start_advertising(void);
void furi_hal_bt_stop_advertising(void);
