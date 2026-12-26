// SPDX-License-Identifier: GPL-3.0-only
// For the driver of the NFC chip, which moves pins itself. Its pins and its bus are in src/nfc_chip.c.
#pragma once

#include <furi.h>
#include <stdbool.h>
#include <stdint.h>

typedef struct GpioPin {
    void* port;
    uint32_t pin;
} GpioPin;

typedef void (*GpioExtiCallback)(void* context);

typedef enum {
    GpioModeAnalog,
    GpioModeInterruptRise,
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

void furi_hal_gpio_init(const GpioPin* pin, GpioMode mode, GpioPull pull, GpioSpeed speed);
void furi_hal_gpio_write(const GpioPin* pin, bool level);
bool furi_hal_gpio_read_port_pin(void* port, uint32_t pin);
void furi_hal_gpio_add_int_callback(const GpioPin* pin, GpioExtiCallback callback, void* context);
void furi_hal_gpio_enable_int_callback(const GpioPin* pin);
void furi_hal_gpio_remove_int_callback(const GpioPin* pin);
