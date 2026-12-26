// SPDX-License-Identifier: GPL-3.0-only
#include <furi.h>
#include <ibutton/ibutton_key_i.h>
#include <ibutton/ibutton_protocols.h>
#include <ibutton/protocols/misc/protocol_group_misc_defs.h>
#include <ibutton/protocols/protocol_common.h>
#include <string.h>
#include <toolbox/protocols/protocol_dict.h>

#include "ibutton_key.h"

#define INPUT_PATH "/ext/in.ibtn"
#define SAVED_PATH "/ext/out.ibtn"

static iButtonProtocols* protocols;

static void put_saved(const char* name, const iButtonKey* key) {
    furi_check(ibutton_protocols_save(protocols, key, SAVED_PATH));
    size_t size;
    const uint8_t* bytes = card_get(SAVED_PATH, &size);
    put_bytes_as_text(name, bytes, size);
}

static iButtonKey* new_key(void) {
    return ibutton_key_alloc(ibutton_protocols_get_max_data_size(protocols));
}

static iButtonKey* next_file(Words* words) {
    Word text = next_word(words);
    card_put(INPUT_PATH, text.bytes, text.size);
    iButtonKey* key = new_key();
    return ibutton_protocols_load(protocols, key, INPUT_PATH) ? key : NULL;
}

static iButtonKey* next_good_file(Words* words) {
    iButtonKey* key = next_file(words);
    if(!key) refuse("there is no key in that file");
    return key;
}

static void put_rendered(
    const char* name,
    void (*render)(iButtonProtocols*, const iButtonKey*, FuriString*),
    const iButtonKey* key) {
    FuriString* text = furi_string_alloc();
    render(protocols, key, text);
    if(!furi_string_empty(text)) {
        put_bytes_as_text(name, furi_string_get_cstr(text), furi_string_size(text));
    }
}

static void put_what_it_is(const iButtonKey* key) {
    iButtonProtocolId id = ibutton_key_get_protocol_id(key);
    put_text("protocol", ibutton_protocols_get_name(protocols, id));
    put_text("manufacturer", ibutton_protocols_get_manufacturer(protocols, id));
}

static void file(Words* words) {
    iButtonKey* key = next_file(words);
    if(!key) return;
    uint32_t features = ibutton_protocols_get_features(protocols, ibutton_key_get_protocol_id(key));

    put_what_it_is(key);
    put_bool("valid", ibutton_protocols_is_valid(protocols, key));
    put_bool("has_memory", features & iButtonProtocolFeatureExtData);
    put_bool("id_can_be_written", features & iButtonProtocolFeatureWriteId);
    put_bool("copy_can_be_written", features & iButtonProtocolFeatureWriteCopy);
    put_rendered("uid", ibutton_protocols_render_uid, key);
    put_rendered("brief", ibutton_protocols_render_brief_data, key);
    if(features & iButtonProtocolFeatureExtData) {
        put_rendered("details", ibutton_protocols_render_data, key);
    }
    put_rendered("error", ibutton_protocols_render_error, key);
    put_saved("saved", key);

    // As the app does after a person has changed the ID by hand.
    iButtonEditableData editable;
    ibutton_protocols_get_editable_data(protocols, key, &editable);
    ibutton_protocols_apply_edits(protocols, key);
    put_hex("after_an_edit", editable.ptr, editable.size);
}

static void read(Words* words) {
    next_key(words);
    iButtonKey* key = new_key();
    bool found = ibutton_protocols_read(protocols, key);
    put_bool("found", found);
    if(!found) return;
    put_what_it_is(key);
    put_bool("valid", ibutton_protocols_is_valid(protocols, key));
    put_saved("saved", key);
}

// `id` gives the number to a blank key, and `copy` the memory to one of the same kind.
static void write(Words* words) {
    const char* what = next_name(words);
    bool copy = strcmp(what, "copy") == 0;
    if(!copy && strcmp(what, "id") != 0) refuse("a key can get an id or a copy");
    iButtonKey* key = next_good_file(words);
    uint32_t features = ibutton_protocols_get_features(protocols, ibutton_key_get_protocol_id(key));
    if(!(features & (copy ? iButtonProtocolFeatureWriteCopy : iButtonProtocolFeatureWriteId))) {
        refuse("Momentum does not offer that for this key");
    }
    next_key(words);
    put_bool(
        "written",
        copy ? ibutton_protocols_write_copy(protocols, key) :
               ibutton_protocols_write_id(protocols, key));
    put_key("blank");
}

// Counts in cycles of the processor, 64 to a microsecond. A high is what the encoder calls one.
static void encode(Words* words) {
    iButtonKey* key = next_good_file(words);
    ProtocolDict* dict = protocol_dict_alloc(ibutton_protocols_misc, iButtonProtocolMiscMax);
    const char* name = ibutton_protocols_get_name(protocols, ibutton_key_get_protocol_id(key));
    ProtocolId id = protocol_dict_get_protocol_by_name(dict, name);
    if(id == PROTOCOL_NO) refuse("%s does not send by itself", name);
    iButtonEditableData data;
    ibutton_protocols_get_editable_data(protocols, key, &data);
    protocol_dict_set_data(dict, id, data.ptr, data.size);
    protocol_dict_encoder_start(dict, id);

    Pulses pulses = {0};
    for(int64_t steps = next_number(words); steps > 0; steps--) {
        LevelDuration step = protocol_dict_encoder_yield(dict, id);
        add_pulse(&pulses, level_duration_get_level(step), level_duration_get_duration(step));
    }
    put_pulses("cycles", &pulses);
}

static void decode(Words* words) {
    ProtocolDict* dict = protocol_dict_alloc(ibutton_protocols_misc, iButtonProtocolMiscMax);
    Pulses pulses = rest_as_pulses(words);
    protocol_dict_decoders_start(dict);
    open_list("keys");
    for(size_t i = 0; i < pulses.count; i++) {
        bool level = pulses.items[i] > 0;
        ProtocolId id =
            protocol_dict_decoders_feed(dict, level, level ? pulses.items[i] : -pulses.items[i]);
        if(id == PROTOCOL_NO) continue;
        uint8_t data[8];
        protocol_dict_get_data(dict, id, data, sizeof(data));
        open_object(NULL);
        put_text("protocol", protocol_dict_get_name(dict, id));
        put_hex("data", data, protocol_dict_get_data_size(dict, id));
        put_number("after", i + 1);
        close_object();
        // The app stops here, and does not take the rest of it for another key.
        protocol_dict_decoders_start(dict);
    }
    close_list();
}

static void emulate(Words* words) {
    iButtonKey* key = next_good_file(words);
    ibutton_protocols_emulate_start(protocols, key);
    put_reader_talk(words);
}

void answer_ibutton(Words* words) {
    static const struct {
        const char* name;
        void (*answer)(Words* words);
    } questions[] = {
        {"file", file},
        {"read", read},
        {"write", write},
        {"emulate", emulate},
        {"decode", decode},
        {"encode", encode},
        {"slots", put_slots},
    };
    protocols = ibutton_protocols_alloc();
    const char* question = next_name(words);
    for(size_t i = 0; i < COUNT_OF(questions); i++) {
        if(strcmp(questions[i].name, question) == 0) {
            questions[i].answer(words);
            return;
        }
    }
    refuse("ibutton cannot %s", question);
}
