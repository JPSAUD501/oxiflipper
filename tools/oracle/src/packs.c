// SPDX-License-Identifier: GPL-3.0-only
// The packs that change how the device looks, and the home screen with its animations.
#include "../shim/home.h"

#include "oracle.h"

#include <applications/services/desktop/animations/animation_manager.h>
#include <applications/services/desktop/animations/animation_storage_i.h>
#include <applications/services/desktop/helpers/slideshow.h>
#include <applications/services/dolphin/dolphin.h>
#include <applications/services/gui/canvas_i.h>
#include <applications/services/gui/elements.h>
#include <applications/services/gui/view_i.h>
#include <applications/services/gui/view_stack.h>
#include <applications/services/power/power_service/power.h>
#include <assets_dolphin_blocking.h>
#include <assets_dolphin_internal.h>
#include <assets_icons.h>
#include <gui/icon_i.h>
#include <lib/momentum/asset_packs_i.h>
#include <lib/momentum/settings.h>
#include <storage/storage.h>
#include <signal.h>
#include <string.h>
#include <toolbox/compress.h>
#include <ucontext.h>

#define PACK            "made"
#define FOLDER          "/ext/asset_packs/" PACK
#define TIMERS_CAPACITY 4
#define ROWS_CAPACITY   (128 * 64 / 8)

// The clock. It starts away from zero, because Momentum counts back from now.
#define START 1000000

struct FuriTimer {
    FuriTimerCallback callback;
    void* context;
    bool is_periodic;
    uint32_t period;
    uint32_t ends;
};

static FuriTimer timers[TIMERS_CAPACITY];
static size_t timers_count;
static uint32_t now = START;

// What the home screen asks the other services.
static DolphinStats stats = {.level = 1};
static bool is_battery_tired;
static const char* chosen = "";

// The last animation that the display had, as the draw functions saw it.
typedef struct {
    int32_t y;
    int32_t picture;
    bool has_bubble;
    int32_t bubble_x;
    int32_t bubble_y;
    char text[128];
    Align across;
    Align along;
} Drawn;

static Drawn drawn;
static View* home;

const size_t DOLPHIN_LEVEL_COUNT = 30;

// The GPS of the sub-GHz app reads its port from here too.
MomentumSettings momentum_settings = {.anim_speed = 100, .uart_nmea_channel = FuriHalSerialIdUsart};

// ---------------------------------------------------------------------------------------------------------------------
// The clock

FuriTimer* furi_timer_alloc(FuriTimerCallback callback, FuriTimerType type, void* context) {
    if(timers_count == TIMERS_CAPACITY) refuse("too many timers");
    FuriTimer* timer = &timers[timers_count++];
    *timer = (FuriTimer){.callback = callback, .context = context, .is_periodic = type == FuriTimerTypePeriodic};
    return timer;
}

void furi_timer_free(FuriTimer* timer) {
    timer->period = 0;
}

// A timer of zero does not run. Momentum starts one like that when an animation is to stay for ever.
FuriStatus furi_timer_start(FuriTimer* timer, uint32_t ticks) {
    timer->period = ticks;
    timer->ends = now + ticks;
    return FuriStatusOk;
}

FuriStatus furi_timer_stop(FuriTimer* timer) {
    timer->period = 0;
    return FuriStatusOk;
}

uint32_t furi_timer_get_expire_time(FuriTimer* timer) {
    return timer->ends;
}

uint32_t furi_get_tick(void) {
    return now;
}

static bool next_timer(uint32_t until) {
    FuriTimer* first = NULL;
    for(size_t i = 0; i < timers_count; i++) {
        FuriTimer* timer = &timers[i];
        if(timer->period && timer->ends <= until && (!first || timer->ends < first->ends)) first = timer;
    }
    if(!first) return false;
    now = first->ends;
    if(first->is_periodic) {
        first->ends += first->period;
    } else {
        first->period = 0;
    }
    first->callback(first->context);
    return true;
}

// ---------------------------------------------------------------------------------------------------------------------
// The other services

void* furi_record_open(const char* name) {
    return (void*)name;
}

void furi_log_print_format(FuriLogLevel level, const char* tag, const char* format, ...) {
    UNUSED(level);
    UNUSED(tag);
    if(strcmp(format, "Select \'%s\' animation") != 0) return;
    va_list args;
    va_start(args, format);
    chosen = strdup(va_arg(args, const char*));
    va_end(args);
}

// Nobody publishes: a request says when something changed.
FuriPubSubSubscription* furi_pubsub_subscribe(FuriPubSub* pubsub, FuriPubSubCallback callback, void* context) {
    UNUSED(pubsub);
    UNUSED(callback);
    UNUSED(context);
    return NULL;
}

void furi_pubsub_unsubscribe(FuriPubSub* pubsub, FuriPubSubSubscription* subscription) {
    UNUSED(pubsub);
    UNUSED(subscription);
}

FuriPubSub* storage_get_pubsub(Storage* storage) {
    UNUSED(storage);
    return NULL;
}

FuriPubSub* dolphin_get_pubsub(Dolphin* dolphin) {
    UNUSED(dolphin);
    return NULL;
}

DolphinStats dolphin_stats(Dolphin* dolphin) {
    UNUSED(dolphin);
    return stats;
}

void dolphin_upgrade_level(Dolphin* dolphin) {
    UNUSED(dolphin);
    stats.level_up_is_pending = false;
    stats.level++;
}

bool power_is_battery_healthy(Power* power) {
    UNUSED(power);
    return !is_battery_tired;
}

// ---------------------------------------------------------------------------------------------------------------------
// The display

ViewStack* view_stack_alloc(void) {
    return (ViewStack*)&home;
}

void view_stack_add_view(ViewStack* stack, View* view) {
    UNUSED(stack);
    home = view;
}

void view_stack_remove_view(ViewStack* stack, View* view) {
    UNUSED(stack);
    UNUSED(view);
}

View* view_stack_get_view(ViewStack* stack) {
    UNUSED(stack);
    return home;
}

size_t canvas_height(const Canvas* canvas) {
    UNUSED(canvas);
    return 64;
}

// A picture in these requests is plain, and its first row has only its number.
void canvas_draw_bitmap(Canvas* canvas, int32_t x, int32_t y, size_t width, size_t height, const uint8_t* bitmap) {
    UNUSED(canvas);
    UNUSED(x);
    UNUSED(width);
    UNUSED(height);
    drawn.y = y;
    drawn.picture = bitmap[1];
}

void canvas_draw_icon(Canvas* canvas, int32_t x, int32_t y, const Icon* icon) {
    canvas_draw_bitmap(canvas, x, y, icon->width, icon->height, icon->frames[0]);
}

void elements_bubble_str(Canvas* canvas, int32_t x, int32_t y, const char* text, Align across, Align along) {
    UNUSED(canvas);
    furi_check(text);
    drawn.has_bubble = true;
    drawn.bubble_x = x;
    drawn.bubble_y = y;
    strlcpy(drawn.text, text, sizeof(drawn.text));
    drawn.across = across;
    drawn.along = along;
}

static const char* const sides[] = {
    [AlignLeft] = "Left",
    [AlignRight] = "Right",
    [AlignTop] = "Top",
    [AlignBottom] = "Bottom",
    [AlignCenter] = "Center",
};

static void look(void) {
    static Drawn before;
    static const char* chosen_before = "";
    memset(&drawn, 0, sizeof(drawn));
    drawn.picture = -1;
    static Canvas canvas;
    view_draw(home, &canvas);
    if(memcmp(&before, &drawn, sizeof(drawn)) == 0 && strcmp(chosen, chosen_before) == 0) return;
    before = drawn;
    chosen_before = chosen;

    open_object(NULL);
    put_number("at", now - START);
    put_text("name", chosen);
    put_number("y", drawn.y);
    put_number("picture", drawn.picture);
    if(drawn.has_bubble) {
        open_object("bubble");
        put_number("x", drawn.bubble_x);
        put_number("y", drawn.bubble_y);
        put_text("text", drawn.text);
        put_text("across", sides[drawn.across]);
        put_text("along", sides[drawn.along]);
        close_object();
    }
    close_object();
}

// ---------------------------------------------------------------------------------------------------------------------
// The animations and icons that are inside the firmware

static const uint8_t blank[] = {0, 0};
static const uint8_t* const blank_frames[] = {blank, blank};
static const uint8_t blank_order[] = {0};

#define INSIDE(the_name, the_width, the_height, most_butthurt, first_level, last_level, the_weight) \
    {                                                                                               \
        .animation =                                                                                \
            &(const BubbleAnimation){                                                               \
                .icon_animation =                                                                   \
                    {.width = the_width,                                                            \
                     .height = the_height,                                                          \
                     .frame_count = 1,                                                              \
                     .frame_rate = 1,                                                               \
                     .frames = blank_frames},                                                       \
                .frame_order = blank_order,                                                         \
                .passive_frames = 1,                                                                \
                .duration = 3600,                                                                   \
            },                                                                                      \
        .manifest_info =                                                                            \
            {.name = the_name,                                                                      \
             .max_butthurt = most_butthurt,                                                         \
             .min_level = first_level,                                                              \
             .max_level = last_level,                                                               \
             .weight = the_weight},                                                                 \
    }

const StorageAnimation dolphin_internal[] = {
    INSIDE("L1_AnimationError_128x64", 128, 64, 14, 1, 30, 1),
    INSIDE("L1_BadBattery_128x47", 128, 47, 14, 1, 30, 3),
    INSIDE("L1_NoSd_128x49", 128, 49, 14, 1, 30, 6),
};

const StorageAnimation dolphin_blocking[] = {
    INSIDE("L0_NoDb_128x51", 128, 51, 0, 0, 0, 0),
    INSIDE("L0_SdBad_128x51", 128, 51, 0, 0, 0, 0),
    INSIDE("L0_SdOk_128x51", 128, 51, 0, 0, 0, 0),
    INSIDE("L0_Url_128x51", 128, 51, 0, 0, 0, 0),
    INSIDE("L0_NewMail_128x51", 128, 51, 0, 0, 0, 0),
};

static const Icon still = {.width = 1, .height = 1, .frame_count = 1, .frames = blank_frames};
static const Icon moving = {.width = 1, .height = 1, .frame_count = 2, .frame_rate = 1, .frames = blank_frames};

const Icon A_Levelup_128x64 = {.width = 128, .height = 64, .frame_count = 1, .frames = blank_frames};

const IconPath ICON_PATHS[] = {{&still, "still"}, {&moving, "moving"}};

// ---------------------------------------------------------------------------------------------------------------------
// The requests

static bool next_is(Words* words, const char* name) {
    char* rest = words->rest;
    while(*rest == ' ') rest++;
    size_t size = strlen(name);
    if(strncmp(rest, name, size) != 0 || rest[size] != ' ') return false;
    words->rest = rest + size;
    return true;
}

static void next_files(Words* words) {
    while(next_is(words, "file")) {
        char* path = strdup(next_name(words));
        Word file = next_word(words);
        card_put(path, file.bytes, file.size);
    }
}

static void put_rows(size_t width, size_t height, const uint8_t* picture) {
    static CompressIcon* decoder;
    if(!decoder) decoder = compress_icon_alloc(ICON_DECOMPRESSOR_BUFFER_SIZE);
    uint8_t* rows;
    compress_icon_decode(decoder, picture, &rows);
    put_hex("rows", rows, (width + 7) / 8 * height);
}

// The rows are what the display would show. When the picture is packed, `size` says how much of them is in the file.
static void answer_picture(Words* words) {
    size_t width = next_number_between(words, 1, 128);
    size_t height = next_number_between(words, 1, 64);
    Word file = next_word(words);
    // Past its end there are zeros, and not what the computer has there.
    uint8_t* picture = calloc(1, file.size + UINT16_MAX);
    memcpy(picture, file.bytes, file.size);

    size_t size = file.size ? file.size - 1 : 0;
    if(picture[0] && file.size < 4) {
        size = 0;
    } else if(picture[0]) {
        // Only what is in the file, whatever its header says.
        uint8_t* packed = calloc(1, file.size);
        memcpy(packed, picture, file.size);
        size_t length = MIN((size_t)(packed[2] | packed[3] << 8), file.size - 4);
        packed[2] = length;
        packed[3] = length >> 8;
        static uint8_t room[1 << 20];
        Compress* compress = compress_alloc(CompressTypeHeatshrink, &compress_config_heatshrink_default);
        if(!compress_decode(compress, packed, file.size, room, sizeof(room), &size)) refuse("it does not fit");
    }
    put_number("size", size);
    put_rows(width, height, picture);
}

static void answer_squeeze(Words* words) {
    Word plain = next_word(words);
    size_t room = plain.size * 2 + 16;
    uint8_t* file = calloc(1, room);
    size_t size;
    Compress* compress = compress_alloc(CompressTypeHeatshrink, &compress_config_heatshrink_default);
    if(!compress_encode(compress, (uint8_t*)plain.bytes, plain.size, file, room, &size)) refuse("it does not fit");
    put_hex("file", file, size);
}

static void answer_slides(Words* words) {
    Word file = next_word(words);
    card_put("/ext/slides", file.bytes, file.size);
    Slideshow* slides = slideshow_alloc();
    bool is_loaded = slideshow_load(slides, "/ext/slides");
    put_bool("loaded", is_loaded);
    if(!is_loaded) return;
    put_number("width", slides->icon.width);
    put_number("height", slides->icon.height);
    open_list("pictures");
    for(size_t i = 0; i < slides->icon.frame_count; i++) {
        open_object(NULL);
        put_rows(slides->icon.width, slides->icon.height, slides->icon.frames[i]);
        close_object();
    }
    close_list();
}

static void load_pack(void) {
    strcpy(momentum_settings.asset_pack, PACK);
    asset_packs_init();
}

static void put_icon(const char* key, const Icon* icon) {
    for
        M_EACH(swap, asset_packs->icons, IconSwapList_t) {
            if(swap->original != icon) continue;
            open_object(key);
            put_number("width", swap->replaced->width);
            put_number("height", swap->replaced->height);
            put_number("rate", swap->replaced->frame_rate);
            put_number("pictures", swap->replaced->frame_count);
            close_object();
        }
}

static void answer_icons(Words* words) {
    next_files(words);
    load_pack();
    if(!asset_packs) return;
    put_icon("still", &still);
    put_icon("moving", &moving);
}

static uint8_t display(u8x8_t* u8x8, uint8_t message, uint8_t number, void* pointer) {
    static const u8x8_display_info_t info = {
        .tile_width = 16,
        .tile_height = 8,
        .pixel_width = 128,
        .pixel_height = 64,
    };
    UNUSED(number);
    UNUSED(pointer);
    if(message == U8X8_MSG_DISPLAY_SETUP_MEMORY) u8x8_d_helper_display_setup_memory(u8x8, &info);
    return 1;
}

// Writes the text from the dot 20 of a line that stands on row 40, as the canvas does it.
static void answer_letters(Words* words) {
    static const char* const names[FontTotalNumber] = {
        [FontPrimary] = "Primary",
        [FontSecondary] = "Secondary",
        [FontKeyboard] = "Keyboard",
        [FontBigNumbers] = "BigNumbers",
        [FontBatteryPercent] = "BatteryPercent",
    };
    const char* name = next_name(words);
    Font place = 0;
    while(place < FontTotalNumber && strcmp(names[place], name) != 0) {
        place++;
    }
    if(place == FontTotalNumber) refuse("there are no letters called %s", name);
    Word file = next_word(words);
    const char* text = next_name(words);
    card_put(FOLDER "/Icons/none", "", 0);
    char path[64];
    snprintf(path, sizeof(path), FOLDER "/Fonts/%s.u8f", name);
    card_put(strdup(path), file.bytes, file.size);
    load_pack();
    const uint8_t* font = asset_packs->fonts[place];
    put_bool("loaded", font);
    if(!font) return;
    const CanvasFontParameters* parameters = asset_packs->font_params[place];
    put_number("line", parameters->leading_default);
    put_number("above", parameters->height);
    put_number("below", parameters->descender);

    static u8g2_t screen;
    static uint8_t tiles[ROWS_CAPACITY];
    u8g2_SetupDisplay(&screen, display, u8x8_dummy_cb, u8x8_dummy_cb, u8x8_dummy_cb);
    u8g2_SetupBuffer(&screen, tiles, 8, u8g2_ll_hvline_vertical_top_lsb, U8G2_R0);
    u8g2_SetFontMode(&screen, 1);
    u8g2_SetFont(&screen, font);
    put_number("width", (int16_t)u8g2_GetUTF8Width(&screen, text));
    u8g2_DrawUTF8(&screen, 20, 40, text);

    uint8_t rows[ROWS_CAPACITY] = {0};
    for(size_t y = 0; y < 64; y++) {
        for(size_t x = 0; x < 128; x++) {
            if(tiles[y / 8 * 128 + x] >> (y % 8) & 1) rows[y * 16 + x / 8] |= 1 << (x % 8);
        }
    }
    put_hex("rows", rows, sizeof(rows));
}

// On the chip of the Flipper a division by zero gives zero, because nothing in the firmware asks for a fault. So what is
// left of it is the whole number, and Momentum goes on: the program of the release has a plain `udiv` and `mls` there. This
// does the same for that one division, which has its divisor in a register.
static void divide_as_the_chip(int signal, siginfo_t* info, void* context) {
    UNUSED(info);
    greg_t* registers = ((ucontext_t*)context)->uc_mcontext.gregs;
    const uint8_t* instruction = (const uint8_t*)registers[REG_EIP];
    bool is_division = instruction[0] == 0xF7 && instruction[1] >> 3 == 0x1E;
    if(signal != SIGFPE || !is_division) abort();
    registers[REG_EDX] = registers[REG_EAX];
    registers[REG_EAX] = 0;
    registers[REG_EIP] += 2;
}

static AnimationManager* manager;

static void new_idle(void* context) {
    UNUSED(context);
    animation_manager_new_idle_process(manager);
}

static void interact(void* context) {
    UNUSED(context);
    animation_manager_interact_process(manager);
}

static void press(InputKey key) {
    view_input(home, &(InputEvent){.key = key, .type = InputTypePress});
    view_input(home, &(InputEvent){.key = key, .type = InputTypeShort});
}

static bool set(const char* name, Words* words) {
    if(strcmp(name, "pack") == 0) {
        strlcpy(momentum_settings.asset_pack, next_name(words), ASSET_PACKS_NAME_LEN);
    } else if(strcmp(name, "speed") == 0) {
        momentum_settings.anim_speed = next_number(words);
    } else if(strcmp(name, "stay") == 0) {
        momentum_settings.cycle_anims = next_number(words);
    } else if(strcmp(name, "all") == 0) {
        momentum_settings.unlock_anims = next_number_between(words, 0, 1);
    } else if(strcmp(name, "butthurt") == 0) {
        stats.butthurt = next_number(words);
    } else if(strcmp(name, "level") == 0) {
        stats.level = next_number_between(words, 0, 255);
    } else if(strcmp(name, "letter") == 0) {
        stats.level_up_is_pending = next_number_between(words, 0, 1);
    } else if(strcmp(name, "tired") == 0) {
        is_battery_tired = next_number_between(words, 0, 1);
    } else if(strcmp(name, "chance") == 0) {
        chance = next_number(words);
        is_chance_set = true;
    } else if(strcmp(name, "card") == 0) {
        const char* state = next_name(words);
        card_state = strcmp(state, "fine") == 0    ? FSE_OK :
                     strcmp(state, "missing") == 0 ? FSE_NOT_READY :
                     strcmp(state, "broken") == 0  ? FSE_INTERNAL :
                                                     FSE_INVALID_PARAMETER;
        if(card_state == FSE_INVALID_PARAMETER) refuse("there is no card that is %s", state);
    } else {
        return false;
    }
    return true;
}

// Files first, then what is so when the home screen starts, then `start`, and then what happens.
static void answer_home(Words* words) {
    next_files(words);
    const char* name;
    while(strcmp(name = next_name(words), "start") != 0) {
        if(!set(name, words)) refuse("there is no setting %s", name);
    }
    sigaction(SIGFPE, &(struct sigaction){.sa_sigaction = divide_as_the_chip, .sa_flags = SA_SIGINFO}, NULL);
    manager = animation_manager_alloc();
    animation_manager_set_new_idle_callback(manager, new_idle);
    animation_manager_set_interact_callback(manager, interact);

    open_list("shown");
    look();
    while(more_words(words)) {
        name = next_name(words);
        if(set(name, words)) continue;
        if(strcmp(name, "wait") == 0) {
            uint32_t until = now + next_number(words);
            while(next_timer(until)) {
                look();
            }
            now = until;
        } else if(strcmp(name, "key") == 0) {
            press(InputKeyUp);
        } else if(strcmp(name, "right") == 0) {
            press(InputKeyRight);
        } else if(strcmp(name, "check") == 0) {
            animation_manager_check_blocking_process(manager);
        } else if(strcmp(name, "next") == 0) {
            animation_manager_new_idle_process(manager);
        } else if(strcmp(name, "leave") == 0) {
            animation_manager_unload_and_stall_animation(manager);
        } else if(strcmp(name, "return") == 0) {
            animation_manager_load_and_continue_animation(manager);
        } else {
            refuse("nothing called %s happens", name);
        }
        look();
    }
    close_list();
}

void answer_packs(Words* words) {
    static const struct {
        const char* name;
        void (*answer)(Words* words);
    } requests[] = {
        {"picture", answer_picture},
        {"squeeze", answer_squeeze},
        {"slides", answer_slides},
        {"icons", answer_icons},
        {"letters", answer_letters},
        {"home", answer_home},
    };
    const char* name = next_name(words);
    for(size_t i = 0; i < COUNT_OF(requests); i++) {
        if(strcmp(requests[i].name, name) == 0) {
            requests[i].answer(words);
            return;
        }
    }
    refuse("packs has no %s", name);
}
