// SPDX-License-Identifier: GPL-3.0-only
// The one field of the Bluetooth service that Bad KB writes to. The real one comes with the screens and the radio.
#pragma once

#include <bt/bt_service/bt.h>

struct Bt {
    bool suppress_pin_screen;
};
