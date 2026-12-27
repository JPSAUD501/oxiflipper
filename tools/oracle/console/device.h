// SPDX-License-Identifier: GPL-3.0-only
#pragma once

#include "../src/oracle.h"

/** Puts the card in, and starts what the commands and the messages talk to. */
void device_start(Word card);
/** What they made the device do. */
void device_put_did(void);
