// SPDX-License-Identifier: GPL-3.0-only
// Models of an iButton and of its reader, which the 1-Wire bus of shim/wire.h connects to Momentum.
#pragma once

#include "oracle.h"

#define ROM_SIZE 8

/** Reads `KIND ROM [MEMORY]`, and puts that key on the bus. A memory that is not given is all zeros. */
void next_key(Words* words);
/** What it has now. */
void put_key(const char* name);

/** Lets a reader do what the words say, and writes what it hears. */
void put_reader_talk(Words* words);

/** Lets a reader do slots that somebody else worked out, and writes what it saw in each, and the key after them. */
void put_slots(Words* words);
