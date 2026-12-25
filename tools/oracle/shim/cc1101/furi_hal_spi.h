// SPDX-License-Identifier: GPL-3.0-only
// The bus, as far as the drivers of the CC1101 see it. Acquiring it selects the chip, and releasing it lets the chip go.
#pragma once

#include <furi_hal_gpio.h>
#include <stddef.h>

typedef struct {
    const GpioPin* miso;
} FuriHalSpiBusHandle;

extern const FuriHalSpiBusHandle furi_hal_spi_bus_handle_subghz;
extern const FuriHalSpiBusHandle furi_hal_spi_bus_handle_external;
extern const FuriHalSpiBusHandle furi_hal_spi_bus_handle_external_extra;

void furi_hal_spi_bus_handle_init(const FuriHalSpiBusHandle* handle);
void furi_hal_spi_bus_handle_deinit(const FuriHalSpiBusHandle* handle);
void furi_hal_spi_acquire(const FuriHalSpiBusHandle* handle);
void furi_hal_spi_release(const FuriHalSpiBusHandle* handle);
bool furi_hal_spi_bus_trx(
    const FuriHalSpiBusHandle* handle,
    const uint8_t* tx_buffer,
    uint8_t* rx_buffer,
    size_t size,
    uint32_t timeout);
