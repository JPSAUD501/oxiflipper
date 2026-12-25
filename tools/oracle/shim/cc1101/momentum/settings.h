// SPDX-License-Identifier: GPL-3.0-only
// Which pin selects the module on the header, from the settings of Momentum.
#pragma once

typedef enum {
    SpiDefault,
    SpiExtra,
} SpiHandle;

typedef struct {
    SpiHandle spi_cc1101_handle;
    SpiHandle spi_nrf24_handle;
} MomentumSettings;

extern MomentumSettings momentum_settings;
