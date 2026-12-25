// SPDX-License-Identifier: GPL-3.0-only

// The Nunchuk and the Classic Controller of Momentum's Wii EC Analyser.
//
// Each case is one controller: what it says about its ends, and then its data, one line for each time, with
//   what is read from it: the analog values, and the buttons as 0 and 1 in the order of the source;
//   where the app draws them: from -4 to 4 for a stick, from 0 to 4 for a trigger and from 0 to 14 for an axis.
// What it does to the ends is the word of the line: `factory` when it starts, `learn` while the person moves everything
// to its ends, and `center`. The last lines are the ends that it has at last: the lowest that was seen, the low one, the
// middle, the high one and the highest that was seen.
#include "firmware.h"

typedef struct Canvas Canvas;
typedef struct FuriMessageQueue FuriMessageQueue;
typedef struct {
    int w, h;
} image_t;
typedef enum ecCalib {
    CAL_FACTORY = 0x01,
    CAL_TRACK = 0x02,
    CAL_RESET = 0x04,
    CAL_RANGE = 0x08,
    CAL_CENTRE = 0x10,
    CAL_NOTJOY = 0x20
} ecCalib_t;
#include "wii_ec_nunchuck.h"

#include "wii_ec_classic.h"
#include "wii_ec_macros.h"
struct wiiEC {
    uint8_t calF[16];
    uint8_t joy[6];
    union {
        ecDecNunchuck_t nunchuck;
        ecDecClassic_t classic;
    } dec[2];
    int decN;
    union {
        ecCalNunchuck_t nunchuck[5];
        ecCalClassic_t classic[5];
    } calS;
};
struct state {
    int flash, hold;
    ecCalib_t calib;
    bool pause, apause;
    wiiEC_t ec;
};

#define DEBUG(...)
#define ColorBlack 0
#define SHOW_SET_BLK 0
#define SHOW_ALL 0
#define canvas_set_color(...)
#define canvas_draw_dot(...)
#include "images.c"

static int sticks[4], sides, triggers[2], axes[3];
// Where it draws the newest value.
static int newest;
static void canvas_draw_box(Canvas* canvas, int x, int y, int w, int h) {
    if(w == 3) sticks[sides++] = x, sticks[sides++] = y;
}
static void canvas_draw_line(Canvas* canvas, int x1, int y1, int x2, int y2) {
    if(x1 == newest && x2 == newest) axes[y2 / 19] = y2 % 19;
}
static void show(Canvas* canvas, int x, int y, const image_t* image, int mode) {
    const image_t* left[] = {NULL, &img_cc_trg_L1, &img_cc_trg_L2, &img_cc_trg_L3, &img_cc_trg_L4};
    const image_t* right[] = {NULL, &img_cc_trg_R1, &img_cc_trg_R2, &img_cc_trg_R3, &img_cc_trg_R4};
    for(int at = 1; at < 5; at++) {
        if(image == left[at]) triggers[0] = at;
        if(image == right[at]) triggers[1] = at;
    }
}
#include "cut.c"

bool bus_tx(uint8_t address, const uint8_t* data, size_t length) {
    return false;
}
bool bus_rx(uint8_t address, uint8_t* data, size_t length) {
    return false;
}

static uint32_t seed;
static uint32_t any(void) {
    return seed = seed * 1103515245 + 12345, seed >> 16;
}

static const struct {
    const char* word;
    ecCalib_t what;
} lines[] = {
    {"factory", CAL_RESET | CAL_FACTORY | CAL_TRACK},
    {"data", CAL_TRACK},
    {"data", CAL_TRACK},
    {"data", CAL_TRACK},
    {"learn", CAL_TRACK | CAL_RANGE},
    {"learn", CAL_TRACK | CAL_RANGE},
    {"learn", CAL_TRACK | CAL_RANGE},
    {"center", CAL_TRACK | CAL_CENTRE},
    {"data", CAL_TRACK},
    {"data", CAL_TRACK},
    {"data", CAL_TRACK},
    {"data", CAL_TRACK},
};

#define ENDS(name, field) \
    printf(name ": %d %d %d %d %d\n", c[0].field, c[1].field, c[2].field, c[3].field, c[4].field)

static void nunchuk(int number) {
    static state_t state;
    seed = number;
    // The first one is like the ones that people wrote down, and the others are near it.
    uint8_t factory[16] = {0x7E, 0x7A, 0x7D, 0x2B, 0xB0, 0xAF, 0xB1, 0x16, 0xE4, 0x1E, 0x81, 0xDF, 0x23, 0x85, 0x9F, 0xF4};
    for(int at = 0; number && at < 14; at++) factory[at] += any() % 9;
    memcpy(state.ec.calF, factory, 16);
    printf("\n[nunchuk %d]\n", number);
    hex("ends", factory, 16);
    for(size_t at = 0; at < COUNT_OF(lines); at++) {
        for(int byte = 0; byte < 6; byte++) state.ec.joy[byte] = any();
        // Now and then near the middle.
        if(at % 3 == 0) state.ec.joy[0] = factory[10], state.ec.joy[2] = factory[0] + any() % 20;
        nunchuck_decode(&state.ec);
        nunchuck_calib(&state.ec, lines[at].what);
        const ecDecNunchuck_t* d = &state.ec.dec[state.ec.decN].nunchuck;
        const ecCalNunchuck_t* c = state.ec.calS.nunchuck;
        sides = 0;
        showJoy(NULL, 101, 101, c[1].joyX, c[2].joyX, c[3].joyX, c[1].joyY, c[2].joyY, c[3].joyY, d->joyX, d->joyY, 8);
        // It draws a line from the time before to this one, so it needs two of them.
        static int drawn;
        for(int time = 0; time < 2; time++) {
            newest = 10 + drawn++ % aw;
            nunchuck_showAcc(NULL, &state);
        }
        printf("%s: ", lines[at].word);
        for(int byte = 0; byte < 6; byte++) printf("%02x", state.ec.joy[byte]);
        printf(" read %d %d %d %d %d", d->joyX, d->joyY, d->accX, d->accY, d->accZ);
        printf(" %d%d", d->btnC, d->btnZ);
        printf(" drawn %d %d %d %d %d\n", sticks[0] - 100, 100 - sticks[1], axes[0], axes[1], axes[2]);
    }
    const ecCalNunchuck_t* c = state.ec.calS.nunchuck;
    ENDS("stick x", joyX);
    ENDS("stick y", joyY);
    ENDS("axis x", accX);
    ENDS("axis y", accY);
    ENDS("axis z", accZ);
}

static void classic(int number) {
    static state_t state;
    memset(&state, 0, sizeof(state));
    seed = 100 + number;
    uint8_t factory[16] = {0xE4, 0x1C, 0x80, 0xE0, 0x18, 0x7C, 0xE8, 0x20, 0x84, 0xDC, 0x18, 0x7F, 0x20, 0x20, 0x95, 0xEA};
    for(int at = 0; number && at < 12; at++) factory[at] += any() % 9;
    memcpy(state.ec.calF, factory, 16);
    printf("\n[classic %d]\n", number);
    hex("ends", factory, 16);
    for(size_t at = 0; at < COUNT_OF(lines); at++) {
        for(int byte = 0; byte < 6; byte++) state.ec.joy[byte] = any();
        classic_decode(&state.ec);
        classic_calib(&state.ec, lines[at].what);
        const ecDecClassic_t* d = &state.ec.dec[state.ec.decN].classic;
        sides = triggers[0] = triggers[1] = 0;
        classic_show_(NULL, &state);
        printf("%s: ", lines[at].word);
        for(int byte = 0; byte < 6; byte++) printf("%02x", state.ec.joy[byte]);
        printf(" read %d %d %d %d %d %d ", d->trgZL, d->trgZR, d->joyLX, d->joyLY, d->joyRX, d->joyRY);
        printf("%d%d%d%d%d%d%d%d", d->btnZL, d->btnZR, d->btnL, d->btnR, d->padU, d->padD, d->padL, d->padR);
        printf("%d%d%d%d%d%d%d", d->btnM, d->btnH, d->btnP, d->btnX, d->btnY, d->btnA, d->btnB);
        printf(" drawn %d %d %d %d", triggers[0], triggers[1], sticks[0] - 47, 41 - sticks[1]);
        printf(" %d %d\n", sticks[2] - 77, 41 - sticks[3]);
    }
    const ecCalClassic_t* c = state.ec.calS.classic;
    ENDS("trigger l", trgZL);
    ENDS("trigger r", trgZR);
    ENDS("left x", joyLX);
    ENDS("left y", joyLY);
    ENDS("right x", joyRX);
    ENDS("right y", joyRY);
}

int main(void) {
    for(int number = 0; number < 8; number++) nunchuk(number);
    for(int number = 0; number < 8; number++) classic(number);
}
