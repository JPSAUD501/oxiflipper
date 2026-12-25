// SPDX-License-Identifier: GPL-3.0-only
#include "oracle.h"

#include <lfrfid/lfrfid_dict_file.h>
#include <lfrfid/protocols/lfrfid_protocols.h>
#include <string.h>
#include <toolbox/protocols/protocol_dict.h>

#define INPUT_PATH "/ext/in.rfid"
#define SAVED_PATH "/ext/out.rfid"

#define DATA_CAPACITY 64

static ProtocolDict* dict;

static void put_card(const char* key, ProtocolId protocol) {
    uint8_t data[DATA_CAPACITY];
    size_t size = protocol_dict_get_data_size(dict, protocol);
    protocol_dict_get_data(dict, protocol, data, sizeof(data));
    open_object(key);
    put_text("protocol", protocol_dict_get_name(dict, protocol));
    put_hex("data", data, size);
    close_object();
}

/** Reads the name of a protocol and the data of a card, and gives them to Momentum. */
static ProtocolId next_card(Words* words) {
    const char* name = next_name(words);
    ProtocolId protocol = protocol_dict_get_protocol_by_name(dict, name);
    if(protocol == PROTOCOL_NO) refuse("there is no protocol %s", name);

    uint8_t data[DATA_CAPACITY];
    size_t size = next_hex(words, data, sizeof(data));
    size_t expected = protocol_dict_get_data_size(dict, protocol);
    if(size != expected) refuse("%s has %zu bytes", name, expected);
    protocol_dict_set_data(dict, protocol, data, size);
    return protocol;
}

// As the worker listens: each high and the low after it go in together, and everybody starts again after a card.
static void decode(Words* words) {
    const char* demodulation = next_name(words);
    uint32_t feature = strcmp(demodulation, "PSK") == 0 ? LFRFIDFeaturePSK : LFRFIDFeatureASK;
    Pulses pulses = rest_as_pulses(words);
    size_t first = pulses.count && pulses.items[0] < 0;

    protocol_dict_decoders_start(dict);
    open_list("cards");
    for(size_t i = first; i + 1 < pulses.count; i += 2) {
        ProtocolId protocol =
            protocol_dict_decoders_feed_by_feature(dict, feature, true, pulses.items[i]);
        if(protocol == PROTOCOL_NO) {
            protocol =
                protocol_dict_decoders_feed_by_feature(dict, feature, false, -pulses.items[i + 1]);
        }
        if(protocol != PROTOCOL_NO) {
            put_card(NULL, protocol);
            protocol_dict_decoders_start(dict);
        }
    }
    close_list();
}

// Counts in cycles of the reader's field, of 8 us each.
static void encode(Words* words) {
    ProtocolId protocol = next_card(words);
    int64_t steps = next_number(words);

    if(!protocol_dict_encoder_start(dict, protocol)) {
        put_bool("can_be_sent", false);
        return;
    }
    Pulses pulses = {0};
    for(int64_t i = 0; i < steps; i++) {
        LevelDuration step = protocol_dict_encoder_yield(dict, protocol);
        add_pulse(&pulses, level_duration_get_level(step), level_duration_get_duration(step));
    }
    put_pulses("cycles", &pulses);
}

static void
    put_rendered(const char* key, void (*render)(ProtocolDict*, FuriString*, size_t), ProtocolId protocol) {
    FuriString* text = furi_string_alloc();
    render(dict, text, protocol);
    put_bytes_as_text(key, furi_string_get_cstr(text), furi_string_size(text));
}

static void show(Words* words) {
    ProtocolId protocol = next_card(words);
    imperial_units = more_words(words) && strcmp(next_name(words), "imperial") == 0;
    put_rendered("uid", protocol_dict_render_uid, protocol);
    put_rendered("details", protocol_dict_render_data, protocol);
    put_rendered("brief", protocol_dict_render_brief_data, protocol);
}

static void put_words(const char* key, const uint32_t* items, size_t count) {
    open_list(key);
    for(size_t i = 0; i < count; i++) {
        put_number(NULL, items[i]);
    }
    close_list();
}

// What a blank card gets.
static void write(Words* words) {
    ProtocolId protocol = next_card(words);
    LFRFIDWriteRequest request = {.write_type = LFRFIDWriteTypeT5577};
    if(protocol_dict_get_write_data(dict, protocol, &request)) {
        put_words("t5577", request.t5577.block, request.t5577.blocks_to_write);
    }
    memset(&request, 0, sizeof(request));
    request.write_type = LFRFIDWriteTypeEM4305;
    if(protocol_dict_get_write_data(dict, protocol, &request)) {
        put_words("em4305", request.em4305.word, EM4x05_WORD_COUNT);
        put_number("em4305_mask", request.em4305.mask);
    }
    // Some correct the data first.
    put_card("card", protocol);
}

static void protocols(void) {
    open_list("protocols");
    for(ProtocolId protocol = 0; protocol < LFRFIDProtocolMax; protocol++) {
        uint32_t features = protocol_dict_get_features(dict, protocol);
        open_object(NULL);
        put_text("protocol", protocol_dict_get_name(dict, protocol));
        put_text("manufacturer", protocol_dict_get_manufacturer(dict, protocol));
        put_number("bytes", protocol_dict_get_data_size(dict, protocol));
        put_bool("ask", features & LFRFIDFeatureASK);
        put_bool("psk", features & LFRFIDFeaturePSK);
        put_number("rereads", protocol_dict_get_validate_count(dict, protocol));
        close_object();
    }
    close_list();
}

static void file(Words* words) {
    Word text = next_word(words);
    card_put(INPUT_PATH, text.bytes, text.size);
    ProtocolId protocol = lfrfid_dict_file_load(dict, INPUT_PATH);
    if(protocol == PROTOCOL_NO) return;

    put_card("card", protocol);
    furi_check(lfrfid_dict_file_save(dict, protocol, SAVED_PATH));
    size_t size;
    const uint8_t* bytes = card_get(SAVED_PATH, &size);
    put_bytes_as_text("saved", bytes, size);
}

void answer_lfrfid(Words* words) {
    dict = protocol_dict_alloc(lfrfid_protocols, LFRFIDProtocolMax);
    const char* question = next_name(words);
    if(strcmp(question, "decode") == 0) {
        decode(words);
    } else if(strcmp(question, "encode") == 0) {
        encode(words);
    } else if(strcmp(question, "show") == 0) {
        show(words);
    } else if(strcmp(question, "write") == 0) {
        write(words);
    } else if(strcmp(question, "protocols") == 0) {
        protocols();
    } else if(strcmp(question, "file") == 0) {
        file(words);
    } else {
        refuse("lfrfid cannot %s", question);
    }
}
