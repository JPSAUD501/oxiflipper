// SPDX-License-Identifier: GPL-3.0-only
// Only what the libraries use of it. The real one comes with all of the chip.
#pragma once

#include <stdbool.h>
#include <stdint.h>

typedef struct GpioPin {
    uint8_t unused;
} GpioPin;

typedef enum {
    GpioModeOutputOpenDrain,
    GpioModeInterruptRiseFall,
    GpioModeAnalog,
} GpioMode;

typedef enum {
    GpioPullNo,
} GpioPull;

typedef enum {
    GpioSpeedLow,
} GpioSpeed;

typedef void (*GpioExtiCallback)(void* context);

void furi_hal_gpio_init(const GpioPin* pin, GpioMode mode, GpioPull pull, GpioSpeed speed);
void furi_hal_gpio_write(const GpioPin* pin, bool high);
bool furi_hal_gpio_read(const GpioPin* pin);
void furi_hal_gpio_add_int_callback(const GpioPin* pin, GpioExtiCallback callback, void* context);
void furi_hal_gpio_remove_int_callback(const GpioPin* pin);
void furi_hal_gpio_enable_int_callback(const GpioPin* pin);
void furi_hal_gpio_disable_int_callback(const GpioPin* pin);
