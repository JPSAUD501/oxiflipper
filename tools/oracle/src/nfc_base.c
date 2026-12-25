// SPDX-License-Identifier: GPL-3.0-only
// Conversations with a card of ISO14443, one frame at a time. The radio is here: what comes back is in the request, and
// what goes out is in the answer.
#include "oracle.h"

#include <flipper_format/flipper_format.h>
#include <nfc/helpers/iso14443_crc.h>
#include <nfc/nfc_device.h>
#include <nfc/protocols/iso14443_3a/iso14443_3a_listener_i.h>
#include <nfc/protocols/iso14443_3a/iso14443_3a_poller_i.h>
#include <nfc/protocols/iso14443_3b/iso14443_3b_poller_i.h>
#include <nfc/protocols/iso14443_4a/iso14443_4a_listener_i.h>
#include <nfc/protocols/iso14443_4a/iso14443_4a_poller_i.h>
#include <nfc/protocols/iso14443_4b/iso14443_4b_poller_i.h>
#include <nfc/protocols/nfc_listener_base.h>
#include <nfc/protocols/nfc_poller_base.h>
#include <stdio.h>
#include <string.h>

#define INPUT_PATH     "/ext/in.nfc"
#define BYTES_CAPACITY 512

extern const NfcPollerBase nfc_poller_iso14443_3a, nfc_poller_iso14443_3b, nfc_poller_iso14443_4a, nfc_poller_iso14443_4b;
extern const NfcListenerBase nfc_listener_iso14443_3a, nfc_listener_iso14443_4a;

struct Nfc {
    Iso14443CrcType checksum;
    /** What the card says, one word for each question. */
    Words* answers;
};

static void put_line(const char* who, const uint8_t* bytes, size_t bits, const char* after) {
    char line[2 * BYTES_CAPACITY + 64];
    size_t end = snprintf(line, sizeof(line), "%s ", who);
    for(size_t i = 0; i < (bits + 7) / 8; i++) {
        end += snprintf(line + end, sizeof(line) - end, "%02X", bytes[i]);
    }
    if(bits % 8) end += snprintf(line + end, sizeof(line) - end, "/%zu", bits);
    snprintf(line + end, sizeof(line) - end, "%s", after);
    put_text(NULL, line);
}

/** Reads the bytes of a word. With a + in front, the checksum goes after them. */
static void read_frame(char* word, Iso14443CrcType checksum, BitBuffer* frame) {
    bool is_checked = *word == '+';
    Words words = {word + is_checked};
    uint8_t bytes[BYTES_CAPACITY];
    size_t size = next_hex(&words, bytes, sizeof(bytes) - ISO14443_CRC_SIZE);
    bit_buffer_copy_bytes(frame, bytes, size);
    if(is_checked) iso14443_crc_append(checksum, frame);
}

static NfcError ask(Nfc* nfc, const uint8_t* question, size_t bits, BitBuffer* answer, uint32_t within) {
    char after[32];
    snprintf(after, sizeof(after), " within %lu", (unsigned long)within);
    put_line("reader", question, bits, after);

    bit_buffer_reset(answer);
    char* word = more_words(nfc->answers) ? next_word(nfc->answers).bytes : "-";
    if(strcmp(word, "-") == 0) {
        put_text(NULL, "card -");
        return NfcErrorTimeout;
    }
    if(strcmp(word, "!") == 0) {
        put_text(NULL, "card !");
        return NfcErrorIncompleteFrame;
    }
    BitBuffer* frame = bit_buffer_alloc(BYTES_CAPACITY);
    read_frame(word, nfc->checksum, frame);
    put_line("card", bit_buffer_get_data(frame), bit_buffer_get_size(frame), "");
    bit_buffer_copy(answer, frame);
    return NfcErrorNone;
}

NfcError nfc_poller_trx(Nfc* nfc, const BitBuffer* question, BitBuffer* answer, uint32_t within) {
    return ask(nfc, bit_buffer_get_data(question), bit_buffer_get_size(question), answer, within);
}

NfcError nfc_iso14443a_poller_trx_sdd_frame(Nfc* nfc, const BitBuffer* question, BitBuffer* answer, uint32_t within) {
    return nfc_poller_trx(nfc, question, answer, within);
}

NfcError nfc_iso14443a_poller_trx_short_frame(
    Nfc* nfc,
    NfcIso14443aShortFrame question,
    BitBuffer* answer,
    uint32_t within) {
    // furi_hal_nfc_iso14443a.c gives them these names, and sends WUPA for the first one.
    uint8_t bits = question == NfcIso14443aShortFrameSensReq ? 0x52 : 0x26;
    return ask(nfc, &bits, 7, answer, within);
}

NfcError
    nfc_iso14443a_poller_trx_custom_parity(Nfc* nfc, const BitBuffer* question, BitBuffer* answer, uint32_t within) {
    UNUSED(nfc);
    UNUSED(question);
    UNUSED(answer);
    UNUSED(within);
    refuse("nothing here has a parity of its own");
}

NfcError nfc_listener_tx(Nfc* nfc, const BitBuffer* answer) {
    UNUSED(nfc);
    put_line("card", bit_buffer_get_data(answer), bit_buffer_get_size(answer), "");
    return NfcErrorNone;
}

NfcError nfc_iso14443a_listener_tx_custom_parity(Nfc* nfc, const BitBuffer* answer) {
    return nfc_listener_tx(nfc, answer);
}

NfcError nfc_iso14443a_listener_set_col_res_data(Nfc* nfc, uint8_t* uid, uint8_t uid_len, uint8_t* atqa, uint8_t sak) {
    UNUSED(nfc);
    put_hex("uid", uid, uid_len);
    put_hex("atqa", atqa, 2);
    put_hex("sak", &sak, 1);
    return NfcErrorNone;
}

void nfc_config(Nfc* nfc, NfcMode mode, NfcTech tech) {
    UNUSED(mode);
    nfc->checksum = tech == NfcTechIso14443b ? Iso14443CrcTypeB : Iso14443CrcTypeA;
}

// How long the radio waits before it sends. That is the same for every card.
#define SETS_A_TIME(name)              \
    void name(Nfc* nfc, uint32_t time) { \
        UNUSED(nfc);                   \
        UNUSED(time);                  \
    }
SETS_A_TIME(nfc_set_fdt_poll_fc)
SETS_A_TIME(nfc_set_fdt_listen_fc)
SETS_A_TIME(nfc_set_mask_receive_time_fc)
SETS_A_TIME(nfc_set_fdt_poll_poll_us)
SETS_A_TIME(nfc_set_guard_time_us)

/** What a reader can be told to do. Those with a = have bytes after it. */
typedef enum {
    Choose,
    Ats,
    Send,
    SendWithMore,
    SendAndWait,
    Presence,
    Deselect,
    Halt,
    DoCount,
} Do;

static const char* const DO_NAMES[DoCount] = {
    [Choose] = "choose",
    [Ats] = "ats",
    [Send] = "send=",
    [SendWithMore] = "more=",
    [SendAndWait] = "wait=",
    [Presence] = "presence",
    [Deselect] = "deselect",
    [Halt] = "halt",
};

static Do next_do(char** word) {
    for(Do what = 0; what < DoCount; what++) {
        size_t size = strlen(DO_NAMES[what]);
        if(strncmp(*word, DO_NAMES[what], size) == 0) {
            *word += size;
            return what;
        }
    }
    refuse("a reader cannot do %s", *word);
}

// The numbers of both types are the same.
static const char* chosen(int error) {
    static const char* const names[] = {
        "ok", "gone", "not chosen", "too long", "unexpected", "no field", "wrong checksum", "silent"};
    return names[error];
}

static const char* sent(int error) {
    static const char* const names[] = {"ok", "gone", "unexpected", "silent", "again"};
    return names[error];
}

static void ask_a(Iso14443_4aPoller* poller, Do what, const BitBuffer* command, BitBuffer* answer) {
    int error;
    switch(what) {
    case Choose:
        error = iso14443_3a_poller_activate(poller->iso14443_3a_poller, NULL);
        put_line("did", poller->iso14443_3a_poller->data->uid, 8 * poller->iso14443_3a_poller->data->uid_len, "");
        put_text(NULL, chosen(error));
        return;
    case Ats:
        error = iso14443_4a_poller_read_ats(poller, &poller->data->ats_data);
        break;
    case Send:
        error = iso14443_4a_poller_send_block(poller, command, answer);
        break;
    case SendWithMore:
        error = iso14443_4a_poller_send_chain_block(poller, command, answer);
        break;
    case SendAndWait:
        error = iso14443_4a_poller_send_block_pwt_ext(poller, command, answer);
        break;
    case Presence:
        error = iso14443_4a_poller_send_receive_ready_block(poller, false, command, answer);
        break;
    case Deselect:
        error = iso14443_4a_poller_send_supervisory_block(poller, true, command, answer);
        break;
    default:
        error = iso14443_4a_poller_halt(poller);
    }
    put_line("did", bit_buffer_get_data(answer), bit_buffer_get_size(answer), "");
    put_text(NULL, sent(error));
}

static void ask_b(Iso14443_4bPoller* poller, Do what, const BitBuffer* command, BitBuffer* answer) {
    int error;
    switch(what) {
    case Choose:
        error = iso14443_3b_poller_activate(poller->iso14443_3b_poller, poller->iso14443_3b_poller->data);
        put_line("did", poller->iso14443_3b_poller->data->uid, 8 * ISO14443_3B_UID_SIZE, "");
        put_text(NULL, chosen(error));
        return;
    case Send:
        error = iso14443_4b_poller_send_block(poller, command, answer);
        break;
    case Halt:
        error = iso14443_4b_poller_halt(poller);
        break;
    default:
        refuse("a reader of type B cannot do that");
    }
    put_line("did", bit_buffer_get_data(answer), bit_buffer_get_size(answer), "");
    put_text(NULL, sent(error));
}

static void talk_to_a_card(Words* words) {
    const char* kind = next_name(words);
    char* all = next_word(words).bytes;
    Nfc nfc = {.answers = words};
    void* a = NULL;
    void* b = NULL;
    if(strcmp(kind, "a") == 0) {
        a = nfc_poller_iso14443_4a.alloc(nfc_poller_iso14443_3a.alloc(&nfc));
    } else if(strcmp(kind, "b") == 0) {
        b = nfc_poller_iso14443_4b.alloc(nfc_poller_iso14443_3b.alloc(&nfc));
    } else {
        refuse("there is no type %s", kind);
    }

    BitBuffer* command = bit_buffer_alloc(BYTES_CAPACITY);
    BitBuffer* answer = bit_buffer_alloc(BYTES_CAPACITY);
    open_list("talk");
    for(char* word = strtok(all, ","); word; word = strtok(NULL, ",")) {
        Do what = next_do(&word);
        bit_buffer_reset(command);
        bit_buffer_reset(answer);
        if(*word) read_frame(word, nfc.checksum, command);
        a ? ask_a(a, what, command, answer) : ask_b(b, what, command, answer);
    }
    close_list();
}

/** An app that answers each command with the command and 90 00. */
static NfcCommand repeat_command(NfcGenericEvent event, void* context) {
    BitBuffer* answer = context;
    const Iso14443_4aListenerEvent* heard = event.event_data;
    if(heard->type == Iso14443_4aListenerEventTypeReceivedData) {
        bit_buffer_copy(answer, heard->data->buffer);
        bit_buffer_append_byte(answer, 0x90);
        bit_buffer_append_byte(answer, 0x00);
        iso14443_4a_listener_send_block(event.instance, answer);
    }
    return NfcCommandContinue;
}

static void be_a_card(Words* words) {
    Word text = next_word(words);
    card_put(INPUT_PATH, text.bytes, text.size);
    NfcDevice* device = nfc_device_alloc();
    if(!nfc_device_load(device, INPUT_PATH)) refuse("there is no card in the file");

    Nfc nfc = {0};
    BitBuffer* answer = bit_buffer_alloc(BYTES_CAPACITY);
    Iso14443_3aData* identity = (Iso14443_3aData*)nfc_device_get_data(device, NfcProtocolIso14443_3a);
    Iso14443_3aListener* card = nfc_listener_iso14443_3a.alloc(&nfc, identity);
    if(nfc_device_get_protocol(device) == NfcProtocolIso14443_4a) {
        void* data = (void*)nfc_device_get_data(device, NfcProtocolIso14443_4a);
        void* above = nfc_listener_iso14443_4a.alloc(card, data);
        nfc_listener_iso14443_4a.set_callback(above, repeat_command, answer);
        nfc_listener_iso14443_3a.set_callback(card, nfc_listener_iso14443_4a.run, above);
    }

    BitBuffer* frame = bit_buffer_alloc(BYTES_CAPACITY);
    NfcEvent happened = {.type = NfcEventTypeListenerActivated, .data.buffer = frame};
    NfcGenericEvent event = {.protocol = NfcProtocolInvalid, .instance = &nfc, .event_data = &happened};
    open_list("talk");
    nfc_listener_iso14443_3a.run(event, card);
    while(more_words(words)) {
        read_frame(next_word(words).bytes, nfc.checksum, frame);
        put_line("reader", bit_buffer_get_data(frame), bit_buffer_get_size(frame), "");
        happened.type = NfcEventTypeRxEnd;
        if(nfc_listener_iso14443_3a.run(event, card) == NfcCommandSleep) {
            put_text(NULL, "asleep");
            break;
        }
    }
    close_list();
}

void answer_nfc_base(Words* words) {
    static const struct {
        const char* name;
        void (*answer)(Words* words);
    } questions[] = {
        {"ask", talk_to_a_card},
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
