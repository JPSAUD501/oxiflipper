// SPDX-License-Identifier: GPL-3.0-only
// The one setting of Momentum that a library here reads. The real header comes with every screen of it.
#pragma once

#include <furi_hal_serial_types.h>

static const struct {
    FuriHalSerialId uart_nmea_channel;
} momentum_settings = {FuriHalSerialIdUsart};
