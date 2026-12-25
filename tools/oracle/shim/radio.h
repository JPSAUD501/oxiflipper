// SPDX-License-Identifier: GPL-3.0-only
// Stands in for lib/nfc/nfc.c, between the protocols and the NFC chip, as Momentum's own nfc_mock.c does for its unit
// tests. It is one step of the program after another, without threads, and keeps what that mock drops: parity, UIDs of 4
// bytes, errors, and what the chip was told.
#pragma once

#include <nfc/nfc.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/** As much as lib/nfc/nfc.c takes. */
#define RADIO_FRAME_SIZE 256

typedef struct {
    size_t bits;
    uint8_t bytes[RADIO_FRAME_SIZE];
    /** The bit after each byte, when the protocol chose it itself. Otherwise the chip makes them odd. */
    bool has_parity;
    bool parity[RADIO_FRAME_SIZE];
    /** Only the start of a frame, which a card of ISO15693 sends in some answers. */
    bool only_start;
} RadioFrame;

/** What a reader waits for after it sent something. */
typedef enum {
    RadioAnswer,
    RadioSilence,
    RadioIncomplete,
    RadioBadFormat,
} RadioHeard;

typedef struct {
    /** `wait` is how long the reader listens for the start of an answer, in cycles of 13.56 MHz. */
    RadioHeard (*ask)(void* context, const RadioFrame* sent, uint32_t wait, RadioFrame* answer);
    /** The reader turns its field off for a moment. */
    void (*field_off)(void* context);
    void* context;
} RadioCard;

/** What is in front of the reader. nfc_start asks it until the poller stops. */
void radio_put_card(Nfc* reader, RadioCard card);

/** What the reader or the card told the chip. */
typedef struct {
    NfcTech tech;
    uint32_t guard_us;
    uint32_t poll_fc;
    uint32_t poll_poll_us;
    uint32_t listen_fc;
    uint32_t mask_fc;
} RadioSettings;

const RadioSettings* radio_settings(const Nfc* radio);

/** For a radio that plays a card after nfc_start. */
void radio_card_field(Nfc* card, bool on);
/** Returns false when the card stays silent. What the chip does by itself, before the card is selected, is done here. */
bool radio_card_hears(Nfc* card, const RadioFrame* frame, RadioFrame* answer);
