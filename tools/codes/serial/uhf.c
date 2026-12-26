// SPDX-License-Identifier: GPL-3.0-only

// Momentum's Simultaneous RFID Reader, talking to a YRM100 and to a Raspberry Pi that are made up here. The module has one
// tag near it, and answers as the document of the M100 says.

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// In a Flipper it gives zeros. The app counts on that, and also forgets the end of some texts.
#define malloc(size) calloc(1, (size) + 8)
#define UNUSED(x) (void)(x)
#define furi_assert(x) (void)(x)
#define FURI_LOG_D(...)
#define FURI_LOG_E(...)
#define notification_message(...)
#define dolphin_deed(...)
#define APP_DATA_PATH(path) path
#define with_view_model(view, type, code, update) \
    {                                             \
        type = (void *)(view);                    \
        code                                      \
    }

typedef struct {
    char text[2048];
} FuriString;
#define furi_string_alloc() ((FuriString *)calloc(1, sizeof(FuriString)))
#define furi_string_free(string) free(string)
#define furi_string_get_cstr(string) ((const char *)(string)->text)
#define furi_string_printf(string, ...) snprintf((string)->text, sizeof((string)->text), __VA_ARGS__)
#define furi_string_cat_printf(string, ...) \
    snprintf((string)->text + strlen((string)->text), 2048 - strlen((string)->text), __VA_ARGS__)
#define furi_string_set_str(string, from) snprintf((string)->text, sizeof((string)->text), "%s", from)
#define furi_string_set(string, from) _Generic((from), FuriString *: set_string, default: set_text)(string, from)

static void set_string(FuriString *string, const void *from) {
    if (from) memcpy(string->text, ((const FuriString *)from)->text, sizeof(string->text));
}

static void set_text(FuriString *string, const void *from) {
    furi_string_set_str(string, (const char *)from);
}

typedef int FuriHalBus;
typedef int FuriHalSerialHandle;
typedef int FuriHalSerialRxEvent;
typedef void FuriThread;
typedef void (*FuriHalSerialAsyncRxCallback)(FuriHalSerialHandle *, FuriHalSerialRxEvent, void *);
#define FuriHalBusUSART1 1
#define FuriHalSerialIdUsart 1
#define FuriHalSerialRxEventData 1
#define furi_hal_serial_control_acquire(id) NULL
#define furi_hal_serial_control_release(handle)
#define furi_hal_bus_is_enabled(bus) true
#define furi_hal_serial_init(handle, speed)
#define furi_hal_serial_deinit(handle)
#define furi_hal_serial_tx_wait_complete(handle)
#define furi_hal_serial_set_br(handle, speed) printf("speed: %u\n", (unsigned)(speed))

static FuriHalSerialAsyncRxCallback callback;
static void *callback_context;
static uint8_t arrived;

static void furi_hal_serial_async_rx_start(void *handle, FuriHalSerialAsyncRxCallback to, void *context, bool errors) {
    callback = to;
    callback_context = context;
}

static uint8_t furi_hal_serial_async_rx(void *handle) {
    return arrived;
}

static void furi_hal_serial_tx(void *handle, uint8_t *data, size_t size);

// What the lines of a Raspberry Pi change in the app.
#define WRITE_EPC_OK "EPC Written!"
#define WRITE_EPC_FAIL "Write Failed!"

typedef enum {
    UHFReaderStateIdle,
    UHFReaderStateWaitForNumber,
    UHFReaderStateCollectEPCs,
    UHFReaderStateDoneCollecting,
    UHFReaderStateWaitForTID,
    UHFReaderStateCollectTIDs,
    UHFReaderStateDoneCollectingTIDs,
    UHFReaderStateWaitForRES,
    UHFReaderStateCollectRESs,
    UHFReaderStateDoneCollectingRESs,
    UHFReaderStateWaitForMEM,
    UHFReaderStateCollectMEMs,
    UHFReaderStateDoneCollectingMEMs,
} UHFReaderState;

typedef struct {
    uint32_t CurEpcIndex, NumEpcsRead;
    bool IsReading;
    FuriString *EpcValue;
} UHFReaderConfigModel;

typedef struct {
    FuriString *Epc, *Tid, *Reserved, *User;
} UHFRFIDTagModel;

typedef struct {
    FuriString *TidValue, *ResValue, *MemValue, *WriteFunction;
} UHFReaderWriteModel;

typedef struct {
    UHFReaderState State;
    UHFReaderConfigModel *ViewRead;
    UHFRFIDTagModel *ViewEpc;
    UHFReaderWriteModel *ViewWrite;
    uint32_t CurEpcIndex, CurTidIndex, CurResIndex, CurMemIndex;
    uint32_t NumberOfEpcsToRead, NumberOfTidsToRead, NumberOfResToRead, NumberOfMemToRead;
    long SelectedTagIndex;
    char **EpcValues, **TidValues, **ResValues, **MemValues;
    char *TempSaveBuffer;
    FuriString *EpcName, *EpcToWrite;
    void *EpcFile, *UartHelper, *Notifications;
    bool IsReading;
} UHFReaderApp;

#define flipper_format_file_open_existing(file, path) true
#define flipper_format_file_close(file)
#define flipper_format_update_string_cstr(file, key, value) (printf("file: \"%s\"\n", value), true)
#define uart_helper_send(helper, text, length) printf("send: \"%.*s\\n\"\n", (int)(length) - 1, text)

#include THEIRS

typedef struct {
    int8_t strength;
    uint16_t control;
    uint8_t epc[62];
    size_t epc_words;
    uint8_t banks[4][128];
    size_t words[4];
} fake_t;

static fake_t tag;
static bool is_near;

static void hex(const char *key, const uint8_t *bytes, size_t count) {
    printf("%s: ", key);
    for (size_t at = 0; at < count; at++) printf("%02X", bytes[at]);
    printf("\n");
}

static uint32_t number(const uint8_t *at) {
    return (uint32_t)at[0] << 24 | at[1] << 16 | at[2] << 8 | at[3];
}

static size_t add_code(uint8_t *to) {
    to[0] = tag.control >> 8;
    to[1] = tag.control;
    memcpy(to + 2, tag.epc, tag.epc_words * 2);
    return 2 + tag.epc_words * 2;
}

static void answer(uint8_t kind, uint8_t command, const uint8_t *values, size_t count) {
    uint8_t frame[256] = {0xbb, kind, command, count >> 8, count};
    memcpy(frame + 5, values, count);
    for (size_t at = 1; at < 5 + count; at++) frame[5 + count] += frame[at];
    frame[6 + count] = 0x7e;
    hex("hear", frame, count + 7);
    for (size_t at = 0; at < count + 7; at++) {
        arrived = frame[at];
        callback(NULL, FuriHalSerialRxEventData, callback_context);
    }
}

// What a command says about a tag: the length of its code, that, and one last byte. An error has its number before.
static void answer_with_tag(uint8_t command, int error, const uint8_t *data, size_t length) {
    uint8_t values[256];
    size_t count = 0;
    if (error) values[count++] = error;
    size_t place = count++;
    count += values[place] = add_code(values + count);
    memcpy(values + count, data, length);
    count += length;
    if (!length && !error) values[count++] = 0;
    answer(1, error ? 0xff : command, values, count);
}

static void furi_hal_serial_tx(void *handle, uint8_t *data, size_t size) {
    const uint8_t command = data[2], *values = data + 5;
    const size_t length = data[3] << 8 | data[4], whole = length + 7;
    static const char *labels[] = {"\0M100 V1.00", "\1V2.3.5", "\2MagicRf"};
    hex("send", data, whole);
    if (size != whole) printf("too many: %zu\n", size - whole);
    const uint8_t done = 0;
    const uint32_t access = number(tag.banks[0] + 4);
    const bool is_wrong = access && length >= 4 && number(values) != access;
    const uint8_t error_no_tag[] = {command == 0x39 ? 0x09 : command == 0x49 ? 0x10 : command == 0x82 ? 0x13 : 0x12};
    switch (command) {
    case 0x03:
        answer(1, command, (const uint8_t *)labels[values[0]], strlen(labels[values[0]] + 1) + 1);
        break;
    case 0x22: {
        uint8_t body[80] = {tag.strength};
        const size_t count = 1 + add_code(body + 1);
        const uint16_t crc = crc16_genibus(body + 1, count - 1);
        body[count] = crc >> 8;
        body[count + 1] = crc;
        const uint8_t none = 0x15;
        if (is_near) answer(2, command, body, count + 2);
        else answer(1, 0xff, &none, 1);
        break;
    }
    case 0x39: {
        const size_t bank = values[4], from = values[5] << 8 | values[6], count = values[7] << 8 | values[8];
        if (!is_near) answer(1, 0xff, error_no_tag, 1);
        else if (is_wrong) answer_with_tag(command, 0x16, NULL, 0);
        else if (from + count > tag.words[bank]) answer_with_tag(command, 0xa3, NULL, 0);
        else answer_with_tag(command, 0, tag.banks[bank] + from * 2, count * 2);
        break;
    }
    case 0x49: {
        const size_t bank = values[4], from = values[5] << 8 | values[6], count = values[7] << 8 | values[8];
        if (!is_near) answer(1, 0xff, error_no_tag, 1);
        else if (is_wrong) answer_with_tag(command, 0x16, NULL, 0);
        else if (bank != 1 && from + count > tag.words[bank]) answer_with_tag(command, 0xb3, NULL, 0);
        else answer_with_tag(command, 0, NULL, 0);
        break;
    }
    case 0x82:
        if (!is_near) answer(1, 0xff, error_no_tag, 1);
        else answer_with_tag(command, is_wrong ? 0x16 : 0, NULL, 0);
        break;
    case 0x65:
        if (!is_near || number(values) != number(tag.banks[0])) answer(1, 0xff, error_no_tag, 1);
        else answer_with_tag(command, 0, NULL, 0);
        break;
    case 0x11:
        break;
    default:
        answer(1, command, &done, 1);
    }
}

static M100Module *module;
static UHFTag *read_tag;

static void status(M100ResponseType type) {
    static const char *names[] = {"ok", "invalid", "no tag", "overrun", "silent", "wrong sum", "password"};
    printf("status: %s\n", names[type]);
}

static void about(int which, char *(*get)(M100Module *)) {
    printf("ask: about %d\n", which);
    const char *label = get(module);
    printf("label: \"");
    for (; *label; label++) printf(*label == '"' ? "\\\"" : *label < ' ' || *label > '~' ? "\\x%02X" : "%c", (uint8_t)*label);
    printf("\"\n");
}

static void poll(void) {
    printf("ask: poll\n");
    M100ResponseType type = m100_single_poll(module, read_tag);
    status(type);
    if (type) return;
    printf("control: %u\ncrc: %u\n", read_tag->epc->pc, read_tag->epc->crc);
    hex("epc", read_tag->epc->data, read_tag->epc->size);
}

static void select_it(void) {
    printf("ask: select ");
    for (size_t at = 0; at < read_tag->epc->size; at++) printf("%02X", read_tag->epc->data[at]);
    printf("\n");
    status(m100_set_select(module, read_tag));
}

static void read_bank(uint32_t password, BankType bank, int count) {
    printf("ask: read %u %u 0 %u\n", password, bank, count);
    M100ResponseType type = m100_read_label_data_storage(module, read_tag, bank, password, count);
    status(type);
    if (type) return;
    if (bank == TIDBank) hex("words", read_tag->tid->data, read_tag->tid->size);
    if (bank == UserBank) hex("words", read_tag->user->data, read_tag->user->size);
    if (bank != ReservedBank) return;
    uint8_t both[8];
    memcpy(both, read_tag->reserved->kill_password, 4);
    memcpy(both + 4, read_tag->reserved->access_password, 4);
    hex("words", both, 8);
}

static void write_bank(uint32_t password, BankType bank, int from, const uint8_t *bytes, size_t size, UHFTag *with) {
    printf("ask: write %u %u 0 ", password, bank);
    for (size_t at = 0; at < size; at++) printf("%02X", bytes[at]);
    printf("\n");
    status(m100_write_label_data_storage(module, with, read_tag, bank, from, password));
}

static void lock(uint32_t password, BankType bank, LockType type) {
    static const char *banks[] = {"", "epc", "tid", "", "kill", "access", "user"};
    static const char *types[] = {"on-forever", "on", "off", "off-forever"};
    printf("ask: lock %u %s %s\n", password, banks[bank], types[type]);
    status(m100_lock_label_data(module, bank, password, type));
}

static void kill_it(uint32_t password) {
    printf("ask: kill %u\n", password);
    status(m100_kill_tag(module, password));
}

static void new_tag(int words, uint8_t seed) {
    memset(&tag, 0, sizeof(tag));
    tag.strength = -55 - seed;
    tag.epc_words = words;
    tag.control = words << 11 | 0x0400;
    for (int at = 0; at < words * 2; at++) tag.epc[at] = seed + at * 17;
    tag.words[0] = 4;
    tag.words[2] = 6;
    tag.words[3] = 8;
    for (int bank = 0; bank < 4; bank++)
        for (size_t at = 0; at < tag.words[bank] * 2; at++) tag.banks[bank][at] = seed + bank * 64 + at * 3;
    is_near = true;
    uhf_tag_reset(read_tag);
}

static void talk(void) {
    module = m100_module_alloc();
    read_tag = uhf_tag_alloc();

    printf("\n[about]\n");
    about(0, m100_get_hardware_version);
    about(1, m100_get_software_version);
    about(2, m100_get_manufacturers);

    printf("\n[settings]\n");
    static const int regions[] = {1, 2, 3, 4, 6};
    for (int at = 0; at < 5; at++) {
        printf("ask: region %d\n", regions[at]);
        m100_set_working_region(module, regions[at]);
    }
    static const int powers[] = {1, 2000, 2700};
    for (int at = 0; at < 3; at++) {
        printf("ask: power %d\n", powers[at]);
        m100_set_transmitting_power(module, powers[at]);
    }
    for (int at = 0; at < BAUD_RATES_COUNT; at++) {
        printf("ask: speed %u\n", BAUD_RATES[at]);
        m100_set_baudrate(module, BAUD_RATES[at]);
    }

    static const int lengths[] = {6, 8, 2};
    for (int at = 0; at < 3; at++) {
        printf("\n[a tag with a code of %d words]\n", lengths[at]);
        new_tag(lengths[at], at + 1);
        const uint32_t access = number(tag.banks[0] + 4), kill = number(tag.banks[0]);
        poll();
        select_it();
        read_bank(access, TIDBank, 6);
        read_bank(access, TIDBank, 7);
        read_bank(access, UserBank, 8);
        read_bank(access, ReservedBank, 4);
        read_bank(access + 1, UserBank, 2);

        UHFTag *with = uhf_tag_alloc();
        uint8_t bytes[40];
        for (int byte = 0; byte < 40; byte++) bytes[byte] = byte * 11 + at;
        uhf_tag_set_user(with, bytes, 16);
        uhf_tag_set_tid(with, bytes, 12);
        uhf_tag_set_kill_pwd(with, bytes, 8);
        uhf_tag_set_access_pwd(with, bytes, 8);
        write_bank(access, UserBank, 0, bytes, 16, with);
        write_bank(access, TIDBank, 0, bytes, 12, with);
        write_bank(access, ReservedBank, 0, bytes, 4, with);
        write_bank(access, ReservedBank, 1, bytes, 8, with);
        write_bank(access + 1, UserBank, 0, bytes, 16, with);
        // The sum of the old code, the control and the new one.
        uint8_t code[4 + 12] = {read_tag->epc->crc >> 8, read_tag->epc->crc, 0x34, 0};
        memcpy(code + 4, bytes, 12);
        uhf_tag_set_epc(with, bytes, 12);
        uhf_tag_set_epc_pc(with, 0x3400);
        write_bank(access, EPCBank, 0, code, 16, with);

        if (at == 0) {
            static const BankType banks[] = {KillPwd, AccessPwd, EPCBank, TIDBank, FileZero};
            for (int bank = 0; bank < 5; bank++)
                for (int type = 0; type < 4; type++) lock(access, banks[bank], type);
            lock(access + 1, EPCBank, Lock);
        }
        kill_it(kill + 1);
        kill_it(kill);
    }

    printf("\n[no tag]\n");
    is_near = false;
    poll();
    read_bank(0, TIDBank, 6);
    lock(0, EPCBank, Lock);

    // It looks for the length of a bank by halves, and takes the last answer for all of it.
    printf("\n[a chip number of 6 words]\n");
    new_tag(6, 9);
    UHFWorker worker = {.module = module, .DefaultAP = number(tag.banks[0] + 4)};
    tag.strength = -40;
    poll();
    read_bank_till_max_length(&worker, read_tag, TIDBank);
    hex("bank", tag.banks[2], 12);
    hex("found", read_tag->tid->data, read_tag->tid->size);
}

static void text(const char *key, const FuriString *value) {
    printf("%s: \"%s\"\n", key, value->text);
}

static void lines(void) {
    UHFReaderConfigModel read = {.EpcValue = furi_string_alloc()};
    UHFRFIDTagModel epc = {furi_string_alloc(), furi_string_alloc(), furi_string_alloc(), furi_string_alloc()};
    UHFReaderWriteModel write = {furi_string_alloc(), furi_string_alloc(), furi_string_alloc(), furi_string_alloc()};
    UHFReaderApp app = {.ViewRead = &read, .ViewEpc = &epc, .ViewWrite = &write};
    char ***values[] = {&app.EpcValues, &app.TidValues, &app.ResValues, &app.MemValues};
    for (int at = 0; at < 4; at++) *values[at] = calloc(128 * 41, sizeof(char *));
    static const char *said[] = {
        "TID", "2", "E2801160600002054E1B1234", "E2801160600002054E1B5678", "end", "ok",
        "TR", "2", "300833B2DDD9014000000001", "300833B2DDD9014000000002", "end", "ok",
        "RES", "2", "0000000012345678", "0000000000000000", "end", "ok",
        "MEM", "2", "00112233445566778899AABBCCDDEEFF", "FFEEDDCCBBAA99887766554433221100", "end", "ok",
    };
    FuriString *line = furi_string_alloc();
    printf("\n[a Raspberry Pi with two tags]\n");
    for (size_t at = 0; at < sizeof(said) / sizeof(*said); at++) {
        printf("hear: \"%s\\n\"\n", said[at]);
        furi_string_set_str(line, said[at]);
        uart_demo_process_line(line, &app);
    }
    text("epc", epc.Epc);
    text("tid", epc.Tid);
    text("passwords", epc.Reserved);
    text("user", epc.User);

    static const char *writes[] = {"EVOK", "EVBAD", "RVOK", "RVBAD", "TVOK", "TVBAD", "UVOK", "UVBAD"};
    static const char *news[] = {"300833B2DDD9014000000003", "0000000087654321", "E280116060000205", "00FF00FF"};
    app.EpcName = furi_string_alloc();
    app.EpcToWrite = epc.Epc;
    furi_string_set_str(app.EpcName, "Gate");
    write.TidValue = epc.Tid;
    write.ResValue = epc.Reserved;
    write.MemValue = epc.User;
    for (int at = 0; at < 8; at++) {
        printf("\n[a Raspberry Pi that wrote: %s]\n", writes[at]);
        app.TempSaveBuffer = (char *)news[at / 2];
        printf("hear: \"%s\\n\"\n", writes[at]);
        furi_string_set_str(line, writes[at]);
        uart_demo_process_line(line, &app);
        text("shown", write.WriteFunction);
    }
}

static void part(const char *key, const char *value) {
    if (value) printf("%s: \"%s\"\n", key, value);
}

static void saved(void) {
    static const char *lines[] = {
        "Gate:300833B2DDD9014000000001:E2801160600002054E1B1234:0000000012345678:0011223344556677:3400:1F2E",
        "Old door:E2003412:XXXXXXXX:XXXXXXXX:XXXXXXXX:XXXX:XXXX",
        "Written:300833B2DDD9014000000001:E2801160600002054E1B1234:0000000012345678:0011223344556677",
    };
    for (int at = 0; at < 3; at++) {
        printf("\n[saved %d]\nline: \"%s\"\n", at, lines[at]);
        part("name", extract_name(lines[at]));
        part("epc", extract_epc(lines[at]));
        part("tid", extract_tid(lines[at]));
        part("passwords", extract_res(lines[at]));
        part("user", extract_mem(lines[at]));
        part("control", extract_pc(lines[at]));
        part("crc", extract_crc(lines[at]));
    }
}

int main(void) {
    talk();
    lines();
    saved();
    return 0;
}
