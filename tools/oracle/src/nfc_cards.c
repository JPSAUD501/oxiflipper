// SPDX-License-Identifier: GPL-3.0-only
// The plugins of the NFC app that explain the cards of transport companies and others. The clock is that of the shim, and
// the settings are those of a new Flipper.
#include "oracle.h"

#include <applications/main/nfc/helpers/nfc_emv_parser.h>
#include <applications/main/nfc/plugins/supported_cards/nfc_supported_card_plugin.h>
#include <flipper_application/flipper_application.h>
#include <furi_hal_rtc.h>
#include <nfc/nfc_device.h>
#include <string.h>

#define INPUT_PATH "/ext/in.nfc"

const FlipperAppPluginDescriptor* aic_plugin_ep(void);
const FlipperAppPluginDescriptor* all_in_one_plugin_ep(void);
const FlipperAppPluginDescriptor* clipper_plugin_ep(void);
const FlipperAppPluginDescriptor* itso_plugin_ep(void);
const FlipperAppPluginDescriptor* mykey_plugin_ep(void);
const FlipperAppPluginDescriptor* myki_plugin_ep(void);
const FlipperAppPluginDescriptor* opal_plugin_ep(void);
const FlipperAppPluginDescriptor* sonicare_plugin_ep(void);
const FlipperAppPluginDescriptor* trt_plugin_ep(void);
const FlipperAppPluginDescriptor* ventra_plugin_ep(void);

FuriHalRtcLocaleTimeFormat furi_hal_rtc_get_locale_timeformat(void) {
    return FuriHalRtcLocaleTimeFormat24h;
}

FuriHalRtcLocaleDateFormat furi_hal_rtc_get_locale_dateformat(void) {
    return FuriHalRtcLocaleDateFormatDMY;
}

void furi_hal_rtc_set_locale_units(FuriHalRtcLocaleUnits value) {
    (void)value;
}

void furi_hal_rtc_set_locale_timeformat(FuriHalRtcLocaleTimeFormat value) {
    (void)value;
}

void furi_hal_rtc_set_locale_dateformat(FuriHalRtcLocaleDateFormat value) {
    (void)value;
}

static void put_found(bool is_found, const FuriString* text) {
    put_bool("is_known", is_found);
    if(is_found) put_bytes_as_text("text", furi_string_get_cstr(text), furi_string_size(text));
}

/** card PLUGIN FILE */
static void explain(Words* words) {
    static const struct {
        const char* name;
        const FlipperAppPluginDescriptor* (*plugin)(void);
    } plugins[] = {
        {"aic", aic_plugin_ep},
        {"all_in_one", all_in_one_plugin_ep},
        {"clipper", clipper_plugin_ep},
        {"itso", itso_plugin_ep},
        {"mykey", mykey_plugin_ep},
        {"myki", myki_plugin_ep},
        {"opal", opal_plugin_ep},
        {"sonicare", sonicare_plugin_ep},
        {"trt", trt_plugin_ep},
        {"ventra", ventra_plugin_ep},
    };

    const char* name = next_name(words);
    Word file = next_word(words);
    card_put(INPUT_PATH, file.bytes, file.size);
    NfcDevice* device = nfc_device_alloc();
    if(!nfc_device_load(device, INPUT_PATH)) refuse("there is no card in the file");
    for(size_t i = 0; i < COUNT_OF(plugins); i++) {
        if(strcmp(plugins[i].name, name) != 0) continue;
        const NfcSupportedCardsPlugin* plugin = plugins[i].plugin()->entry_point;
        if(plugin->protocol != nfc_device_get_protocol(device)) refuse("%s is for other cards", name);
        FuriString* text = furi_string_alloc();
        put_found(plugin->parse(device, text), text);
        return;
    }
    refuse("there is no plugin %s", name);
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
    if(strcmp(name, "card") == 0) {
        explain(words);
    } else if(strcmp(name, "name") == 0) {
        name_of(words);
    } else {
        refuse("there is no question %s", name);
    }
}
