// SPDX-License-Identifier: GPL-3.0-only
// What the files that answer about NFC share.
#pragma once

#include "oracle.h"

#include <nfc/nfc_device.h>

/** The card, the file that saves it, and if that one opens as the same card. */
void put_device(NfcDevice* device);
/** Reads a file from the request. Returns NULL when it holds no card. */
NfcDevice* next_device(Words* words);

/** Conversations between a reader and a card. Returns false for a question that is not about them. */
bool answer_nfc_talk(const char* question, Words* words);
