// SPDX-License-Identifier: GPL-3.0-only
// Momentum's readers and its cards in conversation: with answers from the request, or with each other.
#include "nfc.h"

#include <applications/main/nfc/helpers/mf_classic_key_cache.h>
#include <applications/main/nfc/helpers/mf_ultralight_auth.h>
#include <applications/main/nfc/helpers/slix_unlock.h>
#include <furi.h>
#include <nfc/nfc_listener.h>
#include <nfc/nfc_poller.h>
#include <nfc/nfc_scanner.h>
#include <nfc/protocols/emv/emv_poller.h>
#include <nfc/protocols/felica/felica_poller.h>
#include <nfc/protocols/iso14443_3a/iso14443_3a_poller.h>
#include <nfc/protocols/iso14443_3b/iso14443_3b_poller.h>
#include <nfc/protocols/iso14443_4a/iso14443_4a_poller.h>
#include <nfc/protocols/iso14443_4b/iso14443_4b_poller.h>
#include <nfc/protocols/iso15693_3/iso15693_3_poller.h>
#include <nfc/protocols/mf_classic/mf_classic_poller.h>
#include <nfc/protocols/mf_desfire/mf_desfire_poller.h>
#include <nfc/protocols/mf_plus/mf_plus_poller.h>
#include <nfc/protocols/mf_ultralight/mf_ultralight_poller.h>
#include <nfc/protocols/ntag4xx/ntag4xx_poller.h>
#include <nfc/protocols/slix/slix_poller.h>
#include <nfc/protocols/st25tb/st25tb_poller.h>
#include <nfc/protocols/type_4_tag/type_4_tag_poller.h>
#include <setjmp.h>
#include <stdio.h>
#include <string.h>

#include "../shim/radio.h"
#include "../shim/worker.h"

// A reader that asks this often without an answer asks for ever, and so does one that asks this often in all.
#define SILENCES_BEFORE_IT_ENDS 40
#define FRAMES_BEFORE_IT_ENDS   20000
#define KEYS_CAPACITY           4096

static RadioFrame next_frame(Words* words) {
    Word word = next_word(words);
    RadioFrame frame = {0};
    // Only the end of a frame, which reads the answer of a card of ISO15693 that was kept waiting.
    if(strcmp(word.bytes, "EOF") == 0) return frame;
    if(strcmp(word.bytes, "SOF") == 0) return (RadioFrame){.only_start = true};

    char* parity = strchr(word.bytes, ':');
    if(parity) *parity++ = 0;
    char* bits = strchr(word.bytes, '/');
    if(bits) *bits++ = 0;
    size_t size = next_hex(&(Words){word.bytes}, frame.bytes, sizeof(frame.bytes));
    frame.bits = size * 8;
    if(bits) frame.bits = next_number_between(&(Words){bits}, size * 8 - 7, size * 8);
    if(parity) {
        if(strlen(parity) != size) refuse("%s is not one digit for each byte", parity);
        frame.has_parity = true;
        for(size_t i = 0; i < size; i++) {
            if(parity[i] != '0' && parity[i] != '1') refuse("a parity is 0 or 1");
            frame.parity[i] = parity[i] == '1';
        }
    }
    return frame;
}

static void write_frame(char* text, const RadioFrame* frame) {
    if(frame->only_start) {
        strcpy(text, "SOF");
        return;
    }
    if(!frame->bits) {
        strcpy(text, "EOF");
        return;
    }
    size_t size = (frame->bits + 7) / 8;
    for(size_t i = 0; i < size; i++) {
        text += sprintf(text, "%02X", frame->bytes[i]);
    }
    if(frame->bits % 8) text += sprintf(text, "/%zu", frame->bits);
    if(frame->has_parity) {
        *text++ = ':';
        for(size_t i = 0; i < size; i++) {
            *text++ = '0' + frame->parity[i];
        }
        *text = 0;
    }
}

// What a card can say but a frame.
static const char* const no_frames[] = {
    [RadioSilence] = "silence",
    [RadioIncomplete] = "incomplete",
    [RadioBadFormat] = "bad-format",
};

static RadioHeard next_answer(Words* words, RadioFrame* answer) {
    Word word = next_word(words);
    for(RadioHeard heard = RadioSilence; heard < COUNT_OF(no_frames); heard++) {
        if(strcmp(no_frames[heard], word.bytes) == 0) return heard;
    }
    *answer = next_frame(&(Words){word.bytes});
    return RadioAnswer;
}

// One line of the conversation.
static void put_line(char who, const RadioFrame* frame, const char* after) {
    static char text[RADIO_FRAME_SIZE * 3 + 64];
    size_t size = sprintf(text, "%c ", who);
    write_frame(text + size, frame);
    strcat(text, after);
    put_text(NULL, text);
}

static void put_answer(RadioHeard heard, const RadioFrame* answer) {
    if(heard == RadioAnswer) {
        put_line('<', answer, "");
        return;
    }
    char line[16];
    snprintf(line, sizeof(line), "< %s", no_frames[heard]);
    put_text(NULL, line);
}

static NfcCommand ignore(NfcGenericEvent event, void* context) {
    UNUSED(event);
    UNUSED(context);
    return NfcCommandContinue;
}

// A card that Momentum plays.
typedef struct {
    Nfc* radio;
    NfcDevice* device;
    NfcListener* listener;
} Card;

static Card next_card(Words* words) {
    Card card = {.device = next_device(words)};
    if(!card.device) refuse("there is no card in that file");
    NfcProtocol protocol = nfc_device_get_protocol(card.device);
    card.radio = nfc_alloc();
    card.listener =
        nfc_listener_alloc(card.radio, protocol, nfc_device_get_data(card.device, protocol));
    nfc_listener_start(card.listener, ignore, NULL);
    radio_card_field(card.radio, true);
    return card;
}

static void put_card_if_changed(const Card* card) {
    NfcProtocol protocol = nfc_device_get_protocol(card->device);
    NfcDevice* after = nfc_device_alloc();
    nfc_device_set_data(after, protocol, nfc_listener_get_data(card->listener, protocol));
    if(nfc_device_is_equal(card->device, after)) return;
    open_object("card_after");
    put_device(after);
    close_object();
}

// What is in front of the reader: a card, or the answers of the request.
typedef struct {
    Nfc* reader;
    Card card;
    Words* answers;
    size_t silences;
    size_t frames;
    jmp_buf leave;
} Field;

typedef enum {
    LeaveWaiting = 1,
    LeaveSilence,
    LeaveEndless,
    LeaveDone,
} Leave;

static const char* const leave_names[] = {
    [LeaveWaiting] = "waits",
    [LeaveSilence] = "silence",
    [LeaveEndless] = "goes on",
    [LeaveDone] = "read",
};

static RadioHeard ask(void* context, const RadioFrame* sent, uint32_t wait, RadioFrame* answer) {
    Field* field = context;
    char after[16];
    snprintf(after, sizeof(after), " %u", (unsigned)wait);
    put_line('>', sent, after);
    if(++field->frames == FRAMES_BEFORE_IT_ENDS) longjmp(field->leave, LeaveEndless);

    RadioHeard heard;
    if(field->card.radio) {
        // A card does not understand the waves of another technology.
        bool same = radio_settings(field->card.radio)->tech == radio_settings(field->reader)->tech;
        heard = same && radio_card_hears(field->card.radio, sent, answer) ? RadioAnswer : RadioSilence;
    } else {
        if(!more_words(field->answers)) longjmp(field->leave, LeaveWaiting);
        heard = next_answer(field->answers, answer);
    }
    put_answer(heard, answer);
    if(heard == RadioAnswer) field->silences = 0;
    if(heard == RadioSilence && ++field->silences == SILENCES_BEFORE_IT_ENDS) longjmp(field->leave, LeaveSilence);
    return heard;
}

static void field_off(void* context) {
    Field* field = context;
    put_text(NULL, "off");
    if(field->card.radio) {
        radio_card_field(field->card.radio, false);
        radio_card_field(field->card.radio, true);
    }
}

static void next_field(Words* words, const char* what, Field* field) {
    if(strcmp(what, "answers") == 0) {
        field->answers = words;
    } else if(strcmp(what, "card") == 0 || strcmp(what, "weak-card") == 0) {
        weak_chance = *what == 'w';
        field->card = next_card(words);
    } else {
        refuse("a reader does not know %s", what);
    }
}

static Nfc* put_reader(Field* field) {
    field->reader = nfc_alloc();
    radio_put_card(field->reader, (RadioCard){ask, field_off, field});
    return field->reader;
}

// What the person chose in the app before the card came near.
typedef struct {
    NfcProtocol protocol;
    NfcPoller* poller;
    NfcDevice* write;
    NfcDevice* known;
    bool dictionary;
    bool nested;
    uint8_t keys[KEYS_CAPACITY];
    size_t keys_size;
    size_t keys_used;
    MfClassicKeyCache* key_cache;
    MfUltralightAuth* ultralight;
    SlixUnlock* slix;
    FelicaCardKey felica_key;
    bool has_felica_key;
    const char* end;
    bool has_read;
} Reader;

static bool next_key(Reader* reader, uint8_t* key, size_t size) {
    if(reader->keys_used + size > reader->keys_size) return false;
    memcpy(key, &reader->keys[reader->keys_used], size);
    reader->keys_used += size;
    return true;
}

// As nfc_scene_read_poller_callback_mf_classic, nfc_scene_write_poller_callback_mf_classic and
// nfc_dict_attack_worker_callback of the app answer.
static NfcCommand on_classic(Reader* reader, const MfClassicPollerEvent* event) {
    MfClassicPollerEventData* data = event->data;
    const MfClassicData* now = nfc_poller_get_data(reader->poller);
    const MfClassicData* write =
        reader->write ? nfc_device_get_data(reader->write, NfcProtocolMfClassic) : NULL;
    const MfClassicData* known =
        reader->known ? nfc_device_get_data(reader->known, NfcProtocolMfClassic) : NULL;

    switch(event->type) {
    case MfClassicPollerEventTypeRequestMode:
        if(write) {
            if(!iso14443_3a_is_equal(now->iso14443_3a_data, write->iso14443_3a_data)) {
                reader->end = "another card";
                return NfcCommandStop;
            }
            data->poller_mode.mode = MfClassicPollerModeWrite;
        } else if(reader->dictionary) {
            data->poller_mode.mode = reader->nested ? MfClassicPollerModeDictAttackEnhanced :
                                                      MfClassicPollerModeDictAttackStandard;
            data->poller_mode.data = known ? known : now;
        } else {
            data->poller_mode.mode = MfClassicPollerModeRead;
            if(known) mf_classic_key_cache_load_from_data(reader->key_cache, known);
        }
        break;
    case MfClassicPollerEventTypeRequestReadSector: {
        MfClassicPollerEventDataReadSectorRequest* wanted = &data->read_sector_request_data;
        wanted->key_provided = mf_classic_key_cache_get_next_key(
            reader->key_cache, &wanted->sector_num, &wanted->key, &wanted->key_type);
        break;
    }
    case MfClassicPollerEventTypeRequestSectorTrailer: {
        uint8_t block = mf_classic_get_sector_trailer_num_by_sector(data->sec_tr_data.sector_num);
        data->sec_tr_data.sector_trailer_provided = mf_classic_is_block_read(write, block);
        data->sec_tr_data.sector_trailer = write->block[block];
        break;
    }
    case MfClassicPollerEventTypeRequestWriteBlock: {
        uint8_t block = data->write_block_data.block_num;
        data->write_block_data.write_block_provided = mf_classic_is_block_read(write, block);
        data->write_block_data.write_block = write->block[block];
        break;
    }
    case MfClassicPollerEventTypeRequestKey: {
        MfClassicKey key = {0};
        data->key_request_data.key_provided = next_key(reader, key.data, sizeof(key.data));
        data->key_request_data.key = key;
        break;
    }
    case MfClassicPollerEventTypeNextSector:
    case MfClassicPollerEventTypeKeyAttackStop:
        reader->keys_used = 0;
        break;
    default:
        break;
    }
    return NfcCommandContinue;
}

static NfcCommand on_ultralight(Reader* reader, const MfUltralightPollerEvent* event) {
    MfUltralightPollerEventData* data = event->data;
    const MfUltralightData* now = nfc_poller_get_data(reader->poller);
    MfUltralightAuth* auth = reader->ultralight;

    switch(event->type) {
    case MfUltralightPollerEventTypeRequestMode:
        data->poller_mode = reader->write      ? MfUltralightPollerModeWrite :
                            reader->dictionary ? MfUltralightPollerModeDictAttack :
                                                 MfUltralightPollerModeRead;
        break;
    case MfUltralightPollerEventTypeRequestWriteData:
        data->write_data = nfc_device_get_data(reader->write, NfcProtocolMfUltralight);
        break;
    case MfUltralightPollerEventTypeRequestKey: {
        MfUltralightC3DesAuthKey key = {0};
        data->key_request_data.key_provided = next_key(reader, key.data, sizeof(key.data));
        data->key_request_data.key = key;
        break;
    }
    case MfUltralightPollerEventTypeAuthRequest: {
        // nfc_mf_ultralight_c_dict_attack_worker_callback leaves this without an answer, and the poller goes on to ask for
        // a key. Told to skip the login, it would come back here for ever.
        if(reader->dictionary) break;
        uint8_t* uid = now->iso14443_3a_data->uid;
        uint8_t uid_size = now->iso14443_3a_data->uid_len;
        bool skip = reader->write || auth->type == MfUltralightAuthTypeNone;
        if(auth->type == MfUltralightAuthTypeXiaomi) {
            skip = !mf_ultralight_generate_xiaomi_pass(auth, uid, uid_size);
        } else if(auth->type == MfUltralightAuthTypeAmiibo) {
            skip = !mf_ultralight_generate_amiibo_pass(auth, uid, uid_size);
        }
        data->auth_context.skip_auth = skip;
        if(skip) break;
        data->auth_context.password = auth->password;
        if(now->type == MfUltralightTypeMfulC) {
            data->key_request_data.key = auth->tdes_key;
            data->key_request_data.key_provided = auth->type == MfUltralightAuthTypeManual;
        }
        break;
    }
    default:
        break;
    }
    return NfcCommandContinue;
}

static void on_type_4_tag(Reader* reader, const Type4TagPollerEvent* event) {
    if(event->type != Type4TagPollerEventTypeRequestMode) return;
    event->data->poller_mode.mode = reader->write ? Type4TagPollerModeWrite : Type4TagPollerModeRead;
    if(reader->write) {
        event->data->poller_mode.data = nfc_device_get_data(reader->write, NfcProtocolType4Tag);
    }
}

static void on_slix(Reader* reader, const SlixPollerEvent* event) {
    if(event->type != SlixPollerEventTypePrivacyUnlockRequest) return;
    SlixPassword password = 0;
    event->data->privacy_password.password_set =
        slix_unlock_get_next_password(reader->slix, &password);
    event->data->privacy_password.password = password;
}

static void on_felica(Reader* reader, const FelicaPollerEvent* event) {
    if(event->type != FelicaPollerEventTypeRequestAuthContext) return;
    event->data->auth_context->skip_auth = !reader->has_felica_key;
    event->data->auth_context->card_key = reader->felica_key;
}

// What the events of a poller say to a person. The app goes on trying after `failed`; one try is enough here.
typedef enum {
    Quiet,
    Say,
    Read,
    Stop,
} Meaning;

typedef struct {
    const char* name;
    Meaning meaning;
} EventName;

#define FAILED {"failed", Stop}
#define READ   {"read", Read}

static const EventName events[NfcProtocolNum][16] = {
    [NfcProtocolIso14443_3a] = {FAILED, READ},
    [NfcProtocolIso14443_3b] = {FAILED, READ},
    [NfcProtocolIso14443_4a] = {FAILED, READ},
    [NfcProtocolIso14443_4b] = {FAILED, READ},
    [NfcProtocolIso15693_3] = {FAILED, READ},
    [NfcProtocolFelica] = {FAILED, READ, {"read in part", Read}, {"card", Say}},
    [NfcProtocolMfUltralight] =
        {[MfUltralightPollerEventTypeAuthRequest] = {"password wanted", Say},
         [MfUltralightPollerEventTypeAuthSuccess] = {"password right", Say},
         [MfUltralightPollerEventTypeAuthFailed] = {"password wrong", Say},
         [MfUltralightPollerEventTypeReadSuccess] = READ,
         [MfUltralightPollerEventTypeReadFailed] = FAILED,
         [MfUltralightPollerEventTypeCardMismatch] = {"another card", Stop},
         [MfUltralightPollerEventTypeCardLocked] = {"locked", Stop},
         [MfUltralightPollerEventTypeWriteSuccess] = {"written", Stop},
         [MfUltralightPollerEventTypeWriteFail] = {"not written", Stop}},
    [NfcProtocolMfClassic] =
        {[MfClassicPollerEventTypeNextSector] = {"next sector", Say},
         [MfClassicPollerEventTypeFoundKeyA] = {"key A", Say},
         [MfClassicPollerEventTypeFoundKeyB] = {"key B", Say},
         [MfClassicPollerEventTypeKeyAttackStart] = {"key elsewhere", Say},
         [MfClassicPollerEventTypeKeyAttackStop] = {"key nowhere else", Say},
         [MfClassicPollerEventTypeCardDetected] = {"card", Say},
         [MfClassicPollerEventTypeCardLost] = {"card lost", Stop},
         [MfClassicPollerEventTypeSuccess] = READ,
         [MfClassicPollerEventTypeFail] = {"not written", Stop}},
    [NfcProtocolMfPlus] = {READ, FAILED},
    [NfcProtocolMfDesfire] = {READ, FAILED},
    [NfcProtocolSlix] = {FAILED, {"password wanted", Say}, READ},
    [NfcProtocolSt25tb] = {{"card", Say}, {NULL, Quiet}, FAILED, READ},
    [NfcProtocolNtag4xx] = {READ, FAILED},
    [NfcProtocolType4Tag] =
        {[Type4TagPollerEventTypeReadSuccess] = READ,
         [Type4TagPollerEventTypeReadFailed] = FAILED,
         [Type4TagPollerEventTypeWriteSuccess] = {"written", Stop},
         [Type4TagPollerEventTypeWriteFail] = {"not written", Stop}},
    [NfcProtocolEmv] = {READ, FAILED},
};

// Every event starts with its type, in one byte, because enums are short.
typedef struct {
    uint8_t type;
    void* data;
} AnyEvent;

static NfcCommand on_event(NfcGenericEvent generic, void* context) {
    Reader* reader = context;
    const AnyEvent* event = generic.event_data;
    NfcCommand command = NfcCommandContinue;

    switch(reader->protocol) {
    case NfcProtocolMfClassic:
        command = on_classic(reader, generic.event_data);
        break;
    case NfcProtocolMfUltralight:
        command = on_ultralight(reader, generic.event_data);
        break;
    case NfcProtocolType4Tag:
        on_type_4_tag(reader, generic.event_data);
        break;
    case NfcProtocolSlix:
        on_slix(reader, generic.event_data);
        break;
    case NfcProtocolFelica:
        on_felica(reader, generic.event_data);
        break;
    case NfcProtocolSt25tb:
        if(event->type == St25tbPollerEventTypeRequestMode) {
            ((St25tbPollerEventData*)event->data)->mode_request.mode = St25tbPollerModeRead;
        }
        break;
    default:
        break;
    }
    if(command == NfcCommandStop) return command;

    const EventName* name = &events[reader->protocol][event->type];
    if(name->meaning == Quiet) return NfcCommandContinue;
    if(name->meaning == Say) {
        char line[32];
        snprintf(line, sizeof(line), "* %s", name->name);
        put_text(NULL, line);
        return NfcCommandContinue;
    }
    reader->end = name->name;
    if(name->meaning == Read) {
        reader->has_read = !reader->write;
        if(reader->write) reader->end = "written";
    }
    return NfcCommandStop;
}

static void put_settings(const Nfc* radio) {
    const RadioSettings* settings = radio_settings(radio);
    open_object("radio");
    put_number("guard_us", settings->guard_us);
    put_number("poll_fc", settings->poll_fc);
    put_number("poll_poll_us", settings->poll_poll_us);
    put_number("listen_fc", settings->listen_fc);
    put_number("mask_fc", settings->mask_fc);
    close_object();
}

static NfcProtocol next_protocol(Words* words) {
    const char* name = next_name(words);
    for(NfcProtocol protocol = 0; protocol < NfcProtocolNum; protocol++) {
        if(strcmp(nfc_device_get_protocol_name(protocol), name) == 0) return protocol;
    }
    refuse("there is no protocol %s", name);
}

static NfcDevice* next_device_of(Words* words, NfcProtocol protocol) {
    NfcDevice* device = next_device(words);
    if(!device || nfc_device_get_protocol(device) != protocol) refuse("that is another card");
    return device;
}

static void next_password(Words* words, Reader* reader) {
    Word word = next_word(words);
    uint8_t* key = NULL;
    size_t size = 0;
    uint8_t slix[4];
    switch(reader->protocol) {
    case NfcProtocolMfUltralight:
        if(strcmp(word.bytes, "amiibo") == 0) {
            reader->ultralight->type = MfUltralightAuthTypeAmiibo;
            return;
        } else if(strcmp(word.bytes, "xiaomi") == 0) {
            reader->ultralight->type = MfUltralightAuthTypeXiaomi;
            return;
        }
        reader->ultralight->type = MfUltralightAuthTypeManual;
        bool is_key = word.size == 2 * sizeof(reader->ultralight->tdes_key.data);
        key = is_key ? reader->ultralight->tdes_key.data : reader->ultralight->password.data;
        size = is_key ? sizeof(reader->ultralight->tdes_key.data) :
                        sizeof(reader->ultralight->password.data);
        break;
    case NfcProtocolSlix:
        if(strcmp(word.bytes, "tonie") == 0) {
            slix_unlock_set_method(reader->slix, SlixUnlockMethodTonieBox);
            return;
        }
        key = slix;
        size = sizeof(slix);
        break;
    case NfcProtocolFelica:
        reader->has_felica_key = true;
        key = reader->felica_key.data;
        size = sizeof(reader->felica_key.data);
        break;
    default:
        refuse("a card of this protocol has no password");
    }
    if(next_hex(&(Words){word.bytes}, key, size) != size) refuse("it has to have %zu bytes", size);
    if(reader->protocol == NfcProtocolSlix) {
        slix_unlock_set_method(reader->slix, SlixUnlockMethodManual);
        slix_unlock_set_password(
            reader->slix, slix[0] << 24 | slix[1] << 16 | slix[2] << 8 | slix[3]);
    }
}

// `read PROTOCOL [write FILE] [known FILE] [dictionary KEYS] [nested KEYS] [password ...]`, and then what is there:
// `card FILE`, `weak-card FILE` or `answers ...`.
static void read(Words* words) {
    static Reader reader;
    static Field field;
    reader.protocol = next_protocol(words);
    reader.key_cache = mf_classic_key_cache_alloc();
    reader.ultralight = mf_ultralight_auth_alloc();
    reader.slix = slix_unlock_alloc();

    const char* what = next_name(words);
    while(strcmp(what, "card") != 0 && strcmp(what, "weak-card") != 0 && strcmp(what, "answers") != 0) {
        if(strcmp(what, "write") == 0) {
            reader.write = next_device_of(words, reader.protocol);
        } else if(strcmp(what, "known") == 0) {
            reader.known = next_device_of(words, reader.protocol);
        } else if(strcmp(what, "dictionary") == 0 || strcmp(what, "nested") == 0) {
            reader.dictionary = true;
            reader.nested = *what == 'n';
            reader.keys_size = next_hex(words, reader.keys, sizeof(reader.keys));
        } else if(strcmp(what, "password") == 0) {
            next_password(words, &reader);
        } else {
            refuse("a reader does not know %s", what);
        }
        what = next_name(words);
    }
    next_field(words, what, &field);

    Nfc* radio = put_reader(&field);
    reader.poller = nfc_poller_alloc(radio, reader.protocol);
    put_settings(radio);
    open_list("talk");
    Leave leave = setjmp(field.leave);
    if(!leave) nfc_poller_start(reader.poller, on_event, &reader);
    close_list();
    put_text("ends", leave ? leave_names[leave] : reader.end);
    if(field.card.radio) put_card_if_changed(&field.card);
    if(!reader.has_read) return;

    NfcDevice* device = nfc_device_alloc();
    nfc_device_set_data(device, reader.protocol, nfc_poller_get_data(reader.poller));
    put_device(device);
}

static jmp_buf scan_leave;

static void on_scan(NfcScannerEvent event, void* context) {
    UNUSED(context);
    close_list();
    open_list("protocols");
    for(size_t i = 0; i < event.data.protocol_num; i++) {
        put_text(NULL, nfc_device_get_protocol_name(event.data.protocols[i]));
    }
    longjmp(scan_leave, LeaveDone);
}

// What the app does first of all: find out which protocols a card speaks.
static void scan(Words* words) {
    static Field field;
    next_field(words, next_name(words), &field);
    NfcScanner* scanner = nfc_scanner_alloc(put_reader(&field));
    nfc_scanner_start(scanner, on_scan, NULL);
    open_list("talk");
    Leave leave = setjmp(field.leave);
    if(!leave) leave = setjmp(scan_leave);
    if(!leave) worker_run(0);
    close_list();
    put_text("ends", leave_names[leave]);
}

// Momentum's card, and what it answers to each frame. `off` takes the field away for a moment.
static void emulate(Words* words) {
    Card card = next_card(words);
    put_settings(card.radio);

    open_list("talk");
    while(more_words(words)) {
        if(strncmp(words->rest, "off", 3) == 0) {
            next_word(words);
            put_text(NULL, "off");
            radio_card_field(card.radio, false);
            radio_card_field(card.radio, true);
            continue;
        }
        RadioFrame frame = next_frame(words), answer;
        put_line('>', &frame, "");
        put_answer(radio_card_hears(card.radio, &frame, &answer) ? RadioAnswer : RadioSilence, &answer);
    }
    close_list();

    // A reader can write.
    put_card_if_changed(&card);
}

bool answer_nfc_talk(const char* question, Words* words) {
    static const struct {
        const char* name;
        void (*answer)(Words* words);
    } questions[] = {
        {"read", read},
        {"scan", scan},
        {"emulate", emulate},
    };
    for(size_t i = 0; i < COUNT_OF(questions); i++) {
        if(strcmp(questions[i].name, question) == 0) {
            questions[i].answer(words);
            return true;
        }
    }
    return false;
}
