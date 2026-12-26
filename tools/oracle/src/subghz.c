// SPDX-License-Identifier: GPL-3.0-only
#include "subghz.h"

#include <applications/main/subghz/helpers/subghz_gen_info.h>
#include <applications/main/subghz/helpers/subghz_txrx_create_protocol_key.h>
#include <applications/main/subghz/helpers/subghz_txrx_i.h>
#include <math.h>
#include <string.h>
#include <subghz/blocks/custom_btn.h>
#include <subghz/protocols/keeloq_common.h>
#include <subghz/protocols/protocol_items.h>
#include <subghz/protocols/public_api.h>
#include <subghz/subghz_keystore_i.h>

#define KEYS_PATH    "/ext/keys"
#define NICE_PATH    "/ext/nice"
#define ALUTECH_PATH "/ext/alutech"

// Every key here is made up. None opens anything. The names of manufacturers are those that keeloq.c and
// kinggates_stylo_4k.c treat in a way of their own: all but AN-Motors and HCS101, which have no key. faac_slh.c only finds
// its way back from the programming mode when its key has the name FAAC_SLH. The second number is how the key of one
// remote comes out of it (see keeloq_common.h).
static const char KEYS[] = "Filetype: Flipper SubGhz Keystore File\n"
                           "Version: 0\n"
                           "Encryption: 0\n"
                           "1A2B3C4D5E6F7081:1:Test_Simple\n"
                           "2B3C4D5E6F708192:2:Test_Normal\n"
                           "3C4D5E6F708192A3:3:Test_Secure\n"
                           "4D5E6F708192A3B4:4:Test_Xor\n"
                           "5E6F708192A3B4C5:5:FAAC_SLH\n"
                           "6F708192A3B4C5D6:6:Test_Serial_1\n"
                           "708192A3B4C5D6E7:7:Test_Serial_2\n"
                           "8192A3B4C5D6E7F8:8:Test_Serial_3\n"
                           "92A3B4C5D6E7F809:0:Test_Any\n"
                           "A3B4C5D6E7F8091A:3:BFT\n"
                           "B4C5D6E7F8091A2B:1:Aprimatic\n"
                           "C5D6E7F8091A2B3C:1:Dea_Mio\n"
                           "D6E7F8091A2B3C4D:2:Centurion\n"
                           "E7F8091A2B3C4D5E:2:Monarch\n"
                           "F8091A2B3C4D5E6F:1:NICE_Smilo\n"
                           "091A2B3C4D5E6F70:1:DTM_Neo\n"
                           "8A9BACBDCEDFE0F1:1:Beninca\n"
                           "9BACBDCEDFE0F102:1:Kingates_Stylo4k\n"
                           "ACBDCEDFE0F10213:1:NICE_MHOUSE\n"
                           "BDCEDFE0F1021324:1:JCM_Tech\n"
                           "CEDFE0F102132435:1:Novoferm\n"
                           "DFE0F10213243546:1:EcoStar\n"
                           "E0F1021324354657:2:FAAC_RC,XT\n"
                           "F102132435465768:2:Mutanco_Mutancode\n"
                           "0213243546576879:1:Came_Space\n"
                           "132435465768798A:2:Genius_Bravo\n"
                           "2435465768798A9B:2:GSN\n"
                           "35465768798A9BAC:1:Rosh\n"
                           "465768798A9BACBD:1:Rossi\n"
                           "5768798A9BACBDCE:1:Pecinin\n"
                           "68798A9BACBDCEDF:2:Steelmate\n"
                           "798A9BACBDCEDFE0:4:Merlin\n";

// Made up too. Momentum only takes such a table encrypted, and the shim's cipher changes nothing. In the one of Alutech
// the first word has to be 32 times the seventh, and the fourth the opposite of the seventh, or its cipher never ends.
#define TABLE(bytes)                               \
    "Filetype: Flipper SubGhz Keystore RAW File\n" \
    "Version: 0\n"                                 \
    "Encryption: 1\n"                              \
    "IV: 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00\n" \
    "Encrypt_data: RAW\n" bytes

static const char NICE_TABLE[] =
    TABLE("3A91C5074FE2186DB87E2C53F1960DAB64D93F80A712EE4B05C87631BD5AF429");
static const char ALUTECH_TABLE[] =
    TABLE("6AF37BE054761032A1B2C3D4ECA864215E6F708192A3B4C513579BDF00000000");

SubGhzEnvironment* environment;
static SubGhzReceiver* receiver;

// The weather sensors that the firmware has the code of and leaves out of its own list (protocol_items.c), in the order that
// they have there.
static const SubGhzProtocol* const WEATHER[] = {
    &ws_protocol_infactory,
    &ws_protocol_thermopro_tx4,
    &ws_protocol_nexus_th,
    &ws_protocol_gt_wt_02,
    &ws_protocol_gt_wt_03,
    &ws_protocol_acurite_606tx,
    &ws_protocol_acurite_609txc,
    &ws_protocol_acurite_986,
    &ws_protocol_bresser_3ch,
    &ws_protocol_lacrosse_tx,
    &ws_protocol_lacrosse_tx141thbv2,
    &ws_protocol_oregon2,
    &ws_protocol_oregon3,
    &ws_protocol_acurite_592txr,
    &ws_protocol_ambient_weather,
    &ws_protocol_solight_te44,
    &ws_protocol_auriol_th,
    &ws_protocol_oregon_v1,
    &ws_protocol_tx_8300,
    &ws_protocol_wendox_w6726,
    &ws_protocol_auriol_ahfl,
    &ws_protocol_kedsum_th,
    &ws_protocol_emose601x,
    &ws_protocol_acurite_5n1,
    &ws_protocol_vauno_en8822c,
};
static const SubGhzProtocolRegistry weather_registry = {.items = WEATHER, .size = COUNT_OF(WEATHER)};

static void start(const SubGhzProtocolRegistry* registry) {
    card_put(KEYS_PATH, KEYS, strlen(KEYS));
    card_put(NICE_PATH, NICE_TABLE, strlen(NICE_TABLE));
    card_put(ALUTECH_PATH, ALUTECH_TABLE, strlen(ALUTECH_TABLE));

    environment = subghz_environment_alloc();
    furi_check(subghz_environment_load_keystore(environment, KEYS_PATH));
    subghz_environment_set_nice_flor_s_rainbow_table_file_name(environment, NICE_PATH);
    subghz_environment_set_alutech_at_4n_rainbow_table_file_name(environment, ALUTECH_PATH);
    subghz_environment_set_protocol_registry(environment, registry);
    receiver = subghz_receiver_alloc_init(environment);
    subghz_receiver_set_filter(receiver, SubGhzProtocolFlag_Decodable);
}

// The place where it was heard goes into the file. The app writes "nan" when it has none.
SubGhzRadioPreset* preset(void) {
    static SubGhzRadioPreset preset = {.frequency = 433920000, .latitude = NAN, .longitude = NAN};
    preset.name = furi_string_alloc_set("AM650");
    return &preset;
}

void put_file(const char* key, FlipperFormat* file) {
    Stream* stream = flipper_format_get_raw_stream(file);
    size_t size = stream_size(stream);
    uint8_t* bytes = malloc(size + 1);
    stream_rewind(stream);
    put_bytes_as_text(key, bytes, stream_read(stream, bytes, size));
}

// In the order of the app: it saves, then writes the line of the list, and then what a person reads. That matters, since
// some protocols work out their fields in one of these and only show them in the next.
void put_heard(SubGhzProtocolDecoderBase* decoder, size_t pulse) {
    FuriString* text = furi_string_alloc();
    FlipperFormat* file = flipper_format_string_alloc();

    open_object(NULL);
    put_text("protocol", decoder->protocol->name);
    put_number("pulse", pulse);
    put_number("status", subghz_protocol_decoder_base_serialize(decoder, file, preset()));
    put_file("file", file);
    if(decoder->protocol->decoder->get_string_brief) {
        decoder->protocol->decoder->get_string_brief(decoder, text);
        put_text("brief", furi_string_get_cstr(text));
        furi_string_reset(text);
    }
    subghz_protocol_decoder_base_get_string(decoder, text);
    put_text("text", furi_string_get_cstr(text));
    close_object();
}

static size_t pulse_index;

static void
    on_heard(SubGhzReceiver* who, SubGhzProtocolDecoderBase* decoder, void* context) {
    UNUSED(context);
    put_heard(decoder, pulse_index);
    subghz_receiver_reset(who);
}

static void on_heard_alone(SubGhzProtocolDecoderBase* decoder, void* context) {
    UNUSED(context);
    put_heard(decoder, pulse_index);
    decoder->protocol->decoder->reset(decoder);
}

// Momentum compiles these and leaves them out of its table, so `all` does not have them.
static const SubGhzProtocol* const LEFT_OUT[] = {
    &tpms_protocol_schrader_gg4,
    &subghz_protocol_pocsag,
};

SubGhzProtocolDecoderBase* decoder_of(const char* name) {
    SubGhzProtocolDecoderBase* decoder = subghz_receiver_search_decoder_base_by_name(receiver, name);
    for(size_t i = 0; !decoder && i < COUNT_OF(LEFT_OUT); i++) {
        if(strcmp(LEFT_OUT[i]->name, name) == 0) decoder = LEFT_OUT[i]->decoder->alloc(environment);
    }
    if(!decoder) refuse("there is no protocol %s", name);
    return decoder;
}

static void decode(Words* words) {
    const char* who = next_name(words);
    SubGhzProtocolDecoderBase* alone = strcmp(who, "all") ? decoder_of(who) : NULL;
    Pulses pulses = rest_as_pulses(words);
    if(alone) {
        subghz_protocol_decoder_base_set_decoder_callback(alone, on_heard_alone, NULL);
    } else {
        subghz_receiver_set_rx_callback(receiver, on_heard, NULL);
    }

    open_list("heard");
    for(pulse_index = 0; pulse_index < pulses.count; pulse_index++) {
        Pulse pulse = pulses.items[pulse_index];
        uint32_t duration = pulse > 0 ? pulse : -pulse;
        if(alone) {
            alone->protocol->decoder->feed(alone, pulse > 0, duration);
        } else {
            subghz_receiver_decode(receiver, pulse > 0, duration);
        }
    }
    close_list();
}

FlipperFormat* next_file(Words* words, FuriString* protocol) {
    Word text = next_word(words);
    FlipperFormat* file = flipper_format_string_alloc();
    Stream* stream = flipper_format_get_raw_stream(file);
    stream_write(stream, (uint8_t*)text.bytes, text.size);
    stream_rewind(stream);
    if(!flipper_format_read_string(file, "Protocol", protocol)) refuse("the file has no Protocol");
    return file;
}

void open_file(FlipperFormat* file, SubGhzProtocolDecoderBase* decoder) {
    FuriString* text = furi_string_alloc();
    SubGhzProtocolStatus status = subghz_protocol_decoder_base_deserialize(decoder, file);
    put_number("status", status);
    if(status != SubGhzProtocolStatusOk) return;
    subghz_protocol_decoder_base_get_string(decoder, text);
    put_text("text", furi_string_get_cstr(text));
}

static void show(Words* words) {
    FuriString* protocol = furi_string_alloc();
    FlipperFormat* file = next_file(words, protocol);
    SubGhzProtocolDecoderBase* decoder = decoder_of(furi_string_get_cstr(protocol));
    open_file(file, decoder);

    FlipperFormat* saved = flipper_format_string_alloc();
    subghz_protocol_decoder_base_serialize(decoder, saved, preset());
    put_file("saved", saved);
}

static void encode(Words* words) {
    FuriString* name = furi_string_alloc();
    FlipperFormat* file = next_file(words, name);
    const char* protocol = furi_string_get_cstr(name);
    uint8_t button = more_words(words) ? next_number_between(words, SUBGHZ_CUSTOM_BTN_OK, SUBGHZ_CUSTOM_BTN_RIGHT) : 0;
    if(more_words(words)) counter_step = next_number_between(words, INT32_MIN, INT32_MAX);

    open_object("opened");
    open_file(file, decoder_of(protocol));
    close_object();
    // As the view of the app: without buttons only OK does something, and a key that has none sends the first one.
    if(button && !subghz_custom_btn_is_allowed()) {
        put_bool("has_buttons", false);
        return;
    }
    if(subghz_custom_btn_get_original()) subghz_custom_btn_set(button);
    SubGhzTransmitter* transmitter = subghz_transmitter_alloc_init(environment, protocol);
    if(!transmitter) {
        put_bool("can_be_sent", false);
        return;
    }
    flipper_format_rewind(file);
    flipper_format_insert_or_update_uint32(file, "Repeat", &(uint32_t){REPEAT_OF_THE_APP}, 1);
    SubGhzProtocolStatus status = subghz_transmitter_deserialize(transmitter, file);
    put_number("status", status);

    if(status == SubGhzProtocolStatusOk) {
        Pulses pulses = {0};
        while(true) {
            LevelDuration step = subghz_transmitter_yield(transmitter);
            if(level_duration_is_reset(step)) break;
            add_pulse(&pulses, level_duration_get_level(step), level_duration_get_duration(step));
        }
        put_pulses("pulses", &pulses);
    }
    flipper_format_delete_key(file, "Repeat");
    put_file("after", file);
}

// Makes the file of a new remote, as the app does in "Add manually".
static void create(Words* words) {
    const char* name = next_name(words);
    bool long_counter = strcmp(name, "Faac SLH") == 0 || strcmp(name, "Security+ 2.0") == 0;
    uint32_t serial = next_number_between(words, 0, UINT32_MAX);
    uint8_t button = next_number_between(words, 0, UINT8_MAX);
    uint32_t counter = next_number_between(words, 0, long_counter ? UINT32_MAX : UINT16_MAX);
    uint32_t seed = more_words(words) ? next_number_between(words, 0, UINT32_MAX) : 0;
    const char* maker = more_words(words) ? next_name(words) : "";

    SubGhzTransmitter* transmitter = subghz_transmitter_alloc_init(environment, name);
    if(!transmitter) refuse("nothing sends %s", name);
    void* encoder = subghz_transmitter_get_protocol_instance(transmitter);
    FlipperFormat* file = flipper_format_string_alloc();
    SubGhzRadioPreset* radio = preset();
    uint8_t seed_bytes[] = {seed >> 24, seed >> 16, seed >> 8, seed};

    bool made;
    if(strcmp(name, "KeeLoq") == 0) {
        made = seed ? subghz_protocol_keeloq_bft_create_data(
                          encoder, file, serial, button, counter, seed, maker, radio) :
                      subghz_protocol_keeloq_create_data(
                          encoder, file, serial, button, counter, maker, radio);
        if(seed) flipper_format_write_hex(file, "Seed", seed_bytes, sizeof(seed_bytes));
        flipper_format_write_string_cstr(file, "Manufacture", maker);
    } else if(strcmp(name, "Star Line") == 0) {
        made = subghz_protocol_star_line_create_data(
            encoder, file, serial, button, counter, maker, radio);
        flipper_format_write_string_cstr(file, "Manufacture", maker);
    } else if(strcmp(name, "Faac SLH") == 0) {
        made = subghz_protocol_faac_slh_create_data(
            encoder, file, serial, button, counter, seed, maker, radio);
        flipper_format_write_hex(file, "Seed", seed_bytes, sizeof(seed_bytes));
        flipper_format_write_bool(file, "AllowZeroSeed", &(bool){true}, 1);
    } else if(strcmp(name, "Nice FloR-S") == 0) {
        bool nice_one = strcmp(maker, "one") == 0;
        made = subghz_protocol_nice_flor_s_create_data(
            encoder, file, serial, button, counter, radio, nice_one);
    } else if(strcmp(name, "Alutech AT-4N") == 0) {
        made = subghz_protocol_alutech_at_4n_create_data(
            encoder, file, serial, button, counter, radio);
    } else if(strcmp(name, "CAME Atomo") == 0) {
        made = subghz_protocol_came_atomo_create_data(encoder, file, serial, counter, radio);
    } else if(strcmp(name, "Somfy Telis") == 0) {
        made = subghz_protocol_somfy_telis_create_data(
            encoder, file, serial, button, counter, radio);
    } else if(strcmp(name, "Somfy Keytis") == 0) {
        made = subghz_protocol_somfy_keytis_create_data(
            encoder, file, serial, button, counter, radio);
    } else if(strcmp(name, "Security+ 2.0") == 0) {
        made = subghz_protocol_secplus_v2_create_data(
            encoder, file, serial, button, counter, radio);
    } else if(strcmp(name, "Phoenix_V2") == 0) {
        made = subghz_protocol_phoenix_v2_create_data(encoder, file, serial, counter, radio);
    } else {
        refuse("Momentum has no function that makes a new %s", name);
    }
    put_bool("made", made);
    put_file("file", file);
}

// The app does the same here (subghz_txrx.c), in a file that needs all of the radio.
void subghz_txrx_set_preset(
    SubGhzTxRx* app,
    const char* name,
    uint32_t frequency,
    float latitude,
    float longitude,
    uint8_t* data,
    size_t size) {
    furi_string_set(app->preset->name, name);
    app->preset->frequency = frequency;
    app->preset->latitude = latitude;
    app->preset->longitude = longitude;
    app->preset->data = data;
    app->preset->data_size = size;
}

// Every line of "Add manually" that makes a whole key by itself. The others only choose numbers for `create`.
static void by_hand(Words* words) {
    rand_gives = next_number_between(words, 0, INT32_MAX);
    open_list("made");
    for(SetType type = 0; type < SetTypeMAX; type++) {
        GenInfo info;
        subghz_scene_set_type_fill_generation_infos(&info, type);
        if(info.type != GenData) continue;
        SubGhzTxRx app = {
            .environment = environment,
            .receiver = receiver,
            .fff_data = flipper_format_string_alloc(),
            .preset = preset(),
        };
        // As in subghz_scene_set_type.c.
        bool made = info.data.te ?
                        subghz_txrx_gen_data_protocol_and_te(
                            &app, info.mod, info.freq, info.data.name, info.data.key, info.data.bits, info.data.te) :
                        subghz_txrx_gen_data_protocol(
                            &app, info.mod, info.freq, info.data.name, info.data.key, info.data.bits);
        open_object(NULL);
        put_bool("made", made);
        put_file("file", app.fff_data);
        close_object();
    }
    close_list();
}

static void put_code(const char* key, uint64_t code, size_t bytes) {
    uint8_t big_endian[sizeof(code)];
    for(size_t i = 0; i < bytes; i++) {
        big_endian[i] = code >> 8 * (bytes - 1 - i);
    }
    put_hex(key, big_endian, bytes);
}

static uint64_t next_code(Words* words, size_t size) {
    uint8_t bytes[sizeof(uint64_t)];
    if(next_hex(words, bytes, size) != size) refuse("a code needs %zu bytes", size);
    uint64_t code = 0;
    for(size_t i = 0; i < size; i++) {
        code = code << 8 | bytes[i];
    }
    return code;
}

static void keeloq(Words* words) {
    uint32_t data = next_code(words, 4);
    uint64_t key = next_code(words, 8);
    uint32_t seed = next_code(words, 4);

    put_code("encrypted", subghz_protocol_keeloq_common_encrypt(data, key), 4);
    put_code("decrypted", subghz_protocol_keeloq_common_decrypt(data, key), 4);
    put_code("normal", subghz_protocol_keeloq_common_normal_learning(data, key), 8);
    put_code("secure", subghz_protocol_keeloq_common_secure_learning(data, seed, key), 8);
    put_code("magic_xor_1", subghz_protocol_keeloq_common_magic_xor_type1_learning(data, key), 8);
    put_code("faac", subghz_protocol_keeloq_common_faac_learning(seed, key), 8);
    put_code("magic_serial_1", subghz_protocol_keeloq_common_magic_serial_type1_learning(data, key), 8);
    put_code("magic_serial_2", subghz_protocol_keeloq_common_magic_serial_type2_learning(data, key), 8);
    put_code("magic_serial_3", subghz_protocol_keeloq_common_magic_serial_type3_learning(data, key), 8);
}

static void keys(void) {
    open_list("keys");
    for
        M_EACH(
            key,
            *subghz_keystore_get_data(subghz_environment_get_keystore(environment)),
            SubGhzKeyArray_t) {
            open_object(NULL);
            put_text("name", furi_string_get_cstr(key->name));
            put_number("learning", key->type);
            put_code("key", key->key, 8);
            close_object();
        }
    close_list();
}

static void put_flags(const char* key, uint32_t flags, const char* const* names, size_t count) {
    open_list(key);
    for(size_t i = 0; i < count; i++) {
        if(flags >> i & 1) put_text(NULL, names[i]);
    }
    close_list();
}

static void protocols(void) {
    static const char* const flags[] = {
        "raw", "decode", "315", "433", "868", "AM", "FM", "save", "load", "send", "bin_raw"};
    static const char* const filters[] = {
        "cars", "alarms", "sensors", "princeton", "nice_flor_s", "weather", "tpms"};
    static const char* const types[] = {
        "unknown", "static", "dynamic", "raw", "weather", "custom", "bin_raw"};

    open_list("protocols");
    for(size_t i = 0; i < subghz_protocol_registry_count(&subghz_protocol_registry); i++) {
        const SubGhzProtocol* protocol =
            subghz_protocol_registry_get_by_index(&subghz_protocol_registry, i);
        open_object(NULL);
        put_text("protocol", protocol->name);
        put_text("type", types[protocol->type]);
        put_flags("flags", protocol->flag, flags, COUNT_OF(flags));
        put_flags("filters", protocol->filter, filters, COUNT_OF(filters));
        put_bool("can_be_sent", protocol->encoder && protocol->encoder->alloc);
        close_object();
    }
    close_list();
}

void answer_subghz(Words* words) {
    const char* question = next_name(words);
    bool is_weather = strcmp(question, "weather") == 0;
    start(is_weather ? &weather_registry : &subghz_protocol_registry);
    if(is_weather) question = next_name(words);
    if(strcmp(question, "decode") == 0) {
        decode(words);
    } else if(strcmp(question, "encode") == 0) {
        encode(words);
    } else if(strcmp(question, "use") == 0) {
        subghz_use(words);
    } else if(strcmp(question, "play") == 0) {
        subghz_play(words);
    } else if(strcmp(question, "capture") == 0) {
        subghz_capture(words);
    } else if(strcmp(question, "binraw") == 0) {
        subghz_binraw(words);
    } else if(strcmp(question, "show") == 0) {
        show(words);
    } else if(strcmp(question, "create") == 0) {
        create(words);
    } else if(strcmp(question, "by-hand") == 0) {
        by_hand(words);
    } else if(strcmp(question, "keeloq") == 0) {
        keeloq(words);
    } else if(strcmp(question, "keys") == 0) {
        keys();
    } else if(strcmp(question, "protocols") == 0) {
        protocols();
    } else {
        refuse("subghz cannot %s", question);
    }
}
