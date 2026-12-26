// SPDX-License-Identifier: GPL-3.0-only
// Stands in for the hardware layer: the parts that the commands and the messages ask, which device.c answers.
#pragma once

#include <core/thread_list.h>
#include <furi_hal_bt.h>
#include <furi_hal_crypto.h>
#include <furi_hal_gpio.h>
#include <furi_hal_i2c.h>
#include <furi_hal_info.h>
#include <furi_hal_power.h>
#include <furi_hal_region.h>
#include <furi_hal_resources.h>
#include <furi_hal_rtc.h>
#include <furi_hal_sd.h>
#include <furi_hal_version.h>

void furi_hal_usb_lock(void);
void furi_hal_usb_unlock(void);
