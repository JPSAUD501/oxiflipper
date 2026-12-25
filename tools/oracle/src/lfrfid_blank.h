// SPDX-License-Identifier: GPL-3.0-only
// Models of the two blank cards that Momentum writes. They only know what the field of the reader does.
#pragma once

#include "oracle.h"

/** Reads `t5577` or `em4305`, puts such a card in the field, and says how many words it has. */
size_t next_blank(Words* words);
/** What the card holds before it is written. */
void fill_blank(size_t word, uint32_t value);
/** What the field did, in its own cycles, and what the card has now. */
void put_blank(void);
