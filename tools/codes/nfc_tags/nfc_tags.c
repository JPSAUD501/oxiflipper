// SPDX-License-Identifier: GPL-3.0-only
// Asks NFC Maker of Momentum for a whole tag, over the shim of the oracle. record.py cuts cut.h out of its source.
//
//     nfc_tags TAG BYTES
//
// A tag is the name of one in its `Card`, and the bytes are what it puts from page 4 of an NTAG on, in hex. The answer is
// the file that Momentum saves.

#include <furi.h>
#include <furi_hal_random.h>
#include <nfc/nfc_device.h>
#include <nfc/protocols/slix/slix.h>
#include <nfc/protocols/type_4_tag/type_4_tag.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>

#include "../../oracle/src/oracle.h"

typedef struct {
    NfcDevice* nfc_device;
    uint8_t* ndef_buffer;
    size_t ndef_size;
} NfcMaker;

#include "cut.h"

#define SAVED_PATH "/ext/out.nfc"

// What the shim says to the oracle.

void refuse(const char* format, ...) {
    va_list args;
    va_start(args, format);
    vfprintf(stderr, format, args);
    va_end(args);
    exit(1);
}

_Noreturn void oracle_crash(const char* what, const char* file, int line) {
    refuse("%s at %s:%d\n", what, file, line);
}

void oracle_assert(const char* file, int line) {
    refuse("assert at %s:%d\n", file, line);
}

int main(int count, char** words) {
    static const struct {
        const char* name;
        Card card;
    } tags[] = {
        {"CardNtag413DNA", CardNtag413DNA},
        {"CardNtag424DNA", CardNtag424DNA},
        {"CardMfDesfire", CardMfDesfire},
        {"CardType4Generic", CardType4Generic},
        {"CardSlix", CardSlix},
        {"CardSlixS", CardSlixS},
        {"CardSlixL", CardSlixL},
        {"CardSlix2", CardSlix2},
    };
    if(count != 3) refuse("a tag and its bytes are needed\n");
    size_t at = 0;
    while(at < COUNT_OF(tags) && strcmp(tags[at].name, words[1])) at++;
    if(at == COUNT_OF(tags)) refuse("there is no %s\n", words[1]);

    NfcMaker app = {.nfc_device = nfc_device_alloc(), .ndef_size = strlen(words[2]) / 2};
    app.ndef_buffer = malloc(app.ndef_size);
    for(size_t i = 0; i < app.ndef_size; i++) sscanf(words[2] + 2 * i, "%2hhx", &app.ndef_buffer[i]);
    if(tags[at].card >= CardSlix) {
        nfc_maker_scene_save_generate_populate_device_slix(&app, tags[at].card);
    } else {
        nfc_maker_scene_save_generate_populate_device_t4t(&app, tags[at].card);
    }
    if(!nfc_device_save(app.nfc_device, SAVED_PATH)) refuse("it was not saved\n");
    size_t size;
    const uint8_t* saved = card_get(SAVED_PATH, &size);
    fwrite(saved, 1, size, stdout);
    return 0;
}
