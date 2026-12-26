// SPDX-License-Identifier: GPL-3.0-only
// What an NFC card holds, how a file keeps it, and the ciphers that need no radio.
#include "nfc.h"

#include <flipper_format/flipper_format.h>
#include <nfc/helpers/crypto1.h>
#include <nfc/helpers/felica_crc.h>
#include <nfc/helpers/iso13239_crc.h>
#include <nfc/helpers/iso14443_crc.h>
#include <nfc/helpers/nfc_data_generator.h>
#include <nfc/protocols/felica/felica.h>
#include <nfc/protocols/iso14443_3b/iso14443_3b_i.h>
#include <nfc/protocols/iso14443_4a/iso14443_4a_i.h>
#include <nfc/protocols/iso15693_3/iso15693_3_i.h>
#include <nfc/protocols/mf_classic/mf_classic.h>
#include <nfc/protocols/mf_desfire/mf_desfire_i.h>
#include <nfc/protocols/mf_ultralight/mf_ultralight.h>
#include <nfc/protocols/slix/slix.h>
#include <string.h>

#define INPUT_PATH     "/ext/in.nfc"
#define SAVED_PATH     "/ext/out.nfc"
#define BYTES_CAPACITY 512

static void put_saved(void) {
    size_t size;
    const uint8_t* bytes = card_get(SAVED_PATH, &size);
    put_bytes_as_text("saved", bytes, size);
}

void put_device(NfcDevice* device) {
    NfcProtocol protocol = nfc_device_get_protocol(device);
    size_t uid_size;
    const uint8_t* uid = nfc_device_get_uid(device, &uid_size);
    put_text("protocol", nfc_device_get_protocol_name(protocol));
    put_text("name", nfc_device_get_name(device, NfcDeviceNameTypeFull));
    put_text("short_name", nfc_device_get_name(device, NfcDeviceNameTypeShort));
    put_hex("uid", uid, uid_size);

    furi_check(nfc_device_save(device, SAVED_PATH));
    put_saved();

    NfcDevice* again = nfc_device_alloc();
    put_bool("same_again", nfc_device_load(again, SAVED_PATH) && nfc_device_is_equal(device, again));
}

NfcDevice* next_device(Words* words) {
    Word text = next_word(words);
    card_put(INPUT_PATH, text.bytes, text.size);
    NfcDevice* device = nfc_device_alloc();
    return nfc_device_load(device, INPUT_PATH) ? device : NULL;
}

static void file(Words* words) {
    NfcDevice* device = next_device(words);
    if(device) put_device(device);
}

static void blank(Words* words) {
    const char* name = next_name(words);
    for(NfcDataGeneratorType type = 0; type < NfcDataGeneratorTypeNum; type++) {
        if(strcmp(nfc_data_generator_get_name(type), name) == 0) {
            NfcDevice* device = nfc_device_alloc();
            nfc_data_generator_fill_data(type, device);
            put_device(device);
            return;
        }
    }
    refuse("there is no blank card %s", name);
}

static void blanks(Words* words) {
    (void)words;
    open_list("blanks");
    for(NfcDataGeneratorType type = 0; type < NfcDataGeneratorTypeNum; type++) {
        put_text(NULL, nfc_data_generator_get_name(type));
    }
    close_list();
}

static BitBuffer* next_buffer(Words* words) {
    uint8_t bytes[BYTES_CAPACITY];
    size_t size = next_hex(words, bytes, sizeof(bytes));
    BitBuffer* buffer = bit_buffer_alloc(BYTES_CAPACITY + 2);
    bit_buffer_copy_bytes(buffer, bytes, size);
    return buffer;
}

static void put_buffer(const char* key, const BitBuffer* buffer) {
    put_hex(key, bit_buffer_get_data(buffer), bit_buffer_get_size_bytes(buffer));
}

// One digit per byte: the bit that goes over the air after it.
static void put_parity(const char* key, const BitBuffer* buffer) {
    char bits[BYTES_CAPACITY + 1] = {0};
    for(size_t i = 0; i < bit_buffer_get_size_bytes(buffer); i++) {
        bits[i] = '0' + (bit_buffer_get_parity(buffer)[i / 8] >> (i % 8) & 1);
    }
    put_text(key, bits);
}

static void crc(Words* words) {
    const char* kind = next_name(words);
    BitBuffer* buffer = next_buffer(words);
    if(strcmp(kind, "iso14443a") == 0) {
        iso14443_crc_append(Iso14443CrcTypeA, buffer);
    } else if(strcmp(kind, "iso14443b") == 0) {
        iso14443_crc_append(Iso14443CrcTypeB, buffer);
    } else if(strcmp(kind, "iso13239") == 0) {
        iso13239_crc_append(Iso13239CrcTypeDefault, buffer);
    } else if(strcmp(kind, "picopass") == 0) {
        iso13239_crc_append(Iso13239CrcTypePicopass, buffer);
    } else if(strcmp(kind, "felica") == 0) {
        felica_crc_append(buffer);
    } else {
        refuse("there is no crc %s", kind);
    }
    put_hex("crc", bit_buffer_get_data(buffer) + bit_buffer_get_size_bytes(buffer) - 2, 2);
}

static void next_exactly(Words* words, void* bytes, size_t size) {
    if(next_hex(words, bytes, size) != size) refuse("it has to have %zu bytes", size);
}

static uint32_t big_endian(const uint8_t* bytes) {
    return (uint32_t)bytes[0] << 24 | bytes[1] << 16 | bytes[2] << 8 | bytes[3];
}

static void put_word(const char* key, uint32_t word) {
    uint8_t bytes[] = {word >> 24, word >> 16, word >> 8, word};
    put_hex(key, bytes, sizeof(bytes));
}

// A reader of MIFARE Classic that logs in, and then sends one more frame. In a nested login the card sends its nonce
// encrypted too.
static void crypto1(Words* words) {
    MfClassicKey key;
    uint8_t uid[4], card_nonce[4], reader_nonce[4];
    next_exactly(words, key.data, sizeof(key.data));
    next_exactly(words, uid, sizeof(uid));
    next_exactly(words, card_nonce, sizeof(card_nonce));
    next_exactly(words, reader_nonce, sizeof(reader_nonce));
    BitBuffer* frame = next_buffer(words);
    bool nested = more_words(words) && strcmp(next_name(words), "nested") == 0;

    uint64_t key_number = 0;
    for(size_t i = 0; i < sizeof(key.data); i++) {
        key_number = key_number << 8 | key.data[i];
    }
    uint32_t nonce = big_endian(card_nonce);
    Crypto1 cipher;

    if(nested) {
        crypto1_init(&cipher, key_number);
        uint32_t encrypted = nonce ^ crypto1_word(&cipher, nonce ^ big_endian(uid), 0);
        put_word("nonce", encrypted);
        for(size_t i = 0; i < sizeof(card_nonce); i++) {
            card_nonce[i] = encrypted >> (24 - 8 * i);
        }
        furi_check(crypto1_decrypt_nt_enc(big_endian(uid), encrypted, key) == nonce);
    }

    BitBuffer* out = bit_buffer_alloc(BYTES_CAPACITY);
    crypto1_encrypt_reader_nonce(
        &cipher, key_number, big_endian(uid), card_nonce, reader_nonce, out, nested);
    put_buffer("reader", out);
    put_parity("reader_parity", out);
    put_word("card", crypto1_prng_successor(nonce, 96) ^ crypto1_word(&cipher, 0, 0));
    crypto1_encrypt(&cipher, NULL, frame, out);
    put_buffer("frame", out);
    put_parity("frame_parity", out);
}

static void nonce(Words* words) {
    uint8_t bytes[4];
    next_exactly(words, bytes, sizeof(bytes));
    int64_t steps = next_number(words);
    put_word("after", crypto1_prng_successor(big_endian(bytes), steps));
    put_bool("weak", crypto1_is_weak_prng_nonce(big_endian(bytes)));
}

// What each key of a MIFARE Classic sector may do with a block, given the access bits of the sector.
static void access(Words* words) {
    static const struct {
        const char* name;
        MfClassicAction action;
    } actions[] = {
        {"read", MfClassicActionDataRead},
        {"write", MfClassicActionDataWrite},
        {"increment", MfClassicActionDataInc},
        {"decrement", MfClassicActionDataDec},
        {"read_a", MfClassicActionKeyARead},
        {"write_a", MfClassicActionKeyAWrite},
        {"read_b", MfClassicActionKeyBRead},
        {"write_b", MfClassicActionKeyBWrite},
        {"read_bits", MfClassicActionACRead},
        {"write_bits", MfClassicActionACWrite},
    };
    int64_t block = next_number(words);
    if(block < 0 || block > 255) refuse("a card has no such block");
    MfClassicData* data = mf_classic_alloc();
    MfClassicSectorTrailer* trailer =
        mf_classic_get_sector_trailer_by_sector(data, mf_classic_get_sector_by_block(block));
    next_exactly(words, trailer->access_bits.data, 3);

    for(MfClassicKeyType key = MfClassicKeyTypeA; key <= MfClassicKeyTypeB; key++) {
        open_list(key == MfClassicKeyTypeA ? "a" : "b");
        for(size_t i = 0; i < COUNT_OF(actions); i++) {
            if(mf_classic_is_allowed_access(data, block, key, actions[i].action)) {
                put_text(NULL, actions[i].name);
            }
        }
        close_list();
    }
    put_bool("value", !mf_classic_is_sector_trailer(block) && mf_classic_is_value_block(trailer, block));
}

// Which card an NTAG or an Ultralight says it is.
static void version(Words* words) {
    MfUltralightData* data = mf_ultralight_alloc();
    next_exactly(words, &data->version, sizeof(data->version));
    data->type = mf_ultralight_get_type_by_version(&data->version);
    put_text("name", mf_ultralight_get_device_name(data, NfcDeviceNameTypeFull));
    put_number("pages", mf_ultralight_get_pages_total(data->type));
}

// The answer of a card, and the lines of a file that keep what was understood.
static void parse(Words* words) {
    const char* kind = next_name(words);
    BitBuffer* buffer = next_buffer(words);
    FlipperFormat* format = flipper_format_file_alloc(furi_record_open(RECORD_STORAGE));
    furi_check(flipper_format_file_open_always(format, SAVED_PATH));
    bool parsed = false;

    if(strcmp(kind, "ats") == 0) {
        Iso14443_4aData* data = iso14443_4a_alloc();
        parsed = iso14443_4a_ats_parse(&data->ats_data, buffer);
        if(parsed) furi_check(iso14443_4a_save(data, format));
    } else if(strcmp(kind, "iso15693_system_info") == 0) {
        Iso15693_3Data* data = iso15693_3_alloc();
        parsed = iso15693_3_system_info_response_parse(&data->system_info, buffer) ==
                 Iso15693_3ErrorNone;
        size_t blocks = data->system_info.block_count;
        if(parsed && blocks) {
            simple_array_init(data->block_data, blocks * data->system_info.block_size);
            simple_array_init(data->block_security, blocks);
        }
        if(parsed) furi_check(iso15693_3_save(data, format));
    } else if(strcmp(kind, "desfire_key_settings") == 0) {
        MfDesfireKeySettings settings = {0};
        parsed = mf_desfire_key_settings_parse(&settings, buffer);
        if(parsed) furi_check(mf_desfire_key_settings_save(&settings, "PICC", format));
    } else if(strcmp(kind, "desfire_file_settings") == 0) {
        MfDesfireFileSettings settings = {0};
        parsed = mf_desfire_file_settings_parse(&settings, buffer);
        if(parsed) furi_check(mf_desfire_file_settings_save(&settings, "File", format));
    } else {
        refuse("there is no answer %s", kind);
    }
    flipper_format_free(format);
    if(parsed) put_saved();
}

// What Momentum says that one may do with a card, given its ATS or the three bytes of its ATQB that say how it talks.
static void terms(Words* words) {
    static const struct {
        const char* name;
        Iso14443_4aBitRate a;
        Iso14443_3bBitRate b;
    } rates[] = {
        {"106", Iso14443_4aBitRateBoth106Kbit, Iso14443_3bBitRateBoth106Kbit},
        {"card-212", Iso14443_4aBitRatePiccToPcd212Kbit, Iso14443_3bBitRatePiccToPcd212Kbit},
        {"card-424", Iso14443_4aBitRatePiccToPcd424Kbit, Iso14443_3bBitRatePiccToPcd424Kbit},
        {"card-848", Iso14443_4aBitRatePiccToPcd848Kbit, Iso14443_3bBitRatePiccToPcd848Kbit},
        {"reader-212", Iso14443_4aBitRatePcdToPicc212Kbit, Iso14443_3bBitRatePcdToPicc212Kbit},
        {"reader-424", Iso14443_4aBitRatePcdToPicc424Kbit, Iso14443_3bBitRatePcdToPicc424Kbit},
        {"reader-848", Iso14443_4aBitRatePcdToPicc848Kbit, Iso14443_3bBitRatePcdToPicc848Kbit},
    };
    const char* kind = next_name(words);
    bool is_a = strcmp(kind, "ats") == 0;
    if(!is_a && strcmp(kind, "atqb") != 0) refuse("there are no terms in %s", kind);
    Iso14443_4aData* a = iso14443_4a_alloc();
    Iso14443_3bData* b = iso14443_3b_alloc();
    if(is_a) {
        if(!iso14443_4a_ats_parse(&a->ats_data, next_buffer(words))) refuse("this is no ATS");
    } else {
        next_exactly(words, &b->protocol_info, sizeof(b->protocol_info));
    }
    put_number("longest", is_a ? iso14443_4a_get_frame_size_max(a) : iso14443_3b_get_frame_size_max(b));
    put_number("wait", is_a ? iso14443_4a_get_fwt_fc_max(a) : iso14443_3b_get_fwt_fc_max(b));
    open_list("rates");
    for(size_t i = 0; i < COUNT_OF(rates); i++) {
        if(is_a ? iso14443_4a_supports_bit_rate(a, rates[i].a) : iso14443_3b_supports_bit_rate(b, rates[i].b)) {
            put_text(NULL, rates[i].name);
        }
    }
    close_list();
    put_bool(
        "address",
        is_a ? iso14443_4a_supports_frame_option(a, Iso14443_4aFrameOptionNad) :
               iso14443_3b_supports_frame_option(b, Iso14443_3bFrameOptionNad));
    put_bool(
        "number",
        is_a ? iso14443_4a_supports_frame_option(a, Iso14443_4aFrameOptionCid) :
               iso14443_3b_supports_frame_option(b, Iso14443_3bFrameOptionCid));
}

// What the models of a SLIX can do.
static void slix(Words* words) {
    static const struct {
        const char* name;
        SlixTypeFeatures feature;
    } features[] = {
        {"read", SLIX_TYPE_FEATURE_READ},
        {"write", SLIX_TYPE_FEATURE_WRITE},
        {"privacy", SLIX_TYPE_FEATURE_PRIVACY},
        {"destroy", SLIX_TYPE_FEATURE_DESTROY},
        {"eas", SLIX_TYPE_FEATURE_EAS},
        {"signature", SLIX_TYPE_FEATURE_SIGNATURE},
        {"protection", SLIX_TYPE_FEATURE_PROTECTION},
        {"info", SLIX_TYPE_FEATURE_NFC_SYSTEM_INFO},
    };
    static const char* const models[SlixTypeCount] = {
        [SlixTypeSlix] = "SLIX",
        [SlixTypeSlixS] = "SLIX-S",
        [SlixTypeSlixL] = "SLIX-L",
        [SlixTypeSlix2] = "SLIX2",
    };
    UNUSED(words);
    for(SlixType model = 0; model < SlixTypeCount; model++) {
        open_list(models[model]);
        for(size_t i = 0; i < COUNT_OF(features); i++) {
            if(slix_type_has_features(model, features[i].feature)) put_text(NULL, features[i].name);
        }
        close_list();
    }
}

// How a FeliCa Lite card and its reader prove to each other that they know the key.
static void felica(Words* words) {
    uint8_t card_key[16], challenge[16], counter[3], blocks[4], data[3 * 16], session_key[16], mac[8];
    next_exactly(words, card_key, sizeof(card_key));
    next_exactly(words, challenge, sizeof(challenge));
    next_exactly(words, counter, sizeof(counter));
    size_t block_count = next_hex(words, blocks, sizeof(blocks) - 1);
    if(!block_count) refuse("a card answers with one block at least");
    next_exactly(words, data, block_count * 16);

    mbedtls_des3_context des;
    mbedtls_des3_init(&des);
    felica_calculate_session_key(&des, card_key, challenge, session_key);
    put_hex("session_key", session_key, sizeof(session_key));

    // The reader asks for the signature as one more block, the last one.
    blocks[block_count] = FELICA_BLOCK_INDEX_MAC_A;
    felica_calculate_mac_read(&des, session_key, challenge, blocks, block_count + 1, data, mac);
    put_hex("read_mac", mac, sizeof(mac));
    felica_calculate_mac_write(&des, session_key, challenge, counter, data, mac);
    put_hex("write_mac", mac, sizeof(mac));
}

void answer_nfc(Words* words) {
    static const struct {
        const char* name;
        void (*answer)(Words* words);
    } questions[] = {
        {"file", file},
        {"blank", blank},
        {"blanks", blanks},
        {"crc", crc},
        {"crypto1", crypto1},
        {"nonce", nonce},
        {"access", access},
        {"version", version},
        {"parse", parse},
        {"terms", terms},
        {"slix", slix},
        {"felica", felica},
        {"describe", nfc_describe},
    };
    const char* question = next_name(words);
    for(size_t i = 0; i < COUNT_OF(questions); i++) {
        if(strcmp(questions[i].name, question) == 0) {
            questions[i].answer(words);
            return;
        }
    }
    if(!answer_nfc_talk(question, words)) refuse("nfc cannot %s", question);
}
