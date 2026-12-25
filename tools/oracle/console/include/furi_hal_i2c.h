// SPDX-License-Identifier: GPL-3.0-only
// The bus of the battery's two chips. Nothing is on it here, and what they say is in device.c.
#pragma once

#include <stdbool.h>
#include <stdint.h>

typedef struct {
    int number;
} FuriHalI2cBusHandle;

static const FuriHalI2cBusHandle furi_hal_i2c_handle_power, furi_hal_i2c_handle_external;

static inline void furi_hal_i2c_acquire(const FuriHalI2cBusHandle* handle) {
    (void)handle;
}

static inline void furi_hal_i2c_release(const FuriHalI2cBusHandle* handle) {
    (void)handle;
}

static inline bool furi_hal_i2c_is_device_ready(const FuriHalI2cBusHandle* handle, uint8_t address, uint32_t timeout) {
    (void)handle;
    (void)address;
    (void)timeout;
    return false;
}
