// SPDX-License-Identifier: GPL-3.0-only
// The pins, as far as the commands use them. The real one comes with all of the chip.
#pragma once

#include <stdbool.h>
#include <stdint.h>

typedef struct GpioPin {
    /** Which one it is, in the list of areas.c. */
    uint8_t port;
    uint8_t pin;
} GpioPin;

typedef enum {
    GpioModeInput,
    GpioModeOutputPushPull,
} GpioMode;

typedef enum {
    GpioPullNo,
} GpioPull;

typedef enum {
    GpioSpeedLow,
} GpioSpeed;

#define LL_GPIO_MODE_INPUT  0
#define LL_GPIO_MODE_OUTPUT 1

uint32_t LL_GPIO_GetPinMode(uint8_t port, uint8_t pin);
void furi_hal_gpio_init_simple(const GpioPin* pin, GpioMode mode);
void furi_hal_gpio_init(const GpioPin* pin, GpioMode mode, GpioPull pull, GpioSpeed speed);
void furi_hal_gpio_write(const GpioPin* pin, bool high);
bool furi_hal_gpio_read(const GpioPin* pin);
