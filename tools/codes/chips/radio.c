// SPDX-License-Identifier: GPL-3.0-only

// The driver of Momentum's FM Radio.
//
// tune: the five bytes that are written last, for a frequency in tenths of a MHz, and the same for a search up and down
//       from there
// answer: five bytes that are read, and what it makes of them. For stereo it takes bit 3 of the third byte, where the
//         datasheet has bit 7, so that is not here.
#include "firmware.h"

#include "TEA5767.h"

#include "TEA5767.c"

static uint8_t written[5];
static uint8_t answer[5];

bool bus_tx(uint8_t address, const uint8_t* data, size_t length) {
    if(length) memcpy(written, data, length);
    return true;
}

bool bus_rx(uint8_t address, uint8_t* data, size_t length) {
    memcpy(data, answer, length);
    return true;
}

int main(void) {
    static const int stations[] = {875, 881, 899, 950, 991, 1000, 1035, 1067, 1080};
    for(size_t at = 0; at < COUNT_OF(stations); at++) {
        tea5767_SetFreqMHz(stations[at] / 10.0f);
        printf("\n[tune %d]\n", stations[at]);
        hex("bytes", written, 5);
        // What the radio says when it is there.
        memcpy(answer, written, 2);
        tea5767_seekUp();
        hex("search up", written, 5);
        tea5767_seekDown();
        hex("search down", written, 5);
    }
    static const uint8_t answers[][5] = {
        {0xAF, 0xCA, 0xB7, 0xF0, 0},
        {0xAF, 0xCB, 0x37, 0x80, 0},
        {0xA9, 0xD4, 0x36, 0x40, 0},
        {0xB3, 0x9B, 0xB8, 0x00, 0},
        {0xAB, 0x00, 0xB7, 0xB0, 0},
    };
    for(size_t at = 0; at < COUNT_OF(answers); at++) {
        memcpy(answer, answers[at], 5);
        uint8_t buffer[5];
        struct RADIO_INFO info;
        tea5767_get_radio_info(buffer, &info);
        printf("\n[answer %zu]\n", at);
        hex("bytes", answer, 5);
        printf("mhz: %.2f\nlevel: %d\nquality: %s\n", (double)info.frequency, info.signalLevel, info.signalQuality);
    }
}
