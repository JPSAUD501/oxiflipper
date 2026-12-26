// SPDX-License-Identifier: GPL-3.0-only
// Stands in for the hardware layer. A library that calls something else of it does not compile, and that is wanted: each
// call has to be looked at.
#pragma once

#include <furi_hal_bt.h>
#include <furi_hal_cortex.h>
#include <furi_hal_crypto.h>
#include <furi_hal_gpio.h>
#include <furi_hal_ibutton.h>
#include <furi_hal_infrared.h>
#include <furi_hal_random.h>
#include <furi_hal_rfid.h>
#include <furi_hal_rtc.h>
#include <furi_hal_serial.h>
#include <furi_hal_serial_control.h>
#include <furi_hal_subghz.h>
#include <furi_hal_usb.h>
#include <furi_hal_usb_ccid.h>
#include <furi_hal_usb_hid.h>
#include <furi_hal_usb_hid_u2f.h>
#include <furi_hal_version.h>
