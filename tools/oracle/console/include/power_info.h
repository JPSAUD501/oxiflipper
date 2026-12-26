// SPDX-License-Identifier: GPL-3.0-only
// What the end of furi_hal_power.c needs from its start.
#pragma once

#include <bq25896.h>
#include <bq27220.h>
#include <furi.h>
#include <furi_hal_i2c.h>
#include <furi_hal_power.h>

float furi_hal_power_get_battery_temperature_internal(FuriHalPowerIC chip);
