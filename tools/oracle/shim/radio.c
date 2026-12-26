// SPDX-License-Identifier: GPL-3.0-only
#include "radio.h"

#include <furi.h>
#include <nfc/helpers/felica_crc.h>
#include <nfc/helpers/iso14443_crc.h>

#include "../src/oracle.h"

// What the chip answers by itself while nobody has selected the card (furi_hal_nfc_iso14443a.c, furi_hal_nfc_felica.c).
typedef struct {
    uint8_t uid[7];
    uint8_t uid_size;
    uint8_t atqa[2];
    uint8_t sak;
    uint8_t felica_ids[16];
    uint8_t felica_system[2];
} ChipMemory;

typedef enum {
    ChipSense,
    ChipFirstPart,
    ChipSecondPart,
    ChipSelected,
} ChipState;

struct Nfc {
    NfcMode mode;
    RadioSettings settings;
    NfcEventCallback callback;
    void* context;
    RadioCard card;
    ChipMemory memory;
    ChipState state;
    RadioFrame* answer;
    bool answered;
};

Nfc* nfc_alloc(void) {
    return calloc(1, sizeof(Nfc));
}

void nfc_free(Nfc* radio) {
    free(radio);
}

void nfc_config(Nfc* radio, NfcMode mode, NfcTech tech) {
    radio->mode = mode;
    radio->settings.tech = tech;
}

void nfc_set_fdt_poll_fc(Nfc* radio, uint32_t cycles) {
    radio->settings.poll_fc = cycles;
}

void nfc_set_fdt_listen_fc(Nfc* radio, uint32_t cycles) {
    radio->settings.listen_fc = cycles;
}

void nfc_set_mask_receive_time_fc(Nfc* radio, uint32_t cycles) {
    radio->settings.mask_fc = cycles;
}

void nfc_set_fdt_poll_poll_us(Nfc* radio, uint32_t microseconds) {
    radio->settings.poll_poll_us = microseconds;
}

void nfc_set_guard_time_us(Nfc* radio, uint32_t microseconds) {
    radio->settings.guard_us = microseconds;
}

const RadioSettings* radio_settings(const Nfc* radio) {
    return &radio->settings;
}

void radio_put_card(Nfc* reader, RadioCard card) {
    reader->card = card;
}

// The reader. Its worker is nfc_worker_poller of lib/nfc/nfc.c.
void nfc_start(Nfc* radio, NfcEventCallback callback, void* context) {
    radio->callback = callback;
    radio->context = context;
    if(radio->mode == NfcModeListener) return;

    while(true) {
        NfcEvent event = {.type = NfcEventTypePollerReady};
        NfcCommand command = callback(event, context);
        if(command == NfcCommandStop) break;
        if(command == NfcCommandReset) {
            radio->card.field_off(radio->card.context);
            furi_delay_ms(100);
        }
    }
    radio->card.field_off(radio->card.context);
}

void nfc_stop(Nfc* radio) {
    UNUSED(radio);
}

static void to_frame(const BitBuffer* buffer, bool with_parity, RadioFrame* frame) {
    size_t size = bit_buffer_get_size_bytes(buffer);
    furi_check(size <= RADIO_FRAME_SIZE);
    *frame = (RadioFrame){.bits = bit_buffer_get_size(buffer)};
    memcpy(frame->bytes, bit_buffer_get_data(buffer), size);
    // A piece of a byte has no parity.
    frame->has_parity = with_parity && frame->bits % 8 == 0;
    for(size_t i = 0; frame->has_parity && i < size; i++) {
        frame->parity[i] = bit_buffer_get_parity(buffer)[i / 8] >> (i % 8) & 1;
    }
}

static bool odd_parity(uint8_t byte) {
    return !__builtin_parity(byte);
}

static NfcError ask(Nfc* reader, const RadioFrame* sent, BitBuffer* heard, uint32_t wait, bool keep_parity) {
    RadioFrame answer = {0};
    switch(reader->card.ask(reader->card.context, sent, wait, &answer)) {
    case RadioSilence:
        return NfcErrorTimeout;
    case RadioIncomplete:
        return NfcErrorIncompleteFrame;
    case RadioBadFormat:
        return NfcErrorDataFormat;
    case RadioAnswer:
        break;
    }
    if(!keep_parity || answer.bits <= 8) {
        bit_buffer_copy_bits(heard, answer.bytes, answer.bits);
        return NfcErrorNone;
    }
    if(answer.bits % 8) return NfcErrorDataFormat;
    bit_buffer_set_size(heard, answer.bits);
    for(size_t i = 0; i < answer.bits / 8; i++) {
        bool parity = answer.has_parity ? answer.parity[i] : odd_parity(answer.bytes[i]);
        bit_buffer_set_byte_with_parity(heard, i, answer.bytes[i], parity);
    }
    return NfcErrorNone;
}

NfcError nfc_poller_trx(Nfc* radio, const BitBuffer* tx, BitBuffer* rx, uint32_t wait) {
    RadioFrame sent;
    to_frame(tx, false, &sent);
    return ask(radio, &sent, rx, wait, false);
}

NfcError nfc_iso14443a_poller_trx_sdd_frame(Nfc* radio, const BitBuffer* tx, BitBuffer* rx, uint32_t wait) {
    return nfc_poller_trx(radio, tx, rx, wait);
}

NfcError nfc_iso14443a_poller_trx_custom_parity(
    Nfc* radio,
    const BitBuffer* tx,
    BitBuffer* rx,
    uint32_t wait) {
    RadioFrame sent;
    to_frame(tx, true, &sent);
    return ask(radio, &sent, rx, wait, true);
}

NfcError nfc_iso14443a_poller_trx_short_frame(
    Nfc* radio,
    NfcIso14443aShortFrame frame,
    BitBuffer* rx,
    uint32_t wait) {
    RadioFrame sent = {.bits = 7, .bytes = {frame == NfcIso14443aShortFrameAllReqa ? 0x52 : 0x26}};
    return ask(radio, &sent, rx, wait, false);
}

// The card.
NfcError nfc_iso14443a_listener_set_col_res_data(
    Nfc* radio,
    uint8_t* uid,
    uint8_t uid_size,
    uint8_t* atqa,
    uint8_t sak) {
    furi_check(uid_size <= sizeof(radio->memory.uid));
    memcpy(radio->memory.uid, uid, uid_size);
    // The chip has a UID of 4 bytes, or else of 7.
    radio->memory.uid_size = uid_size == 4 ? 4 : 7;
    memcpy(radio->memory.atqa, atqa, sizeof(radio->memory.atqa));
    radio->memory.sak = sak & ~0x04;
    return NfcErrorNone;
}

NfcError nfc_felica_listener_set_sensf_res_data(
    Nfc* radio,
    const uint8_t* idm,
    const uint8_t idm_size,
    const uint8_t* pmm,
    const uint8_t pmm_size,
    const uint16_t system_code) {
    furi_check(idm_size == 8 && pmm_size == 8);
    memcpy(radio->memory.felica_ids, idm, 8);
    memcpy(radio->memory.felica_ids + 8, pmm, 8);
    memcpy(radio->memory.felica_system, &system_code, sizeof(system_code));
    return NfcErrorNone;
}

static void answer_with(Nfc* radio, const RadioFrame* frame) {
    furi_check(!radio->answered, "two answers to one frame");
    *radio->answer = *frame;
    radio->answered = true;
}

NfcError nfc_listener_tx(Nfc* radio, const BitBuffer* tx) {
    RadioFrame frame;
    to_frame(tx, false, &frame);
    answer_with(radio, &frame);
    return NfcErrorNone;
}

NfcError nfc_iso14443a_listener_tx_custom_parity(Nfc* radio, const BitBuffer* tx) {
    RadioFrame frame;
    to_frame(tx, true, &frame);
    answer_with(radio, &frame);
    return NfcErrorNone;
}

NfcError nfc_iso15693_listener_tx_sof(Nfc* radio) {
    answer_with(radio, &(RadioFrame){.only_start = true});
    return NfcErrorNone;
}

// They choose the moment of an answer, and the oracle has no such moments.
void nfc_felica_listener_timer_anticol_start(Nfc* radio, uint8_t slot) {
    UNUSED(radio);
    UNUSED(slot);
}

void nfc_felica_listener_timer_anticol_stop(Nfc* radio) {
    UNUSED(radio);
}

static NfcCommand tell(Nfc* card, NfcEventType type, BitBuffer* buffer) {
    NfcEvent event = {.type = type, .data = {.buffer = buffer}};
    return card->callback(event, card->context);
}

void radio_card_field(Nfc* card, bool on) {
    tell(card, on ? NfcEventTypeFieldOn : NfcEventTypeFieldOff, NULL);
    card->state = ChipSense;
}

static void chip_says(Nfc* card, const uint8_t* bytes, size_t size, bool with_crc) {
    BitBuffer* buffer = bit_buffer_alloc(RADIO_FRAME_SIZE);
    bit_buffer_copy_bytes(buffer, bytes, size);
    if(with_crc) iso14443_crc_append(Iso14443CrcTypeA, buffer);
    nfc_listener_tx(card, buffer);
}

static void be_selected(Nfc* card) {
    card->state = ChipSelected;
    tell(card, NfcEventTypeListenerActivated, NULL);
}

// One of the two parts that a UID of 7 bytes is read in, or the only one of 4 bytes.
static void part_of_uid(const ChipMemory* memory, bool first, uint8_t part[5]) {
    if(memory->uid_size == 4) {
        memcpy(part, memory->uid, 4);
    } else if(first) {
        part[0] = 0x88;
        memcpy(part + 1, memory->uid, 3);
    } else {
        memcpy(part, memory->uid + 3, 4);
    }
    part[4] = part[0] ^ part[1] ^ part[2] ^ part[3];
}

static void chip_hears_iso14443a(Nfc* card, const RadioFrame* frame) {
    const ChipMemory* memory = &card->memory;
    if(frame->bits == 7 && (frame->bytes[0] == 0x26 || frame->bytes[0] == 0x52)) {
        // A card in the middle of being chosen goes back instead.
        if(card->state != ChipSense) {
            card->state = ChipSense;
            return;
        }
        card->state = ChipFirstPart;
        chip_says(card, memory->atqa, sizeof(memory->atqa), false);
        return;
    }

    bool first = card->state == ChipFirstPart;
    uint8_t part[5];
    part_of_uid(memory, first, part);
    if(card->state != ChipSense && frame->bytes[0] == (first ? 0x93 : 0x95)) {
        if(frame->bits == 16 && frame->bytes[1] == 0x20) {
            chip_says(card, part, sizeof(part), false);
            return;
        }
        if(frame->bits == 72 && frame->bytes[1] == 0x70 &&
           memcmp(&frame->bytes[2], part, sizeof(part)) == 0) {
            bool last = !first || memory->uid_size == 4;
            uint8_t sak = last ? memory->sak : 0x04;
            chip_says(card, &sak, 1, true);
            if(last) {
                be_selected(card);
            } else {
                card->state = ChipSecondPart;
            }
            return;
        }
        if(frame->bits > 16 && frame->bytes[1] != 0x70) {
            refuse("this model of the chip does not know a UID that is asked for in pieces");
        }
    }
    card->state = ChipSense;
}

static void chip_hears_felica(Nfc* card, const RadioFrame* frame) {
    const ChipMemory* memory = &card->memory;
    BitBuffer* buffer = bit_buffer_alloc(RADIO_FRAME_SIZE);
    bit_buffer_copy_bits(buffer, frame->bytes, frame->bits);
    // Length, polling, system code, what else is asked, slots, and the CRC.
    if(frame->bits != 64 || frame->bytes[0] != 6 || frame->bytes[1] != 0) return;
    if(!felica_crc_check(buffer)) return;
    for(size_t i = 0; i < sizeof(memory->felica_system); i++) {
        if(frame->bytes[2 + i] != 0xFF && frame->bytes[2 + i] != memory->felica_system[i]) return;
    }

    bit_buffer_reset(buffer);
    uint8_t asked = frame->bytes[4];
    bool more = asked == 1 || asked == 2;
    bit_buffer_append_byte(buffer, 18 + (more ? 2 : 0));
    bit_buffer_append_byte(buffer, 0x01);
    bit_buffer_append_bytes(buffer, memory->felica_ids, sizeof(memory->felica_ids));
    if(asked == 1) bit_buffer_append_bytes(buffer, memory->felica_system, sizeof(memory->felica_system));
    if(asked == 2) bit_buffer_append_bytes(buffer, (const uint8_t[]){0x00, 0x83}, 2);
    felica_crc_append(buffer);
    nfc_listener_tx(card, buffer);
    be_selected(card);
}

bool radio_card_hears(Nfc* card, const RadioFrame* frame, RadioFrame* answer) {
    card->answer = answer;
    card->answered = false;
    if(card->state != ChipSelected && card->settings.tech == NfcTechIso14443a) {
        chip_hears_iso14443a(card, frame);
        return card->answered;
    }
    if(card->state != ChipSelected && card->settings.tech == NfcTechFelica) {
        chip_hears_felica(card, frame);
        return card->answered;
    }

    // The chip gives the protocols the bytes without the parity.
    BitBuffer* buffer = bit_buffer_alloc(RADIO_FRAME_SIZE);
    bit_buffer_copy_bits(buffer, frame->bytes, frame->bits);
    if(tell(card, NfcEventTypeRxEnd, buffer) == NfcCommandSleep) card->state = ChipSense;
    return card->answered;
}
