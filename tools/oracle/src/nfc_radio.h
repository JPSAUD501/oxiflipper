// SPDX-License-Identifier: GPL-3.0-only
// The radio that src/nfc_base.c plays for the readers and cards of ISO14443, for the families that stand on them.
#pragma once

#include "oracle.h"

#include <nfc/helpers/iso14443_crc.h>
#include <nfc/nfc.h>

struct Nfc {
    Iso14443CrcType checksum;
    /** What the card says, one word for each question. */
    Words* answers;
};
