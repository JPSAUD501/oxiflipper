// SPDX-License-Identifier: GPL-3.0-only
// MIFARE Ultralight, NTAG and Type 4 Tags: Momentum's readers and cards, and what it says of an NDEF message. A reader
// hears the answers that are in the request. Where the request has none, a card of Momentum's own answers, if there is one.
//
// The Ultralights talk in frames. A Type 4 Tag talks in whole commands here, because src/nfc_base.c has the blocks below.
#include "oracle.h"

#include <applications/main/nfc/helpers/mf_ultralight_auth.h>
#include <applications/main/nfc/plugins/supported_cards/nfc_supported_card_plugin.h>
#include <flipper_application/flipper_application.h>
#include <flipper_format/flipper_format.h>
#include <nfc/helpers/iso14443_crc.h>
#include <nfc/nfc_device.h>
#include <nfc/protocols/iso14443_3a/iso14443_3a_listener_i.h>
#include <nfc/protocols/iso14443_3a/iso14443_3a_poller_i.h>
#include <nfc/protocols/iso14443_4a/iso14443_4a_listener_i.h>
#include <nfc/protocols/iso14443_4a/iso14443_4a_poller_i.h>
#include <nfc/protocols/mf_ultralight/mf_ultralight_listener_defs.h>
#include <nfc/protocols/mf_ultralight/mf_ultralight_listener_i.h>
#include <nfc/protocols/mf_ultralight/mf_ultralight_poller_defs.h>
#include <nfc/protocols/mf_ultralight/mf_ultralight_poller_i.h>
#include <nfc/protocols/nfc_listener_base.h>
#include <nfc/protocols/nfc_poller_base.h>
#include <nfc/protocols/ntag4xx/ntag4xx_poller.h>
#include <nfc/protocols/ntag4xx/ntag4xx_poller_defs.h>
#include <nfc/protocols/type_4_tag/type_4_tag_listener_defs.h>
#include <nfc/protocols/type_4_tag/type_4_tag_poller.h>
#include <nfc/protocols/type_4_tag/type_4_tag_poller_defs.h>
#include <stdio.h>
#include <string.h>

#define INPUT_PATH     "/ext/in.nfc"
#define SAVED_PATH     "/ext/out.nfc"
#define BYTES_CAPACITY 512
/** More than any reader needs. Past it, one asks the same for ever. */
#define MOST_STEPS     20000

extern const NfcPollerBase nfc_poller_iso14443_3a;
extern const NfcListenerBase nfc_listener_iso14443_3a;

/** The same parser, built once for each place where a message can be. */
const FlipperAppPluginDescriptor* ndef_of_ultralight(void);
const FlipperAppPluginDescriptor* ndef_of_classic(void);
const FlipperAppPluginDescriptor* ndef_of_slix(void);
const FlipperAppPluginDescriptor* ndef_of_type_4(void);

struct Nfc {
    bool is_there;
};
static Nfc radio = {.is_there = true};

/** What is in the field. Each request has a process of its own, so there is one. */
static struct {
    /** What the card says, one word for each question. */
    Words* answers;
    /** Momentum's card, if there is one. */
    Iso14443_3aListener* tag;
    void* type_4;
    bool is_asleep;
    /** What Momentum's card just said. */
    BitBuffer* said;
    bool has_said;
} air;

static void put_line(const char* who, const uint8_t* bytes, size_t bits) {
    char line[2 * BYTES_CAPACITY + 64];
    size_t end = snprintf(line, sizeof(line), "%s ", who);
    for(size_t i = 0; i < (bits + 7) / 8; i++) {
        end += snprintf(line + end, sizeof(line) - end, "%02X", bytes[i]);
    }
    if(bits % 8) snprintf(line + end, sizeof(line) - end, "/%zu", bits);
    put_text(NULL, line);
}

static void put_buffer(const char* who, const BitBuffer* buffer) {
    put_line(who, bit_buffer_get_data(buffer), bit_buffer_get_size(buffer));
}

/** Reads the bytes of a word. With a + in front, the checksum goes after them. With /4 behind, it has 4 bits. */
static void read_frame(char* word, BitBuffer* frame) {
    bool is_checked = *word == '+';
    char* bits = strchr(word, '/');
    if(bits) *bits++ = 0;
    Words words = {word + is_checked};
    uint8_t bytes[BYTES_CAPACITY];
    size_t size = next_hex(&words, bytes, sizeof(bytes) - ISO14443_CRC_SIZE);
    bit_buffer_copy_bytes(frame, bytes, size);
    if(is_checked) iso14443_crc_append(Iso14443CrcTypeA, frame);
    if(bits) bit_buffer_set_size(frame, strtoul(bits, NULL, 10));
}

static NfcDevice* next_card(Words* words) {
    Word text = next_word(words);
    if(strcmp(text.bytes, "-") == 0) return NULL;
    card_put(INPUT_PATH, text.bytes, text.size);
    NfcDevice* device = nfc_device_alloc();
    if(!nfc_device_load(device, INPUT_PATH)) refuse("there is no card in the file");
    return device;
}

static void put_card(const char* key, NfcDevice* device) {
    furi_check(nfc_device_save(device, SAVED_PATH));
    size_t size;
    const uint8_t* bytes = card_get(SAVED_PATH, &size);
    put_bytes_as_text(key, bytes, size);
}

// The card.

NfcError nfc_listener_tx(Nfc* nfc, const BitBuffer* answer) {
    UNUSED(nfc);
    bit_buffer_copy(air.said, answer);
    air.has_said = true;
    return NfcErrorNone;
}

NfcError nfc_iso14443a_listener_set_col_res_data(Nfc* nfc, uint8_t* uid, uint8_t uid_len, uint8_t* atqa, uint8_t sak) {
    UNUSED(nfc);
    UNUSED(uid);
    UNUSED(uid_len);
    UNUSED(atqa);
    UNUSED(sak);
    return NfcErrorNone;
}

Iso14443_4aError iso14443_4a_listener_send_block(Iso14443_4aListener* listener, const BitBuffer* answer) {
    UNUSED(listener);
    bit_buffer_copy(air.said, answer);
    air.has_said = true;
    return Iso14443_4aErrorNone;
}

static NfcCommand tell_the_password(NfcGenericEvent event, void* context) {
    UNUSED(context);
    const MfUltralightListenerEvent* heard = event.event_data;
    if(heard->type == MfUltralightListenerEventTypeAuth) {
        put_line("password", heard->data->password.data, 8 * sizeof(heard->data->password.data));
    }
    return NfcCommandContinue;
}

static void put_in_the_field(NfcDevice* device) {
    air.said = bit_buffer_alloc(BYTES_CAPACITY);
    NfcProtocol protocol = nfc_device_get_protocol(device);
    void* data = (void*)nfc_device_get_data(device, protocol);
    if(protocol == NfcProtocolMfUltralight) {
        Iso14443_3aData* identity = (Iso14443_3aData*)nfc_device_get_data(device, NfcProtocolIso14443_3a);
        air.tag = nfc_listener_iso14443_3a.alloc(&radio, identity);
        void* above = mf_ultralight_listener.alloc(air.tag, data);
        mf_ultralight_listener.set_callback(above, tell_the_password, NULL);
        nfc_listener_iso14443_3a.set_callback(air.tag, mf_ultralight_listener.run, above);
    } else if(protocol == NfcProtocolType4Tag) {
        static Iso14443_4aListener below;
        air.type_4 = nfc_listener_type_4_tag.alloc(&below, data);
    } else {
        refuse("there is no such card here");
    }
}

static void happens_to_the_card(NfcEventType type, BitBuffer* frame) {
    if(!air.tag) return;
    NfcEvent happened = {.type = type, .data.buffer = frame};
    NfcGenericEvent event = {.protocol = NfcProtocolInvalid, .instance = &radio, .event_data = &happened};
    air.is_asleep = nfc_listener_iso14443_3a.run(event, air.tag) == NfcCommandSleep;
}

/** The answer is in `air.said`, if there is one. */
static void card_hears(const BitBuffer* frame) {
    air.has_said = false;
    BitBuffer* copy = bit_buffer_alloc(BYTES_CAPACITY);
    bit_buffer_copy(copy, frame);
    if(air.tag && !air.is_asleep) happens_to_the_card(NfcEventTypeRxEnd, copy);
    if(air.type_4) {
        Iso14443_4aListenerEventData data = {.buffer = copy};
        Iso14443_4aListenerEvent heard = {.type = Iso14443_4aListenerEventTypeReceivedData, .data = &data};
        // The protocol is what Momentum's own code asks for, and not what comes.
        NfcGenericEvent event = {.protocol = NfcProtocolIso15693_3, .event_data = &heard};
        nfc_listener_type_4_tag.run(event, air.type_4);
    }
}

static void wake(void) {
    put_text(NULL, "wake");
    happens_to_the_card(NfcEventTypeListenerActivated, NULL);
}

static void turn_off(void) {
    put_text(NULL, "off");
    happens_to_the_card(NfcEventTypeFieldOff, NULL);
}

static void be_a_card(Words* words) {
    NfcDevice* device = next_card(words);
    put_in_the_field(device);
    BitBuffer* frame = bit_buffer_alloc(BYTES_CAPACITY);
    open_list("talk");
    if(air.tag) wake();
    while(more_words(words)) {
        char* word = next_word(words).bytes;
        if(strcmp(word, "wake") == 0) {
            wake();
        } else if(strcmp(word, "off") == 0) {
            turn_off();
        } else {
            read_frame(word, frame);
            put_buffer("reader", frame);
            card_hears(frame);
            if(air.has_said) put_buffer("card", air.said);
            if(air.is_asleep) put_text(NULL, "asleep");
        }
    }
    close_list();
    put_card("saved", device);
}

// The reader.

/** Returns false when nothing came. */
static bool ask(const BitBuffer* question, BitBuffer* answer, NfcError* error) {
    put_buffer("reader", question);
    card_hears(question);
    bit_buffer_reset(answer);
    char* word = more_words(air.answers) ? next_word(air.answers).bytes : ".";
    if(strcmp(word, ".") == 0) {
        if(air.has_said) bit_buffer_copy(answer, air.said);
        *error = air.has_said ? NfcErrorNone : NfcErrorTimeout;
    } else if(strcmp(word, "-") == 0) {
        *error = NfcErrorTimeout;
    } else if(strcmp(word, "!") == 0) {
        *error = NfcErrorIncompleteFrame;
    } else {
        BitBuffer* frame = bit_buffer_alloc(BYTES_CAPACITY);
        read_frame(word, frame);
        bit_buffer_copy(answer, frame);
        *error = NfcErrorNone;
    }
    if(*error == NfcErrorNone) {
        put_buffer("card", answer);
    } else {
        put_text(NULL, *error == NfcErrorTimeout ? "card -" : "card !");
    }
    return *error == NfcErrorNone;
}

NfcError nfc_poller_trx(Nfc* nfc, const BitBuffer* question, BitBuffer* answer, uint32_t within) {
    UNUSED(nfc);
    UNUSED(within);
    NfcError error;
    ask(question, answer, &error);
    return error;
}

// A card is chosen without a word here: src/nfc_base.c has that.
_Noreturn static void chosen_elsewhere(void) {
    refuse("nothing is chosen by its number here");
}

NfcError nfc_iso14443a_poller_trx_sdd_frame(Nfc* nfc, const BitBuffer* question, BitBuffer* answer, uint32_t within) {
    UNUSED(nfc);
    UNUSED(question);
    UNUSED(answer);
    UNUSED(within);
    chosen_elsewhere();
}

NfcError nfc_iso14443a_poller_trx_short_frame(
    Nfc* nfc,
    NfcIso14443aShortFrame question,
    BitBuffer* answer,
    uint32_t within) {
    UNUSED(nfc);
    UNUSED(question);
    UNUSED(answer);
    UNUSED(within);
    chosen_elsewhere();
}

NfcError
    nfc_iso14443a_poller_trx_custom_parity(Nfc* nfc, const BitBuffer* question, BitBuffer* answer, uint32_t within) {
    UNUSED(nfc);
    UNUSED(question);
    UNUSED(answer);
    UNUSED(within);
    refuse("nothing here has a parity of its own");
}

NfcError nfc_iso14443a_listener_tx_custom_parity(Nfc* nfc, const BitBuffer* answer) {
    return nfc_listener_tx(nfc, answer);
}

void nfc_config(Nfc* nfc, NfcMode mode, NfcTech tech) {
    UNUSED(nfc);
    UNUSED(mode);
    UNUSED(tech);
}

// How long the radio waits before it sends. That is the same for every card.
#define SETS_A_TIME(name)                \
    void name(Nfc* nfc, uint32_t time) { \
        UNUSED(nfc);                     \
        UNUSED(time);                    \
    }
SETS_A_TIME(nfc_set_fdt_poll_fc)
SETS_A_TIME(nfc_set_fdt_listen_fc)
SETS_A_TIME(nfc_set_mask_receive_time_fc)
SETS_A_TIME(nfc_set_fdt_poll_poll_us)
SETS_A_TIME(nfc_set_guard_time_us)

Iso14443_4aError
    iso14443_4a_poller_send_block(Iso14443_4aPoller* poller, const BitBuffer* command, BitBuffer* answer) {
    UNUSED(poller);
    NfcError error;
    if(ask(command, answer, &error)) return Iso14443_4aErrorNone;
    return error == NfcErrorTimeout ? Iso14443_4aErrorTimeout : Iso14443_4aErrorProtocol;
}

Iso14443_4aError iso14443_4a_poller_halt(Iso14443_4aPoller* poller) {
    UNUSED(poller);
    put_text(NULL, "goodbye");
    return Iso14443_4aErrorNone;
}

const Iso14443_4aData* iso14443_4a_poller_get_data(Iso14443_4aPoller* poller) {
    return poller->data;
}

/** What an app of Momentum's tells a reader, and what came out. */
typedef struct {
    MfUltralightPollerMode mode;
    /** Passwords and keys. The first one is for when it asks once. */
    Words secrets;
    const MfUltralightData* to_write;
    const char* outcome;
    MfUltralightError error;
} UltralightApp;

static bool next_secret(UltralightApp* app, MfUltralightPollerEventData* data) {
    char* text = strsep(&app->secrets.rest, ",");
    data->key_request_data.key_provided = false;
    if(!text || strcmp(text, "-") == 0) return false;
    Words words = {text};
    uint8_t bytes[MF_ULTRALIGHT_C_AUTH_DES_KEY_SIZE] = {0};
    size_t size = next_hex(&words, bytes, sizeof(bytes));
    if(size == MF_ULTRALIGHT_AUTH_PASSWORD_SIZE) {
        memcpy(data->auth_context.password.data, bytes, size);
    } else if(size == sizeof(bytes)) {
        memcpy(data->key_request_data.key.data, bytes, size);
        data->key_request_data.key_provided = true;
    } else {
        refuse("a password has 4 bytes, and a key 16");
    }
    return true;
}

static NfcCommand tell_the_app(NfcGenericEvent event, void* context) {
    UltralightApp* app = context;
    MfUltralightPollerEvent* happened = event.event_data;
    switch(happened->type) {
    case MfUltralightPollerEventTypeRequestMode:
        happened->data->poller_mode = app->mode;
        break;
    case MfUltralightPollerEventTypeAuthRequest:
        if(app->mode == MfUltralightPollerModeDictAttack) {
            happened->data->key_request_data.key_provided = false;
            happened->data->auth_context.skip_auth = false;
        } else {
            happened->data->auth_context.skip_auth = !next_secret(app, happened->data);
        }
        break;
    case MfUltralightPollerEventTypeRequestKey:
        next_secret(app, happened->data);
        break;
    case MfUltralightPollerEventTypeRequestWriteData:
        happened->data->write_data = app->to_write;
        break;
    case MfUltralightPollerEventTypeReadSuccess:
        app->outcome = "read";
        if(app->mode != MfUltralightPollerModeWrite) return NfcCommandStop;
        break;
    case MfUltralightPollerEventTypeReadFailed:
    case MfUltralightPollerEventTypeWriteFail:
        app->error = happened->data->error;
        app->outcome = "failed";
        return NfcCommandStop;
    case MfUltralightPollerEventTypeCardMismatch:
        app->outcome = "another kind";
        return NfcCommandStop;
    case MfUltralightPollerEventTypeCardLocked:
        app->outcome = "locked";
        return NfcCommandStop;
    case MfUltralightPollerEventTypeWriteSuccess:
        app->outcome = "written";
        return NfcCommandStop;
    default:
        break;
    }
    return NfcCommandContinue;
}

static void put_outcome(const char* outcome, int error) {
    put_text("outcome", outcome);
    if(strcmp(outcome, "failed") == 0) put_number("error", error);
}

/** ultralight read|keys|write CARD SECRETS|WHAT ANSWERS… */
static void read_an_ultralight(Words* words) {
    const char* what = next_name(words);
    NfcDevice* card = next_card(words);
    if(card) put_in_the_field(card);
    UltralightApp app = {.mode = MfUltralightPollerModeRead, .outcome = "nothing"};
    if(strcmp(what, "write") == 0) {
        app.mode = MfUltralightPollerModeWrite;
        app.to_write = nfc_device_get_data(next_card(words), NfcProtocolMfUltralight);
        app.secrets.rest = "-";
    } else {
        if(strcmp(what, "keys") == 0) app.mode = MfUltralightPollerModeDictAttack;
        app.secrets.rest = next_word(words).bytes;
    }
    air.answers = words;

    Iso14443_3aPoller* below = nfc_poller_iso14443_3a.alloc(&radio);
    if(card) iso14443_3a_copy(below->data, nfc_device_get_data(card, NfcProtocolIso14443_3a));
    MfUltralightPoller* reader = mf_ultralight_poller.alloc(below);
    mf_ultralight_poller.set_callback(reader, tell_the_app, &app);
    Iso14443_3aPollerEventData data = {.error = Iso14443_3aErrorNone};
    Iso14443_3aPollerEvent ready = {.type = Iso14443_3aPollerEventTypeReady, .data = &data};
    NfcGenericEvent event = {.protocol = NfcProtocolIso14443_3a, .instance = below, .event_data = &ready};

    open_list("talk");
    for(int step = 0;; step++) {
        if(step == MOST_STEPS) refuse("it never ends");
        if(below->state != Iso14443_3aPollerStateActivated) {
            wake();
            below->state = Iso14443_3aPollerStateActivated;
        }
        NfcCommand command = mf_ultralight_poller.run(event, reader);
        if(command == NfcCommandStop) break;
        if(command == NfcCommandReset) {
            turn_off();
            below->state = Iso14443_3aPollerStateIdle;
        }
    }
    close_list();

    put_outcome(app.outcome, app.error);
    NfcDevice* read = nfc_device_alloc();
    nfc_device_set_data(read, NfcProtocolMfUltralight, mf_ultralight_poller.get_data(reader));
    put_card("saved", read);
    if(card) put_card("card", card);
}

typedef struct {
    const Type4TagData* to_write;
    const char* outcome;
    int error;
} Type4App;

static NfcCommand tell_the_type_4_app(NfcGenericEvent event, void* context) {
    Type4App* app = context;
    Type4TagPollerEvent* happened = event.event_data;
    switch(happened->type) {
    case Type4TagPollerEventTypeRequestMode:
        happened->data->poller_mode.mode = app->to_write ? Type4TagPollerModeWrite : Type4TagPollerModeRead;
        happened->data->poller_mode.data = app->to_write;
        return NfcCommandContinue;
    case Type4TagPollerEventTypeReadSuccess:
        app->outcome = "read";
        break;
    case Type4TagPollerEventTypeWriteSuccess:
        app->outcome = "written";
        break;
    default:
        app->outcome = "failed";
        app->error = happened->data->error;
    }
    return NfcCommandStop;
}

static NfcCommand tell_the_ntag4xx_app(NfcGenericEvent event, void* context) {
    Type4App* app = context;
    const Ntag4xxPollerEvent* happened = event.event_data;
    app->outcome = happened->type == Ntag4xxPollerEventTypeReadSuccess ? "read" : "failed";
    if(happened->type != Ntag4xxPollerEventTypeReadSuccess) app->error = happened->data->error;
    return NfcCommandStop;
}

/** type4 read|write|version CARD [WHAT] ANSWERS… */
static void read_a_type_4(Words* words) {
    const char* what = next_name(words);
    NfcDevice* card = next_card(words);
    if(card) put_in_the_field(card);
    Type4App app = {.outcome = "nothing"};
    const NfcPollerBase* kind = &type_4_tag_poller;
    NfcProtocol protocol = NfcProtocolType4Tag;
    NfcGenericCallback callback = tell_the_type_4_app;
    if(strcmp(what, "write") == 0) {
        app.to_write = nfc_device_get_data(next_card(words), NfcProtocolType4Tag);
    } else if(strcmp(what, "version") == 0) {
        kind = &ntag4xx_poller;
        protocol = NfcProtocolNtag4xx;
        callback = tell_the_ntag4xx_app;
    }
    air.answers = words;

    Iso14443_4aPoller below = {.data = iso14443_4a_alloc()};
    if(card) iso14443_4a_copy(below.data, nfc_device_get_data(card, NfcProtocolIso14443_4a));
    void* reader = kind->alloc(&below);
    kind->set_callback(reader, callback, &app);
    Iso14443_4aPollerEvent ready = {.type = Iso14443_4aPollerEventTypeReady};
    NfcGenericEvent event = {.protocol = NfcProtocolIso14443_4a, .instance = &below, .event_data = &ready};

    open_list("talk");
    for(int step = 0; kind->run(event, reader) != NfcCommandStop; step++) {
        if(step == MOST_STEPS) refuse("it never ends");
    }
    close_list();

    put_outcome(app.outcome, app.error);
    NfcDevice* read = nfc_device_alloc();
    nfc_device_set_data(read, protocol, kind->get_data(reader));
    put_card("saved", read);
    if(card) put_card("card", card);
}

static void password(Words* words) {
    const char* maker = next_name(words);
    uint8_t uid[10];
    size_t size = next_hex(words, uid, sizeof(uid));
    MfUltralightAuth* auth = mf_ultralight_auth_alloc();
    bool has_one;
    if(strcmp(maker, "amiibo") == 0) {
        has_one = mf_ultralight_generate_amiibo_pass(auth, uid, size);
    } else if(strcmp(maker, "xiaomi") == 0) {
        has_one = mf_ultralight_generate_xiaomi_pass(auth, uid, size);
    } else {
        refuse("there is no maker %s", maker);
    }
    if(has_one) put_hex("password", auth->password.data, sizeof(auth->password.data));
}

static void ndef(Words* words) {
    NfcDevice* device = next_card(words);
    const FlipperAppPluginDescriptor* (*const parsers[])(void) = {
        ndef_of_ultralight, ndef_of_classic, ndef_of_slix, ndef_of_type_4};
    for(size_t i = 0; i < COUNT_OF(parsers); i++) {
        const NfcSupportedCardsPlugin* parser = parsers[i]()->entry_point;
        if(parser->protocol != nfc_device_get_protocol(device)) continue;
        FuriString* text = furi_string_alloc();
        bool has_one = parser->parse(device, text);
        put_bool("has_message", has_one);
        put_bytes_as_text("text", furi_string_get_cstr(text), furi_string_size(text));
        return;
    }
    refuse("no message is looked for in this card");
}

void answer_nfc_ultralight(Words* words) {
    static const struct {
        const char* name;
        void (*answer)(Words* words);
    } questions[] = {
        {"card", be_a_card},
        {"ultralight", read_an_ultralight},
        {"type4", read_a_type_4},
        {"password", password},
        {"ndef", ndef},
    };

    const char* name = next_name(words);
    for(size_t i = 0; i < COUNT_OF(questions); i++) {
        if(strcmp(questions[i].name, name) == 0) {
            questions[i].answer(words);
            return;
        }
    }
    refuse("there is no question %s", name);
}
