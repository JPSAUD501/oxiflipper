// SPDX-License-Identifier: GPL-3.0-only
// Whole readings of a FeliCa card, a tag of ISO15693 or a SLIX, and the emulated cards of all three. The radio is here:
// what comes back is in the request, and what goes out is in the answer.
#include "oracle.h"

#include <flipper_format/flipper_format.h>
#include <nfc/helpers/felica_crc.h>
#include <nfc/helpers/iso13239_crc.h>
#include <nfc/nfc_device.h>
#include <nfc/protocols/felica/felica_listener_i.h>
#include <nfc/protocols/felica/felica_poller_i.h>
#include <nfc/protocols/iso15693_3/iso15693_3_listener_i.h>
#include <nfc/protocols/iso15693_3/iso15693_3_poller_i.h>
#include <nfc/protocols/nfc_listener_base.h>
#include <nfc/protocols/nfc_poller_base.h>
#include <nfc/protocols/slix/slix_listener_i.h>
#include <nfc/protocols/slix/slix_poller_i.h>
#include <stdio.h>
#include <string.h>

#define INPUT_PATH     "/ext/in.nfc"
#define SAVED_PATH     "/ext/out.nfc"
#define BYTES_CAPACITY 512
/** How often a reader can hear nothing after the last answer. Some would go on for ever. */
#define MOST_SILENCE   4
#define MOST_PASSWORDS 8

extern const NfcPollerBase nfc_poller_felica, nfc_poller_iso15693_3, nfc_poller_slix;
extern const NfcListenerBase nfc_listener_felica, nfc_listener_iso15693_3, nfc_listener_slix;

struct Nfc {
    NfcTech tech;
    /** What the card says, one word for each question. */
    Words* answers;
    size_t silences;
};

static void put_line(const char* who, const BitBuffer* frame, const char* after) {
    char line[2 * BYTES_CAPACITY + 64];
    size_t end = snprintf(line, sizeof(line), "%s ", who);
    for(size_t i = 0; i < bit_buffer_get_size_bytes(frame); i++) {
        end += snprintf(line + end, sizeof(line) - end, "%02X", bit_buffer_get_byte(frame, i));
    }
    snprintf(line + end, sizeof(line) - end, "%s", after);
    put_text(NULL, line);
}

/** Reads the bytes of a word. With a + in front, the checksum goes after them, and the length of FeliCa before them. */
static void read_frame(char* word, NfcTech tech, BitBuffer* frame) {
    bool is_checked = *word == '+';
    Words words = {word + is_checked};
    uint8_t bytes[BYTES_CAPACITY];
    size_t size = next_hex(&words, bytes, sizeof(bytes) - 3);
    bit_buffer_reset(frame);
    if(is_checked && tech == NfcTechFelica) bit_buffer_append_byte(frame, size + 1);
    bit_buffer_append_bytes(frame, bytes, size);
    if(!is_checked) return;
    tech == NfcTechFelica ? felica_crc_append(frame) : iso13239_crc_append(Iso13239CrcTypeDefault, frame);
}

NfcError nfc_poller_trx(Nfc* nfc, const BitBuffer* question, BitBuffer* answer, uint32_t within) {
    char after[32];
    snprintf(after, sizeof(after), " within %lu", (unsigned long)within);
    put_line("reader", question, after);

    bit_buffer_reset(answer);
    bool is_over = !more_words(nfc->answers);
    char* word = is_over ? "-" : next_word(nfc->answers).bytes;
    nfc->silences += is_over;
    if(strcmp(word, "-") == 0) {
        put_text(NULL, "card -");
        return NfcErrorTimeout;
    }
    if(strcmp(word, "!") == 0) {
        put_text(NULL, "card !");
        return NfcErrorIncompleteFrame;
    }
    BitBuffer* frame = bit_buffer_alloc(BYTES_CAPACITY);
    read_frame(word, nfc->tech, frame);
    put_line("card", frame, "");
    bit_buffer_copy(answer, frame);
    return NfcErrorNone;
}

NfcError nfc_listener_tx(Nfc* nfc, const BitBuffer* answer) {
    UNUSED(nfc);
    put_line("card", answer, "");
    return NfcErrorNone;
}

NfcError nfc_iso15693_listener_tx_sof(Nfc* nfc) {
    UNUSED(nfc);
    put_text(NULL, "card start");
    return NfcErrorNone;
}

NfcError nfc_felica_listener_set_sensf_res_data(
    Nfc* nfc,
    const uint8_t* idm,
    const uint8_t idm_len,
    const uint8_t* pmm,
    const uint8_t pmm_len,
    const uint16_t system) {
    UNUSED(nfc);
    put_hex("idm", idm, idm_len);
    put_hex("pmm", pmm, pmm_len);
    put_hex("system", &system, sizeof(system));
    return NfcErrorNone;
}

void nfc_felica_listener_timer_anticol_start(Nfc* nfc, uint8_t slot) {
    UNUSED(nfc);
    char line[16];
    snprintf(line, sizeof(line), "slot %u", slot);
    put_text(NULL, line);
}

void nfc_config(Nfc* nfc, NfcMode mode, NfcTech tech) {
    UNUSED(mode);
    nfc->tech = tech;
}

// How long the radio waits before it sends. That is the same for every card.
#define SETS_A_TIME(name)              \
    void name(Nfc* nfc, uint32_t time) { \
        UNUSED(nfc);                   \
        UNUSED(time);                  \
    }
SETS_A_TIME(nfc_set_fdt_poll_fc)
SETS_A_TIME(nfc_set_fdt_listen_fc)
SETS_A_TIME(nfc_set_fdt_poll_poll_us)
SETS_A_TIME(nfc_set_guard_time_us)

static void put_saved(const NfcDevice* device) {
    size_t size = 0;
    const uint8_t* bytes = NULL;
    // A SLIX that said nothing has no type, and cannot be saved.
    if(nfc_device_save((NfcDevice*)device, SAVED_PATH)) bytes = card_get(SAVED_PATH, &size);
    put_bytes_as_text("saved", bytes, size);
}

/** What the app would do: it knows a key, or some passwords. */
typedef struct {
    uint8_t secrets[MOST_PASSWORDS * 4];
    size_t size;
    size_t used;
    const char* end;
} Reader;

static NfcCommand felica_happened(NfcGenericEvent event, void* context) {
    Reader* reader = context;
    const FelicaPollerEvent* what = event.event_data;
    if(what->type == FelicaPollerEventTypeRequestAuthContext) {
        FelicaAuthenticationContext* login = what->data->auth_context;
        login->skip_auth = reader->size == 0;
        memcpy(login->card_key.data, reader->secrets, sizeof(login->card_key.data));
        return NfcCommandContinue;
    }
    reader->end = what->type == FelicaPollerEventTypeReady      ? "whole" :
                  what->type == FelicaPollerEventTypeIncomplete ? "not whole" :
                                                                  "failed";
    return NfcCommandStop;
}

static NfcCommand iso15693_happened(NfcGenericEvent event, void* context) {
    Reader* reader = context;
    const Iso15693_3PollerEvent* what = event.event_data;
    reader->end = what->type == Iso15693_3PollerEventTypeReady ? "whole" : "failed";
    return NfcCommandStop;
}

static NfcCommand slix_happened(NfcGenericEvent event, void* context) {
    Reader* reader = context;
    SlixPollerEvent* what = event.event_data;
    bool has_more = reader->used < reader->size;
    if(what->type == SlixPollerEventTypePrivacyUnlockRequest) {
        SlixPollerEventDataPrivacyUnlockContext* unlock = &what->data->privacy_password;
        unlock->password_set = has_more;
        if(has_more) {
            const uint8_t* bytes = &reader->secrets[reader->used];
            unlock->password = (uint32_t)bytes[0] << 24 | bytes[1] << 16 | bytes[2] << 8 | bytes[3];
            reader->used += 4;
        }
        return NfcCommandContinue;
    }
    if(what->type == SlixPollerEventTypeError && has_more) return NfcCommandContinue;
    reader->end = what->type == SlixPollerEventTypeReady ? "whole" : "failed";
    return NfcCommandStop;
}

/** A reader that does all that it does to a new card. */
static void read_a_card(Words* words) {
    const char* kind = next_name(words);
    Reader reader = {0};
    char* secret = next_word(words).bytes;
    if(strcmp(secret, "-") != 0) {
        Words bytes = {secret};
        reader.size = next_hex(&bytes, reader.secrets, sizeof(reader.secrets));
    }

    Nfc nfc = {.answers = words};
    const NfcPollerBase* base;
    const NfcPollerBase* above = NULL;
    NfcProtocol protocol;
    void* poller;
    void* poller_above = NULL;
    if(strcmp(kind, "felica") == 0) {
        if(reader.size && reader.size != 16) refuse("a key has 16 bytes");
        protocol = NfcProtocolFelica;
        base = &nfc_poller_felica;
        poller = base->alloc(&nfc);
        base->set_callback(poller, felica_happened, &reader);
    } else if(strcmp(kind, "iso15693") == 0) {
        protocol = NfcProtocolIso15693_3;
        base = &nfc_poller_iso15693_3;
        poller = base->alloc(&nfc);
        base->set_callback(poller, iso15693_happened, &reader);
    } else if(strcmp(kind, "slix") == 0) {
        if(reader.size % 4) refuse("a password has 4 bytes");
        protocol = NfcProtocolSlix;
        base = &nfc_poller_iso15693_3;
        above = &nfc_poller_slix;
        poller = base->alloc(&nfc);
        poller_above = above->alloc(poller);
        above->set_callback(poller_above, slix_happened, &reader);
        base->set_callback(poller, above->run, poller_above);
    } else {
        refuse("there is no reader for %s", kind);
    }

    NfcEvent ready = {.type = NfcEventTypePollerReady};
    NfcGenericEvent event = {.protocol = NfcProtocolInvalid, .instance = &nfc, .event_data = &ready};
    open_list("talk");
    while(nfc.silences < MOST_SILENCE) {
        NfcCommand command = base->run(event, poller);
        if(command == NfcCommandStop) break;
        if(command == NfcCommandReset) put_text(NULL, "off");
    }
    close_list();
    put_text("end", reader.end ? reader.end : "goes on");

    NfcDevice* device = nfc_device_alloc();
    nfc_device_set_data(device, protocol, above ? above->get_data(poller_above) : base->get_data(poller));
    put_saved(device);
}

static void be_a_card(Words* words) {
    Word text = next_word(words);
    card_put(INPUT_PATH, text.bytes, text.size);
    NfcDevice* device = nfc_device_alloc();
    if(!nfc_device_load(device, INPUT_PATH)) refuse("there is no card in the file");

    Nfc nfc = {0};
    NfcProtocol protocol = nfc_device_get_protocol(device);
    void* data = (void*)nfc_device_get_data(device, protocol);
    const NfcListenerBase* base = &nfc_listener_iso15693_3;
    void* card;
    if(protocol == NfcProtocolFelica) {
        base = &nfc_listener_felica;
        card = base->alloc(&nfc, data);
    } else if(protocol == NfcProtocolIso15693_3) {
        card = base->alloc(&nfc, data);
    } else if(protocol == NfcProtocolSlix) {
        card = base->alloc(&nfc, (void*)nfc_device_get_data(device, NfcProtocolIso15693_3));
        void* above = nfc_listener_slix.alloc(card, data);
        base->set_callback(card, nfc_listener_slix.run, above);
    } else {
        refuse("it is a card of another kind");
    }

    BitBuffer* frame = bit_buffer_alloc(BYTES_CAPACITY);
    NfcEvent happened = {.type = NfcEventTypeFieldOn, .data.buffer = frame};
    NfcGenericEvent event = {.protocol = NfcProtocolInvalid, .instance = &nfc, .event_data = &happened};
    open_list("talk");
    base->run(event, card);
    while(more_words(words)) {
        char* word = next_word(words).bytes;
        if(strcmp(word, "off") == 0) {
            put_text(NULL, "off");
            happened.type = NfcEventTypeFieldOff;
            base->run(event, card);
            continue;
        }
        bit_buffer_reset(frame);
        if(strcmp(word, "end") != 0) read_frame(word, nfc.tech, frame);
        put_line("reader", frame, "");
        happened.type = NfcEventTypeRxEnd;
        NfcCommand command = base->run(event, card);
        if(command == NfcCommandReset) put_text(NULL, "starts over");
        if(command == NfcCommandSleep) put_text(NULL, "sleeps");
    }
    close_list();
    put_saved(device);
}

void answer_nfc_felica(Words* words) {
    static const struct {
        const char* name;
        void (*answer)(Words* words);
    } questions[] = {
        {"read", read_a_card},
        {"card", be_a_card},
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
