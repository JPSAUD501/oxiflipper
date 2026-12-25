// SPDX-License-Identifier: GPL-3.0-only
// A pin with a name, so that what is written to it can be read in an answer.
#pragma once

#include <stdbool.h>
#include <stdint.h>

typedef struct GpioPin {
    const char* name;
} GpioPin;

typedef enum {
    GpioModeInput,
    GpioModeOutputPushPull,
    GpioModeAnalog,
} GpioMode;

typedef enum {
    GpioPullNo,
    GpioPullUp,
    GpioPullDown,
} GpioPull;

typedef enum {
    GpioSpeedLow,
    GpioSpeedVeryHigh,
} GpioSpeed;

void furi_hal_gpio_init_simple(const GpioPin* pin, GpioMode mode);
void furi_hal_gpio_init(const GpioPin* pin, GpioMode mode, GpioPull pull, GpioSpeed speed);
void furi_hal_gpio_write(const GpioPin* pin, bool state);
bool furi_hal_gpio_read(const GpioPin* pin);
