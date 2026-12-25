// SPDX-License-Identifier: GPL-3.0-only
// What Momentum reads out of a card for the person: a balance, trips, a name, a web address. Each kind of card has a plugin
// of its own. They only see a card that was read, so the keys that some of them know are not asked for here.
#include <flipper_application/flipper_application.h>
#include <applications/main/nfc/plugins/supported_cards/nfc_supported_card_plugin.h>
#include <furi.h>
#include <nfc/nfc_device.h>
#include <string.h>

#include "oracle.h"

#define PLUGINS(X) \
    X(aic)        \
    X(all_in_one) \
    X(clipper)    \
    X(emv)        \
    X(itso)       \
    X(mykey)      \
    X(myki)       \
    X(ndef_slix)  \
    X(ndef_t4t)   \
    X(ndef_ul)    \
    X(opal)       \
    X(saflok_ul)  \
    X(sonicare)   \
    X(trt)        \
    X(ventra)

#define DECLARE(name) const FlipperAppPluginDescriptor* name##_plugin_ep(void);
PLUGINS(DECLARE)

#define LIST(name) {#name, name##_plugin_ep},
static const struct {
    const char* name;
    const FlipperAppPluginDescriptor* (*entry)(void);
} plugins[] = {PLUGINS(LIST)};

void nfc_describe(Words* words) {
    Word text = next_word(words);
    card_put(EXT_PATH("in.nfc"), text.bytes, text.size);

    NfcDevice* device = nfc_device_alloc();
    if(!nfc_device_load(device, EXT_PATH("in.nfc"))) refuse("Momentum does not open that file");
    // The app shows what the first of them says. In which order it asks depends on the card, so all are asked.
    open_list("described");
    for(size_t i = 0; i < COUNT_OF(plugins); i++) {
        const NfcSupportedCardsPlugin* plugin = plugins[i].entry()->entry_point;
        if(plugin->protocol != nfc_device_get_protocol(device) || !plugin->parse) continue;
        FuriString* description = furi_string_alloc();
        if(!plugin->parse(device, description)) continue;
        open_object(NULL);
        put_text("plugin", plugins[i].name);
        put_bytes_as_text("text", furi_string_get_cstr(description), furi_string_size(description));
        close_object();
    }
    close_list();
}
