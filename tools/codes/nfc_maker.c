// SPDX-License-Identifier: GPL-3.0-only

// Asks NFC Maker of Momentum for what it puts on a tag. nfc_files.py cuts nfc_maker_ndef.c out of its source.
//
//     nfc_maker bluetooth A4C138112233
//     nfc_maker contact FIRST LAST MAIL PHONE URL
//     nfc_maker wifi NAME PASSWORD SECURITY ENCRYPTION
//     nfc_maker https|mail|phone|text|url TEXT
//     nfc_maker empty
//
// It answers with the bytes from page 4 of the tag on.

#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    char text[2048];
} FuriString;

typedef enum {
    NfcMakerSceneStart,
    NfcMakerSceneBluetooth,
    NfcMakerSceneContact,
    NfcMakerSceneSaveGenerate,
    NfcMakerSceneHttps,
    NfcMakerSceneMail,
    NfcMakerScenePhone,
    NfcMakerSceneText,
    NfcMakerSceneUrl,
    NfcMakerSceneWifi,
    NfcMakerSceneWifiAuth,
    NfcMakerSceneWifiEncr,
    NfcMakerSceneCount,
} Scene;

typedef struct {
    uint32_t* scene_manager;
    uint8_t* ndef_buffer;
    size_t ndef_size;
    uint8_t mac_buf[6];
    char mail_buf[128];
    char phone_buf[17];
    char big_buf[248];
    char small_buf1[90];
    char small_buf2[90];
} NfcMaker;

#define FW_ORIGIN_Momentum
#define furi_check(x)                    \
    do {                                 \
        if(!(x)) abort();                \
    } while(0)
#define version_get_version(x)                       "VERSION"
#define scene_manager_get_scene_state(states, scene) ((states)[scene])

static FuriString* furi_string_alloc_set(const char* text) {
    FuriString* string = calloc(1, sizeof(FuriString));
    strcpy(string->text, text);
    return string;
}

static void furi_string_cat_printf(FuriString* string, const char* format, ...) {
    size_t length = strlen(string->text);
    va_list values;
    va_start(values, format);
    vsnprintf(string->text + length, sizeof(string->text) - length, format, values);
    va_end(values);
}

#define furi_string_size(string)     strlen((string)->text)
#define furi_string_get_cstr(string) ((string)->text)
#define furi_string_free(string)     free(string)

#include "nfc_maker_ndef.c"

#define COPY(into, text) snprintf(into, sizeof(into), "%s", text)

int main(int count, char** words) {
    static uint32_t states[NfcMakerSceneCount];
    static NfcMaker app = {.scene_manager = states};
    const char* kind = count > 1 ? words[1] : "";
    Scene scene = NfcMakerSceneStart;
    if(!strcmp(kind, "empty")) {
        scene = NfcMakerSceneSaveGenerate;
    } else if(!strcmp(kind, "bluetooth") && count == 3) {
        scene = NfcMakerSceneBluetooth;
        // The screen turns them around before it asks for the message.
        for(size_t i = 0; i < 6; i++) sscanf(words[2] + 2 * i, "%2hhx", &app.mac_buf[5 - i]);
    } else if(!strcmp(kind, "contact") && count == 7) {
        scene = NfcMakerSceneContact;
        COPY(app.small_buf1, words[2]);
        COPY(app.small_buf2, words[3]);
        COPY(app.mail_buf, words[4]);
        COPY(app.phone_buf, words[5]);
        COPY(app.big_buf, words[6]);
    } else if(!strcmp(kind, "wifi") && count == 6) {
        scene = NfcMakerSceneWifi;
        COPY(app.small_buf1, words[2]);
        COPY(app.small_buf2, words[3]);
        states[NfcMakerSceneWifiAuth] = atoi(words[4]);
        states[NfcMakerSceneWifiEncr] = atoi(words[5]);
    } else if(count == 3) {
        if(!strcmp(kind, "https")) scene = NfcMakerSceneHttps;
        if(!strcmp(kind, "mail")) scene = NfcMakerSceneMail;
        if(!strcmp(kind, "phone")) scene = NfcMakerScenePhone;
        if(!strcmp(kind, "text")) scene = NfcMakerSceneText;
        if(!strcmp(kind, "url")) scene = NfcMakerSceneUrl;
        COPY(app.big_buf, words[2]);
        COPY(app.mail_buf, words[2]);
        COPY(app.phone_buf, words[2]);
    }
    if(scene == NfcMakerSceneStart) return 64;
    states[NfcMakerSceneStart] = scene;
    nfc_maker_scene_save_generate_populate_ndef_buffer(&app);
    fwrite(app.ndef_buffer, 1, app.ndef_size, stdout);
    return 0;
}
