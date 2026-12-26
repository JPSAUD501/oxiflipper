// SPDX-License-Identifier: GPL-3.0-only
// The only pin that a library names here, and the lights that a notification can name.
#pragma once

#include <furi_hal_gpio.h>

extern const GpioPin gpio_ibutton;

typedef enum {
    LightRed = 1,
    LightGreen = 2,
    LightBlue = 4,
    LightBacklight = 8,
} Light;
