// SPDX-License-Identifier: GPL-3.0-only
// Whole readings of DESFire, bank cards and ST25TB, with what the card says in the request. The readers run as in the app of
// Momentum, and what they read is saved as it saves it.
#include "nfc_radio.h"

#include <nfc/nfc_device.h>
#include <nfc/protocols/emv/emv_poller_i.h>
#include <nfc/protocols/iso14443_3a/iso14443_3a_poller_i.h>
#include <nfc/protocols/iso14443_4a/iso14443_4a_poller_i.h>
#include <nfc/protocols/mf_desfire/mf_desfire_poller_i.h>
#include <nfc/protocols/nfc_poller_base.h>
#include <nfc/protocols/st25tb/st25tb_poller_i.h>
#include <string.h>

#define SAVED_PATH "/ext/out.nfc"

extern const NfcPollerBase nfc_poller_iso14443_3a, nfc_poller_iso14443_4a, nfc_poller_st25tb;
extern const NfcPollerBase mf_desfire_poller, emv_poller;

static void save(NfcProtocol protocol, const NfcDeviceData* data) {
    NfcDevice* device = nfc_device_alloc();
    nfc_device_set_data(device, protocol, data);
    furi_check(nfc_device_save(device, SAVED_PATH));
    size_t size;
    const uint8_t* bytes = card_get(SAVED_PATH, &size);
    put_bytes_as_text("saved", bytes, size);
}

/** What the app of Momentum hears in the end. */
typedef struct {
    bool is_over;
    /** It takes what is there for the card. */
    bool is_success;
    /** The number of the error, or 0. */
    int error;
} End;

static NfcCommand end_desfire(NfcGenericEvent event, void* context) {
    const MfDesfirePollerEvent* happened = event.event_data;
    MfDesfirePoller* reader = event.instance;
    *(End*)context = (End){true, happened->type == MfDesfirePollerEventTypeReadSuccess, reader->error};
    return NfcCommandStop;
}

static NfcCommand end_emv(NfcGenericEvent event, void* context) {
    const EmvPollerEvent* happened = event.event_data;
    EmvPoller* reader = event.instance;
    *(End*)context = (End){true, happened->type == EmvPollerEventTypeReadSuccess, reader->error};
    return NfcCommandStop;
}

static NfcCommand end_st25tb(NfcGenericEvent event, void* context) {
    St25tbPollerEvent* happened = event.event_data;
    switch(happened->type) {
    case St25tbPollerEventTypeReady:
        return NfcCommandContinue;
    case St25tbPollerEventTypeRequestMode:
        happened->data->mode_request.mode = St25tbPollerModeRead;
        return NfcCommandContinue;
    default:;
        bool is_success = happened->type == St25tbPollerEventTypeSuccess;
        *(End*)context = (End){true, is_success, is_success ? 0 : happened->data->error};
        return NfcCommandStop;
    }
}

static const struct Kind {
    const char* name;
    const NfcPollerBase* reader;
    NfcProtocol protocol;
    NfcGenericCallback end;
    bool has_blocks;
} KINDS[] = {
    {"desfire", &mf_desfire_poller, NfcProtocolMfDesfire, end_desfire, true},
    {"emv", &emv_poller, NfcProtocolEmv, end_emv, true},
    {"st25tb", &nfc_poller_st25tb, NfcProtocolSt25tb, end_st25tb, false},
};

static const struct Kind* next_kind(Words* words) {
    const char* name = next_name(words);
    for(size_t i = 0; i < COUNT_OF(KINDS); i++) {
        if(strcmp(KINDS[i].name, name) == 0) return &KINDS[i];
    }
    refuse("there is no kind %s", name);
}

/** The readers that a family stands on, each one on the one before. */
typedef struct {
    void* first;
    NfcGenericCallback run_first;
    void* blocks;
    void* own;
} Readers;

static Readers start(const struct Kind* kind, Nfc* nfc) {
    if(!kind->has_blocks) {
        void* own = kind->reader->alloc(nfc);
        return (Readers){.first = own, .run_first = kind->reader->run, .own = own};
    }
    Readers readers = {.run_first = nfc_poller_iso14443_3a.run};
    readers.first = nfc_poller_iso14443_3a.alloc(nfc);
    readers.blocks = nfc_poller_iso14443_4a.alloc(readers.first);
    readers.own = kind->reader->alloc(readers.blocks);
    nfc_poller_iso14443_3a.set_callback(readers.first, nfc_poller_iso14443_4a.run, readers.blocks);
    nfc_poller_iso14443_4a.set_callback(readers.blocks, kind->reader->run, readers.own);
    return readers;
}

static NfcGenericEvent ready(Nfc* nfc) {
    static NfcEvent happened;
    happened.type = NfcEventTypePollerReady;
    return (NfcGenericEvent){.protocol = NfcProtocolInvalid, .instance = nfc, .event_data = &happened};
}

static void read_a_card(Words* words) {
    const struct Kind* kind = next_kind(words);
    Nfc nfc = {.answers = words};
    Readers readers = start(kind, &nfc);
    End end = {0};
    kind->reader->set_callback(readers.own, kind->end, &end);

    open_list("talk");
    while(!end.is_over) {
        if(readers.run_first(ready(&nfc), readers.first) == NfcCommandReset) put_text(NULL, "off");
    }
    close_list();
    put_bool("success", end.is_success);
    put_number("error", end.error);
    if(end.is_success) save(kind->protocol, kind->reader->get_data(readers.own));
}

struct Look {
    const struct Kind* kind;
    void* own;
    bool is_one;
};

static NfcCommand look(NfcGenericEvent event, void* context) {
    struct Look* look = context;
    look->is_one = look->kind->reader->detect(event, look->own);
    return NfcCommandStop;
}

/** Whether a card is of this kind, as the scan of Momentum finds out. */
static void find(Words* words) {
    const struct Kind* kind = next_kind(words);
    Nfc nfc = {.answers = words};
    Readers readers = start(kind, &nfc);
    struct Look found = {.kind = kind, .own = readers.own};
    open_list("talk");
    if(kind->has_blocks) {
        nfc_poller_iso14443_4a.set_callback(readers.blocks, look, &found);
        while(readers.run_first(ready(&nfc), readers.first) != NfcCommandStop) {
        }
    } else {
        look(ready(&nfc), &found);
    }
    close_list();
    put_bool("found", found.is_one);
}

static void write_a_block(Words* words) {
    uint8_t block = next_number_between(words, 0, UINT8_MAX);
    uint8_t bytes[ST25TB_BLOCK_SIZE];
    if(next_hex(words, bytes, sizeof(bytes)) != sizeof(bytes)) refuse("a block has 4 bytes");
    uint32_t value;
    memcpy(&value, bytes, sizeof(value));

    Nfc nfc = {.answers = words};
    St25tbPoller* reader = nfc_poller_st25tb.alloc(&nfc);
    open_list("talk");
    St25tbError error = st25tb_poller_select(reader, NULL);
    if(error == St25tbErrorNone) error = st25tb_poller_write_block(reader, value, block);
    close_list();
    put_number("error", error);
}

void answer_nfc_desfire(Words* words) {
    static const struct {
        const char* name;
        void (*answer)(Words* words);
    } questions[] = {
        {"read", read_a_card},
        {"find", find},
        {"write", write_a_block},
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
