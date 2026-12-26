// SPDX-License-Identifier: GPL-3.0-only
// The names that the NFC app has for the numbers on a bank card, out of the lists that come with it.
#include "oracle.h"

#include <applications/main/nfc/helpers/nfc_emv_parser.h>
#include <string.h>

static void put_found(bool is_found, const FuriString* text) {
    put_bool("is_known", is_found);
    if(is_found) put_bytes_as_text("text", furi_string_get_cstr(text), furi_string_size(text));
}

/** name application|country|currency LIST CODE */
static void name_of(Words* words) {
    const char* kind = next_name(words);
    Word list = next_word(words);
    uint8_t code[16];
    size_t size = next_hex(words, code, sizeof(code));
    Storage* storage = furi_record_open(RECORD_STORAGE);
    FuriString* text = furi_string_alloc();
    if(strcmp(kind, "application") == 0) {
        card_put("/ext/nfc/assets/aid.nfc", list.bytes, list.size);
        put_found(nfc_emv_parser_get_aid_name(storage, code, size, text), text);
        return;
    }
    if(size != 2) refuse("a code has 2 bytes");
    uint16_t number = code[0] << 8 | code[1];
    if(strcmp(kind, "country") == 0) {
        card_put("/ext/nfc/assets/country_code.nfc", list.bytes, list.size);
        put_found(nfc_emv_parser_get_country_name(storage, number, text), text);
    } else if(strcmp(kind, "currency") == 0) {
        card_put("/ext/nfc/assets/currency_code.nfc", list.bytes, list.size);
        put_found(nfc_emv_parser_get_currency_name(storage, number, text), text);
    } else {
        refuse("there is no list of %s", kind);
    }
}

void answer_nfc_cards(Words* words) {
    const char* name = next_name(words);
    if(strcmp(name, "name") == 0) {
        name_of(words);
    } else {
        refuse("there is no question %s", name);
    }
}
