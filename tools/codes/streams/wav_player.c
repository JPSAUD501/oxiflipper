// SPDX-License-Identifier: GPL-3.0-only

// Runs the part of Momentum's WAV Player that turns the bytes of a file into what its speaker gets. record.py puts
// `fill_data` of its source in FILL_DATA. Each line of the input is the channels, the bits, how often Down was pressed,
// and the bytes in hex. The answer is what the speaker got, in hex.

#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#define SAMPLES 64

typedef struct {
    const uint8_t* bytes;
    size_t length;
} Stream;

typedef struct {
    int num_channels, bits_per_sample;
    float volume;
    Stream* stream;
    void* view;
    uint8_t* sample_buffer;
    uint8_t* tmp_buffer;
    size_t samples_count_half, samples_count;
} WavPlayerApp;

static size_t stream_read(Stream* stream, uint8_t* into, size_t size) {
    size_t count = size < stream->length ? size : stream->length;
    memcpy(into, stream->bytes, count);
    stream->bytes += count;
    stream->length -= count;
    return count;
}

static void wav_player_view_set_data(void* view, uint8_t* data, size_t count) {
    (void)view, (void)data, (void)count;
}

#include FILL_DATA

int main(void) {
    int channels, bits, downs;
    char text[4 * SAMPLES * 2 + 1];
    while(scanf("%d %d %d %512s", &channels, &bits, &downs, text) == 4) {
        uint8_t bytes[4 * SAMPLES], sample_buffer[2 * SAMPLES], tmp_buffer[2 * SAMPLES];
        size_t length = strlen(text) / 2;
        for(size_t at = 0; at < length; at++) {
            sscanf(text + 2 * at, "%2hhx", &bytes[at]);
        }
        Stream stream = {bytes, length};
        WavPlayerApp app = {channels, bits, 10.0f, &stream, NULL, sample_buffer, tmp_buffer, SAMPLES, 2 * SAMPLES};
        for(int press = 0; press < downs; press++) {
            if(app.volume > 0.01) app.volume -= 0.4;
        }
        fill_data(&app, 0);
        for(size_t at = 0; at < SAMPLES; at++) {
            printf("%02X", sample_buffer[at]);
        }
        printf("\n");
    }
    return 0;
}
