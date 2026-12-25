// SPDX-License-Identifier: GPL-3.0-only
// Runs the plugins of Metroflip as they are, over the shim of the oracle. One question in each run, and the answer is all
// texts that Metroflip shows, each with a zero after it. If it crashes, the program does too.
//
//     saved FILE             a card of Calypso out of a file of Metroflip, page by page
//     card FILE              the same card by radio. The first text is the file that Metroflip saves, and the second is
//                            all that it asked
//     intertic|octopus|nol|tmobilitat FILE
//     japan FILE             the history, with a text for each entry: these are the numbers behind the pictures
//     tmoney HEX...          what the card answers, one after the other. The first text is all that Metroflip asked
//     names TABLE            all numbers of a table that have a name
//     stations TRANSPORT GROUP STATION PART ...
//
// The lists of stations come from the folder METROFLIP.

#include <furi.h>
#include <furi_hal_rtc.h>
#include <nfc/nfc_device.h>
#include <nfc/protocols/iso14443_4a/iso14443_4a_poller.h>
#include <nfc/protocols/iso14443_4b/iso14443_4b_poller.h>
#include "metroflip_i.h"
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

#include "../../oracle/src/oracle.h"
#include "api/metroflip/metroflip_api.h"

// The card is not in the app's own memory, nobody waits, and there is no motor.
#define nfc_device_set_data(...)    ((void)0)
#define furi_thread_flags_wait(...) ((void)0)
// It makes four profiles of a holder out of a list that has one, and what it lets go for the others is whatever comes after
// that in memory. Whether that crashes is up to the compiler.
#define free_calypso_structure(...) ((void)0)
#undef RECORD_NOTIFICATION
#define RECORD_NOTIFICATION RECORD_STORAGE

// Each plugin is alone in its file there, and says these again.
#include "scenes/plugins/calypso.c"
#undef TAG
#define delay          delay_of_tmoney
#define check_response check_response_of_tmoney
#define MetroflipPlugin PluginOf_tmoney
#include "scenes/plugins/tmoney.c"
#undef TAG
#undef MetroflipPlugin
#define MetroflipPlugin PluginOf_intertic
#include "scenes/plugins/intertic.c"
#undef TAG
#undef MetroflipPlugin
#define MetroflipPlugin PluginOf_nol
#include "scenes/plugins/nol.c"
#undef TAG
#undef MetroflipPlugin
#define MetroflipPlugin PluginOf_tmobilitat
#include "scenes/plugins/tmobilitat.c"
#undef TAG
#undef MetroflipPlugin
#define MetroflipPlugin PluginOf_suica
#include "scenes/plugins/suica.c"

void metroflip_scene_save_result_on_enter(void* context);
void load_history(Metroflip* app, FlipperFormat* file, bool is_old);

#define INPUT_PATH "/ext/in.nfc"

static Metroflip app;
static char shown[8192];
static bool has_shown;

/** The names of the stations lose a slash by a copy of a text over itself, which C does not promise. Byte by byte, as on
 * the device, it works. */
char* strcpy(char* to, const char* from) {
    char* at = to;
    while((*at++ = *from++)) {
    }
    return to;
}

static void say(const char* text) {
    fwrite(text, 1, strlen(text) + 1, stdout);
}

static void say_shown(void) {
    if(!has_shown) refuse("nothing was shown\n");
    say(shown);
}

// What the shim says to the oracle.

void refuse(const char* format, ...) {
    va_list args;
    va_start(args, format);
    vfprintf(stderr, format, args);
    va_end(args);
    exit(1);
}

_Noreturn void oracle_crash(const char* what, const char* file, int line) {
    refuse("%s at %s:%d\n", what, file, line);
}

void oracle_assert(const char* file, int line) {
    refuse("assert at %s:%d\n", file, line);
}

typedef struct {
    const char* file;
    uint32_t line;
    uint32_t column;
} Place;

static _Noreturn void undefined(const Place* place) {
    refuse("undefined at %s:%u\n", place->file, (unsigned)place->line);
}

void __ubsan_handle_shift_out_of_bounds(const Place* place, uintptr_t left, uintptr_t right) {
    undefined(place);
}

void __ubsan_handle_divrem_overflow(const Place* place, uintptr_t left, uintptr_t right) {
    undefined(place);
}

void __ubsan_handle_float_cast_overflow(const Place* place, uintptr_t from) {
    undefined(place);
}

void __ubsan_handle_out_of_bounds(const Place* place, uintptr_t index) {
    undefined(place);
}

// The settings of a new Flipper.

FuriHalRtcLocaleTimeFormat furi_hal_rtc_get_locale_timeformat(void) {
    return FuriHalRtcLocaleTimeFormat24h;
}

FuriHalRtcLocaleDateFormat furi_hal_rtc_get_locale_dateformat(void) {
    return FuriHalRtcLocaleDateFormatDMY;
}

// The screens.

/** Many names in the Makefile lead here. */
__attribute__((used)) int nobody(void) {
    return 0;
}

void widget_add_text_scroll_element(
    Widget* widget,
    uint8_t x,
    uint8_t y,
    uint8_t width,
    uint8_t height,
    const char* text) {
    has_shown = true;
    snprintf(shown, sizeof(shown), "%s", text);
}

View* view_alloc(void) {
    return calloc(1, sizeof(void*));
}

void view_allocate_model(View* view, ViewModelType type, size_t size) {
    *(void**)view = calloc(1, size);
}

void* view_get_model(View* view) {
    return *(void**)view;
}

static bool is_over;

bool scene_manager_search_and_switch_to_previous_scene(SceneManager* manager, uint32_t scene) {
    return is_over = true;
}

// The files.

static void put_file(const char* path, const char* from) {
    static char bytes[1 << 20];
    FILE* file = fopen(from, "rb");
    if(!file) return;
    card_put(path, bytes, fread(bytes, 1, sizeof(bytes), file));
    fclose(file);
}

bool __real_storage_file_open(File* file, const char* path, FS_AccessMode access, FS_OpenMode mode);

/** The lists of Metroflip are more files than the shim has room for. */
bool __wrap_storage_file_open(File* file, const char* path, FS_AccessMode access, FS_OpenMode mode) {
    if(strncmp(path, "/assets/", 8) == 0) {
        char from[512];
        snprintf(from, sizeof(from), "%s/files/%s", getenv("METROFLIP"), path + 8);
        put_file(path, from);
    }
    return __real_storage_file_open(file, path, access, mode);
}

// The cards.

static char** answers;
static char asked[2048];

static void hear(const BitBuffer* tx) {
    char* end = asked + strlen(asked);
    if(end != asked) *end++ = ' ';
    for(size_t i = 0; i < bit_buffer_get_size_bytes(tx); i++) {
        end += snprintf(end, asked + sizeof(asked) - end, "%02X", bit_buffer_get_byte(tx, i));
    }
}

static uint16_t chosen;

/** A card of Calypso that has the records of the file. */
Iso14443_4bError
    iso14443_4b_poller_send_block(Iso14443_4bPoller* poller, const BitBuffer* tx, BitBuffer* rx) {
    hear(tx);
    const uint8_t* command = bit_buffer_get_data(tx);
    static const uint8_t found[] = {0x90, 0x00}, not_found[] = {0x6A, 0x83};
    bit_buffer_reset(rx);
    if(command[1] == 0xA4) {
        chosen = command[5] << 8 | command[6];
        bit_buffer_append_bytes(rx, found, sizeof(found));
        return Iso14443_4bErrorNone;
    }
    char file[5], record[3];
    snprintf(file, sizeof(file), "%04X", chosen);
    snprintf(record, sizeof(record), "%02X", command[2]);
    const uint8_t* bytes = read_calypso_data(load_file(&app), file, record);
    if(bytes) bit_buffer_append_bytes(rx, bytes, command[4]);
    bit_buffer_append_bytes(rx, bytes ? found : not_found, sizeof(found));
    return Iso14443_4bErrorNone;
}

Iso14443_4aError
    iso14443_4a_poller_send_block(Iso14443_4aPoller* poller, const BitBuffer* tx, BitBuffer* rx) {
    hear(tx);
    if(!*answers) return Iso14443_4aErrorTimeout;
    bit_buffer_reset(rx);
    unsigned byte;
    for(const char* at = *answers++; sscanf(at, "%2x", &byte) == 1; at += 2) {
        bit_buffer_append_byte(rx, byte);
    }
    return Iso14443_4aErrorNone;
}

const NfcDeviceData* nfc_poller_get_data(const NfcPoller* poller) {
    return NULL;
}

static void read_calypso(void) {
    Iso14443_4bPollerEvent event = {.type = Iso14443_4bPollerEventTypeReady};
    calypso_poller_callback((NfcGenericEvent){NfcProtocolIso14443_4b, NULL, &event}, &app);
    if(!app.calypso_context) refuse("the card was not read\n");
}

static void say_pages(void) {
    say_shown();
    for(;;) {
        metroflip_next_button_widget_callback(GuiButtonTypeRight, InputTypePress, &app);
        if(is_over) return;
        say_shown();
    }
}

static const NfcDeviceData* loaded(NfcProtocol protocol) {
    NfcDevice* device = nfc_device_alloc();
    if(!nfc_device_load(device, INPUT_PATH)) refuse("it does not open\n");
    return nfc_device_get_data(device, protocol);
}

static void load_japan(void) {
    FlipperFormat* file = flipper_format_file_alloc(furi_record_open(RECORD_STORAGE));
    FuriString* type = furi_string_alloc();
    flipper_format_file_open_existing(file, INPUT_PATH);
    bool is_old = flipper_format_read_string(file, "Card Type", type);
    app.data_loaded = true;
    load_history(&app, file, is_old);
    suica_on_enter(&app);
}

static void say_history(void) {
    SuicaHistoryViewModel* model = view_get_model(app.suica_context->view_history);
    for(model->entry = 1; model->entry <= model->size; model->entry++) {
        suica_parse(model);
        const SuicaHistory* at = &model->history;
        FuriString* text = furi_string_alloc_printf(
            "20%02d-%02d-%02d, %d yen, ", at->year, at->month, at->day, at->balance);
        switch(at->history_type) {
        case SuicaHistoryTopUp:
            furi_string_cat(text, "top up");
            break;
        case SuicaHistoryHappyBirthday:
            furi_string_cat(text, "birthday");
            break;
        case SuicaHistoryBus:
            furi_string_cat(text, "bus");
            break;
        case SuicaHistoryPosAndTaxi:
        case SuicaHistoryVendingMachine:
            furi_string_cat_printf(
                text,
                "%s %02X%02X at %02d:%02d",
                at->history_type == SuicaHistoryPosAndTaxi ? "shop" : "machine",
                at->shop_code[0],
                at->shop_code[1],
                at->hour,
                at->minute);
            break;
        case SuicaHistoryTrain:
            furi_string_cat_printf(
                text,
                "train\n%s, %s, %s, %d, %s\n%s, %s, %s, %d, %s",
                at->entry_line.long_name,
                at->entry_line.short_name,
                furi_string_get_cstr(at->entry_station.name),
                at->entry_station.station_number,
                furi_string_get_cstr(at->entry_station.jr_header),
                at->exit_line.long_name,
                at->exit_line.short_name,
                furi_string_get_cstr(at->exit_station.name),
                at->exit_station.station_number,
                furi_string_get_cstr(at->exit_station.jr_header));
            break;
        default:
            furi_string_cat(text, "nothing");
            break;
        }
        say(furi_string_get_cstr(text));
    }
}

// The names.

const char* get_opus_service_provider(int provider);
const char* get_opus_transport_line(int line);
const char* get_navigo_service_provider(int provider);
const char* get_navigo_tariff(int tariff);
const char* get_ravkav_issuer(int issuer);
char* get_navigo_station(int group, int station, int part, int transport);

extern struct {
    uint32_t application;
    const char* name;
    const char* company;
    bool is_locked;
} cards[89];

static void say_names(const char* table) {
    static const struct {
        const char* table;
        const char* (*name)(int);
        int count;
        /** The start of what it says for a number without a name. */
        char unknown[3];
    } tables[] = {
        {"opus-provider", get_opus_service_provider, 0x100, "0x"},
        {"opus-line", get_opus_transport_line, 0x200, "0x"},
        {"navigo-provider", get_navigo_service_provider, 0x100, ""},
        {"navigo-tariff", get_navigo_tariff, 0x10000, ""},
        {"ravkav-issuer", get_ravkav_issuer, 0x100, "0x"},
    };
    char text[256];
    for(size_t i = 0; i < COUNT_OF(tables); i++) {
        if(strcmp(tables[i].table, table) != 0) continue;
        for(int at = 0; at < tables[i].count; at++) {
            const char* name = tables[i].name(at);
            const char* unknown = tables[i].unknown;
            if(*unknown ? strncmp(name, unknown, 2) == 0 : name[0] >= '0' && name[0] <= '9') continue;
            snprintf(text, sizeof(text), "%d %s", at, name);
            say(text);
        }
        return;
    }
    if(strcmp(table, "city") == 0) {
        for(size_t i = 0; i < NUM_ENTRIES; i++) {
            const InterticEntry* city = &FRA_OrganizationalAuthority_Contract_Provider[i];
            snprintf(
                text, sizeof(text), "%03X %d %s, %s", city->outer_key, city->inner_key, city->city, city->system);
            say(text);
        }
    } else if(strcmp(table, "system") == 0) {
        for(size_t i = 0; i < COUNT_OF(cards); i++) {
            snprintf(
                text,
                sizeof(text),
                "%06X %s, %s, %s",
                (unsigned)cards[i].application,
                cards[i].name,
                cards[i].company,
                cards[i].is_locked ? "locked" : "open");
            say(text);
        }
    } else {
        refuse("there is no table %s\n", table);
    }
}

int main(int count, char** words) {
    if(count < 3) refuse("see the start of metroflip.c\n");
    const char* kind = words[1];
    app.text_box_store = furi_string_alloc();
    app.calypso_file_data = furi_string_alloc();
    strcpy(app.file_path, INPUT_PATH);
    strcpy(app.delete_file_path, INPUT_PATH);
    put_file(INPUT_PATH, words[2]);

    if(strcmp(kind, "saved") == 0) {
        app.data_loaded = true;
        read_calypso();
        say_pages();
    } else if(strcmp(kind, "card") == 0) {
        read_calypso();
        char first[sizeof(shown)];
        strcpy(first, shown);
        app.card_type = "calypso";
        strcpy(app.save_buf, "out");
        metroflip_scene_save_result_on_enter(&app);
        size_t size;
        const uint8_t* file = card_get("/ext/apps_data/metroflip/out.nfc", &size);
        fwrite(file, 1, size, stdout);
        fputc(0, stdout);
        say(asked);
        strcpy(shown, first);
        say_pages();
    } else if(strcmp(kind, "intertic") == 0) {
        app.data_loaded = true;
        intertic_on_enter(&app);
        say_shown();
    } else if(strcmp(kind, "japan") == 0) {
        load_japan();
        say_history();
    } else if(strcmp(kind, "octopus") == 0) {
        load_japan();
        say_shown();
    } else if(strcmp(kind, "nol") == 0) {
        FuriString* text = furi_string_alloc();
        say(nol_parse(loaded(NfcProtocolMfDesfire), text) ? furi_string_get_cstr(text) : "none");
    } else if(strcmp(kind, "tmobilitat") == 0) {
        const Iso14443_4aData* card = loaded(NfcProtocolIso14443_4a);
        const uint8_t* bytes = iso14443_4a_get_historical_bytes(card, &app.hist_bytes_count);
        memcpy(app.hist_bytes, bytes, app.hist_bytes_count);
        FuriString* text = furi_string_alloc();
        say(tmobilitat_parse(text, &app) ? furi_string_get_cstr(text) : "none");
    } else if(strcmp(kind, "tmoney") == 0) {
        answers = &words[2];
        Iso14443_4aPollerEvent event = {.type = Iso14443_4aPollerEventTypeReady};
        tmoney_poller_callback((NfcGenericEvent){NfcProtocolIso14443_4a, NULL, &event}, &app);
        say(asked);
        say(has_shown ? shown : "none");
    } else if(strcmp(kind, "names") == 0) {
        say_names(words[2]);
    } else if(strcmp(kind, "stations") == 0) {
        for(char** at = words + 2; at + 3 < words + count; at += 4) {
            say(get_navigo_station(atoi(at[1]), atoi(at[2]), atoi(at[3]), atoi(at[0])));
        }
    } else {
        refuse("there is no question %s\n", kind);
    }
    fflush(stdout);
    _exit(0);
}
