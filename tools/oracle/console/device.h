// SPDX-License-Identifier: GPL-3.0-only
#pragma once

#include "../src/oracle.h"

/** Puts the card in, and starts what the commands and the messages talk to. */
void device_start(Word card);
/** Keeps something that they made the device do. */
__attribute__((format(printf, 1, 2))) void note(const char* format, ...);
/** All that they made it do. */
void device_put_did(void);
