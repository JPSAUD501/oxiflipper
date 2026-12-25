// SPDX-License-Identifier: GPL-3.0-only
// What Sub-GHz does around its protocols: recordings, signals that nobody knows, and the files with settings.
#include "oracle.h"

#include <flipper_format/flipper_format_i.h>
#include <furi_hal_subghz.h>
#include <math.h>
#include <stdlib.h>
#include <storage/storage.h>
#include <string.h>
#include <subghz/blocks/generic.h>
#include <subghz/protocols/bin_raw.h>
#include <subghz/protocols/raw.h>
#include <subghz/subghz_setting.h>
#include <subghz_last_settings.h>

#define SETTING_PATH       "/ext/setting_user"
#define LAST_SETTINGS_PATH "/ext/subghz/assets/last_subghz.settings"
#define RECORDING_PATH     "/ext/subghz/recording.sub"

// The three functions of the device that this part asks. The ranges are those of furi_hal_subghz.c.
bool furi_hal_subghz_is_frequency_valid(uint32_t value) {
    return (value >= 281000000 && value <= 361000000) || (value >= 378000000 && value <= 481000000) ||
           (value >= 749000000 && value <= 962000000);
}

FS_Error storage_sd_status(Storage* storage) {
    UNUSED(storage);
    return FSE_OK;
}

static float next_float(Words* words) {
    const char* text = next_name(words);
    char* end;
    float value = strtof(text, &end);
    if(end == text || *end) refuse("%s is not a number", text);
    return value;
}

static SubGhzRadioPreset* any_radio(void) {
    static SubGhzRadioPreset radio = {.frequency = 433920000, .latitude = NAN, .longitude = NAN};
    radio.name = furi_string_alloc_set("AM650");
    return &radio;
}

static void put_format(const char* key, FlipperFormat* file) {
    Stream* stream = flipper_format_get_raw_stream(file);
    size_t size = stream_size(stream);
    uint8_t* bytes = malloc(size + 1);
    stream_rewind(stream);
    put_bytes_as_text(key, bytes, stream_read(stream, bytes, size));
}

static void put_card(const char* key, const char* path) {
    size_t size;
    const uint8_t* bytes = card_get(path, &size);
    if(!bytes) refuse("%s was not written", path);
    put_bytes_as_text(key, bytes, size);
}

static void settings(Words* words) {
    Word file = next_word(words);
    card_put(SETTING_PATH, file.bytes, file.size);
    SubGhzSetting* setting = subghz_setting_alloc();
    subghz_setting_load(setting, SETTING_PATH);

    open_list("frequencies");
    for(size_t i = 0; i < subghz_setting_get_frequency_count(setting); i++) {
        put_number(NULL, subghz_setting_get_frequency(setting, i));
    }
    close_list();
    put_number("default", subghz_setting_get_default_frequency(setting));
    open_list("hopping");
    for(size_t i = 0; i < subghz_setting_get_hopper_frequency_count(setting); i++) {
        put_number(NULL, subghz_setting_get_hopper_frequency(setting, i));
    }
    close_list();
    open_list("presets");
    for(size_t i = 0; i < subghz_setting_get_preset_count(setting); i++) {
        open_object(NULL);
        put_text("name", subghz_setting_get_preset_name(setting, i));
        put_hex(
            "registers",
            subghz_setting_get_preset_data(setting, i),
            subghz_setting_get_preset_data_size(setting, i));
        close_object();
    }
    close_list();
}

static void last_settings(Words* words) {
    Word file = next_word(words);
    size_t presets = next_number_between(words, 1, 100);
    card_put(LAST_SETTINGS_PATH, file.bytes, file.size);
    SubGhzLastSettings* last = subghz_last_settings_alloc();
    memset(last, 0, sizeof(*last));
    subghz_last_settings_load(last, presets);
    furi_check(subghz_last_settings_save(last));
    put_card("saved", LAST_SETTINGS_PATH);
}

// The file of one code, for a preset with the name that the app shows. Its registers only count when the
// library does not know that name.
static void start_of_file(Words* words) {
    SubGhzRadioPreset radio = {.frequency = next_number_between(words, 0, UINT32_MAX)};
    radio.latitude = next_float(words);
    radio.longitude = next_float(words);
    radio.name = furi_string_alloc_set(next_name(words));
    uint8_t registers[256];
    radio.data = registers;
    radio.data_size = more_words(words) ? next_hex(words, registers, sizeof(registers)) : 0;
    FlipperFormat* file = flipper_format_string_alloc();
    SubGhzBlockGeneric code = {.protocol_name = "CAME", .data = 0xB7F, .data_count_bit = 12};
    put_number("status", subghz_block_generic_serialize(&code, file, &radio));
    put_format("file", file);
}

static void record(Words* words) {
    SubGhzProtocolDecoderRAW* recorder = subghz_protocol_raw_decoder.alloc(NULL);
    furi_check(subghz_protocol_raw_save_to_file_init(recorder, "recording", any_radio()));
    Pulses pulses = rest_as_pulses(words);
    for(size_t i = 0; i < pulses.count; i++) {
        Pulse pulse = pulses.items[i];
        subghz_protocol_raw_decoder.feed(recorder, pulse > 0, pulse > 0 ? pulse : -pulse);
    }
    put_number("count", subghz_protocol_raw_get_sample_write(recorder));
    subghz_protocol_raw_save_to_file_stop(recorder);
    put_card("file", RECORDING_PATH);
}

static void on_bin_raw(SubGhzProtocolDecoderBase* decoder, void* context) {
    UNUSED(context);
    FlipperFormat* file = flipper_format_string_alloc();
    FuriString* text = furi_string_alloc();
    open_object(NULL);
    subghz_protocol_decoder_base_serialize(decoder, file, any_radio());
    put_format("file", file);
    subghz_protocol_decoder_base_get_string(decoder, text);
    put_text("text", furi_string_get_cstr(text));
    close_object();
}

// A word is a pulse, or how loud it is: `r-75.5`. The app asks the radio for that ten times each second.
static void bin_raw(Words* words) {
    SubGhzProtocolDecoderBase* decoder = subghz_protocol_bin_raw_decoder.alloc(NULL);
    subghz_protocol_decoder_base_set_decoder_callback(decoder, on_bin_raw, NULL);
    open_list("found");
    while(more_words(words)) {
        const char* word = next_name(words);
        if(*word == 'r') {
            subghz_protocol_decoder_bin_raw_data_input_rssi(
                (SubGhzProtocolDecoderBinRAW*)decoder, strtof(word + 1, NULL));
        } else {
            Pulse pulse = strtol(word, NULL, 10);
            subghz_protocol_bin_raw_decoder.feed(decoder, pulse > 0, pulse > 0 ? pulse : -pulse);
        }
    }
    close_list();
}

void answer_subghz_engine(Words* words) {
    const char* what = next_name(words);
    if(strcmp(what, "settings") == 0) {
        settings(words);
    } else if(strcmp(what, "last-settings") == 0) {
        last_settings(words);
    } else if(strcmp(what, "start") == 0) {
        start_of_file(words);
    } else if(strcmp(what, "record") == 0) {
        record(words);
    } else if(strcmp(what, "bin-raw") == 0) {
        bin_raw(words);
    } else {
        refuse("nobody knows how to %s", what);
    }
}
