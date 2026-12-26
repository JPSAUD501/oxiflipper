// SPDX-License-Identifier: GPL-3.0-only

// Plays a whole app of Momentum, with a clock, keys, chance, a card and a display that are made up here. It knows
// nothing of the app: played.py cuts the includes out of its source, says where it begins with -DAPP, and how many bytes
// the app keeps its game in with -DKEPT. Those bytes come out as they are, and played.py reads them.
//
// Each line is a play: until when, in milliseconds; the file on the card in hex, or -; the numbers that chance gives,
// with commas; and the keys, as 350+R for Right that goes down at 350 and 420-R for its coming up. The answers are:
//
//     state TIME HEX        what the app keeps, each time that it is another
//     tick TIME             the timer of the app went off
//     signal TIME NAMES     what the person sees, hears or feels
//     file TIME HEX         what the app wrote on the card
//     text X Y WORDS        what is written on the display in the end
//     closed TIME           the app ended by itself
//     tie TIME TYPE         a key and the timer came at once, with the type of what the key did, as in InputType. The
//                           key was first here, but on a Flipper it may be the other way
//     end USED              how many of the numbers of chance it took
//
// Every second of the clock is a second of the play, and a signal takes no time.

#include <setjmp.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// The keys, as the input service of Momentum tells of them: held for 300 ms is long, and every 150 ms more is a repeat.
typedef enum { InputKeyUp, InputKeyDown, InputKeyRight, InputKeyLeft, InputKeyOk, InputKeyBack } InputKey;
typedef enum { InputTypePress, InputTypeRelease, InputTypeShort, InputTypeLong, InputTypeRepeat } InputType;
typedef struct {
    InputKey key;
    InputType type;
} InputEvent;
enum { HELD_EACH = 150, HELD_LONG = 2, NEVER = UINT32_MAX };

typedef struct {
    uint32_t at;
    InputEvent event;
} Told;

static jmp_buf over;
static uint32_t now, until, timer_next, timer_each;
static Told told[1 << 14];
static size_t told_count, told_next;
static char* chance;
static uint32_t chance_used;
static uint8_t card[1 << 13];
static size_t card_size, card_at;
static bool card_has, card_writes;

static uint32_t given(void) {
    if (!*chance) {
        printf("no chance left\n");
        exit(1);
    }
    uint32_t number = strtoul(chance, &chance, 10);
    chance += *chance == ',';
    chance_used++;
    return number;
}

static void print_hex(const uint8_t* bytes, size_t size) {
    for (size_t i = 0; i < size; i++) {
        printf("%02x", bytes[i]);
    }
    printf("\n");
}

// What the firmware is to an app.
#define UNUSED(x) (void)(x)
#define furi_assert(x)
#define FURI_LOG_E(...)
typedef int FuriStatus;
enum { FuriStatusOk = 0, FuriStatusErrorTimeout = -2 };
#define FuriWaitForever UINT32_MAX
enum { FuriMutexTypeNormal, FuriTimerTypePeriodic, GuiLayerFullscreen };
typedef void FuriTimer, FuriMessageQueue, Gui, Canvas, Storage;
// It is 4 bytes on a Flipper, and played.py writes it so where the app keeps it.
typedef uint32_t FuriMutex;
static uint32_t furi_mutex_alloc(int type) {
    return 1;
}
#define furi_mutex_acquire(...)
#define furi_mutex_release(...)
#define furi_mutex_free(...)
#define furi_kernel_get_tick_frequency() 1000
#define furi_record_open(name) ((void*)1)
#define furi_record_close(name)
#define dolphin_deed(deed)
// The memory of a Flipper is zeros when an app gets it.
#define malloc(size) calloc(1, size)

typedef void (*Draw)(Canvas* canvas, void* kept);
typedef void (*Hear)(InputEvent* event, void* queue);
typedef struct {
    Draw draw;
    void* kept;
    Hear hear;
    void* queue;
} ViewPort;
static ViewPort port;
static ViewPort* view_port_alloc(void) {
    return &port;
}
static void view_port_draw_callback_set(ViewPort* view_port, Draw draw, void* kept) {
    port.draw = draw;
    port.kept = kept;
}
static void view_port_input_callback_set(ViewPort* view_port, Hear hear, void* queue) {
    port.hear = hear;
    port.queue = queue;
}
#define view_port_update(view_port)
#define view_port_enabled_set(...)
#define view_port_free(view_port)
#define gui_add_view_port(...)
#define gui_remove_view_port(...)

static void (*timer_calls)(void* context);
static void* timer_context;
static FuriTimer* furi_timer_alloc(void (*calls)(void*), int type, void* context) {
    timer_calls = calls;
    timer_context = context;
    return (void*)1;
}
static void furi_timer_start(FuriTimer* timer, uint32_t each) {
    timer_each = each;
    timer_next = now + each;
}
static void furi_timer_stop(FuriTimer* timer) {
    timer_next = NEVER;
}
#define furi_timer_free(timer)

// One place in the queue is enough, because an event is only made once the app has nothing left to do.
static uint8_t queued[64];
static size_t queued_size;
static FuriMessageQueue* furi_message_queue_alloc(uint32_t count, uint32_t size) {
    queued_size = size;
    return (void*)1;
}
static FuriStatus furi_message_queue_put(FuriMessageQueue* queue, const void* event, uint32_t wait) {
    memcpy(queued, event, queued_size);
    return FuriStatusOk;
}
#define furi_message_queue_free(queue)

static bool is_first_look;
static void look(void) {
    static uint8_t before[KEPT];
    if (is_first_look || memcmp(before, port.kept, KEPT)) {
        printf("state %u ", now);
        print_hex(port.kept, KEPT);
        memcpy(before, port.kept, KEPT);
        is_first_look = false;
    }
}

static FuriStatus furi_message_queue_get(FuriMessageQueue* queue, void* event, uint32_t wait) {
    look();
    uint32_t key = told_next < told_count ? told[told_next].at : NEVER;
    uint32_t next = key < timer_next ? key : timer_next;
    if (next >= until) {
        port.draw(NULL, port.kept);
        longjmp(over, 1);
    }
    now = next;
    if (key == timer_next) {
        printf("tie %u %d\n", now, told[told_next].event.type);
    }
    if (next == key) {
        port.hear(&told[told_next++].event, port.queue);
    } else {
        printf("tick %u\n", now);
        timer_next += timer_each;
        timer_calls(timer_context);
    }
    memcpy(event, queued, queued_size);
    return FuriStatusOk;
}

typedef struct {
    const char* name;
} NotificationMessage;
typedef const NotificationMessage* NotificationSequence[];
typedef void NotificationApp;
#define MESSAGE(name) static const NotificationMessage message_##name = {#name};
MESSAGE(vibro_on)
MESSAGE(vibro_off)
MESSAGE(note_ds4)
MESSAGE(note_c7)
MESSAGE(sound_off)
MESSAGE(delay_10)
MESSAGE(delay_50)
#define SEQUENCE(name)     \
    MESSAGE(sequence_##name) \
    static const NotificationSequence sequence_##name = {&message_sequence_##name, NULL};
SEQUENCE(blink_red_100)
SEQUENCE(set_only_red_255)
SEQUENCE(set_only_green_255)
SEQUENCE(set_only_blue_255)
SEQUENCE(reset_rgb)
SEQUENCE(display_backlight_enforce_on)
SEQUENCE(display_backlight_enforce_auto)
static void notification_message(NotificationApp* notification, const NotificationSequence* sequence) {
    printf("signal %u", now);
    for (const NotificationMessage* const* message = *sequence; *message; message++) {
        printf(" %s", (*message)->name);
    }
    printf("\n");
}
#define notification_message_block notification_message

typedef struct {
    uint32_t seconds;
} DateTime;
static void furi_hal_rtc_get_datetime(DateTime* datetime) {
    datetime->seconds = 1700000000 + now / 1000;
}
static uint32_t datetime_datetime_to_timestamp(DateTime* datetime) {
    return datetime->seconds;
}
#define rand() ((int)given())
static void furi_hal_random_fill_buf(uint8_t* bytes, uint32_t size) {
    for (uint32_t i = 0; i < size; i++) {
        bytes[i] = given();
    }
}

typedef int File;
enum { FSAM_READ, FSAM_WRITE, FSOM_OPEN_EXISTING, FSOM_CREATE_ALWAYS };
#define APP_DATA_PATH(name) name
static File file;
static File* storage_file_alloc(Storage* storage) {
    return &file;
}
static bool storage_file_open(File* file, const char* path, int access, int mode) {
    card_writes = access == FSAM_WRITE;
    card_at = 0;
    if (card_writes) {
        card_size = 0;
        card_has = true;
    }
    return card_has;
}
static size_t storage_file_read(File* file, void* bytes, size_t size) {
    size_t count = size < card_size - card_at ? size : card_size - card_at;
    memcpy(bytes, card + card_at, count);
    card_at += count;
    return count;
}
static size_t storage_file_write(File* file, const void* bytes, size_t size) {
    memcpy(card + card_size, bytes, size);
    card_size += size;
    return size;
}
static void storage_file_close(File* file) {
    if (card_writes) {
        printf("file %u ", now);
        print_hex(card, card_size);
    }
    card_writes = false;
}
#define storage_file_free(file)

enum { ColorWhite, ColorBlack, FontPrimary, FontSecondary, AlignLeft, AlignCenter, AlignTop, AlignBottom };
enum { CanvasDirectionBottomToTop };
#define canvas_draw_frame(...)
#define canvas_draw_rframe(...)
#define canvas_draw_box(...)
#define canvas_draw_dot(...)
#define canvas_set_color(...)
#define canvas_set_font(...)
#define canvas_set_font_direction(...)
static void canvas_draw_str_aligned(Canvas* canvas, int x, int y, int across, int down, const char* text) {
    printf("text %d %d %s\n", x, y, text);
}

#include "app.c"

static void tell(uint32_t at, InputKey key, InputType type) {
    if (told_count == sizeof told / sizeof *told) {
        printf("too many keys\n");
        exit(1);
    }
    told[told_count++] = (Told){at, {key, type}};
}

static void read_keys(char* keys) {
    static const char names[] = "UDRLOB";
    uint32_t down[6];
    memset(down, 0xff, sizeof down);
    while (*keys) {
        uint32_t at = strtoul(keys, &keys, 10);
        bool is_down = *keys++ == '+';
        InputKey key = strchr(names, *keys++) - names;
        keys += *keys == ',';
        if (is_down) {
            tell(at, key, InputTypePress);
            down[key] = at;
            continue;
        }
        uint32_t count = 1;
        for (; down[key] + count * HELD_EACH < at; count++) {
            if (count >= HELD_LONG) {
                tell(down[key] + count * HELD_EACH, key, count == HELD_LONG ? InputTypeLong : InputTypeRepeat);
            }
        }
        if (count <= HELD_LONG) {
            tell(at, key, InputTypeShort);
        }
        tell(at, key, InputTypeRelease);
    }
    // Two events of one moment stay in the order in which they were told.
    for (size_t i = 1; i < told_count; i++) {
        for (size_t j = i; j && told[j - 1].at > told[j].at; j--) {
            Told one = told[j];
            told[j] = told[j - 1];
            told[j - 1] = one;
        }
    }
}

int main(void) {
    static char line[1 << 17];
    while (fgets(line, sizeof line, stdin)) {
        line[strcspn(line, "\n")] = 0;
        char* rest = line;
        until = strtoul(strsep(&rest, ";"), NULL, 10);
        char* hex = strsep(&rest, ";");
        chance = strsep(&rest, ";");
        now = 0;
        timer_next = NEVER;
        told_count = told_next = card_size = chance_used = 0;
        card_has = *hex != '-';
        for (; card_has && *hex; hex += 2) {
            unsigned byte;
            sscanf(hex, "%2x", &byte);
            card[card_size++] = byte;
        }
        read_keys(rest);
        is_first_look = true;
        if (!setjmp(over)) {
            APP(NULL);
            printf("closed %u\n", now);
        }
        printf("end %u\n", chance_used);
    }
}
