// SPDX-License-Identifier: GPL-3.0-only
#include "oracle.h"

#include <applications/main/subghz/helpers/subghz_gps.h>
#include <math.h>
#include <string.h>

#include "../shim/header.h"
#include "../shim/worker.h"

// WorkerEvtStop in subghz_gps.c, which keeps its events to itself.
#define END_OF_THE_WORKER (1 << 0)

const FlipperAppPluginDescriptor* subghz_gps_plugin_ep(void);

static SubGhzGPS* start(void) {
    void (*init)(SubGhzGPS * gps, uint32_t baudrate) = subghz_gps_plugin_ep()->entry_point;
    SubGhzGPS* gps = calloc(1, sizeof(SubGhzGPS));
    init(gps, 9600);
    return gps;
}

// What is known after all these bytes. A coordinate that is not known is left out.
static void hear(Words* words) {
    Word bytes = next_word(words);
    open_list("did");
    SubGhzGPS* gps = start();
    close_list();
    for(size_t i = 0; i < bytes.size; i++) {
        worker_plan(i, header_hear, NULL, (uint8_t)bytes.bytes[i]);
    }
    worker_run(END_OF_THE_WORKER);
    if(!isnan(gps->latitude)) put_double("latitude", gps->latitude);
    if(!isnan(gps->longitude)) put_double("longitude", gps->longitude);
    put_number("satellites", gps->satellites);
    put_number("hour", gps->fix_hour);
    put_number("minute", gps->fix_minute);
    put_number("second", gps->fix_second);
}

static float next_degrees(Words* words) {
    return strtof(next_name(words), NULL);
}

static void way(Words* words) {
    open_list("did");
    SubGhzGPS* gps = start();
    close_list();
    float latitude = next_degrees(words);
    float longitude = next_degrees(words);
    gps->latitude = next_degrees(words);
    gps->longitude = next_degrees(words);
    gps->satellites = 1;
    FuriString* text = furi_string_alloc();
    gps->cat_realtime(gps, text, latitude, longitude);
    put_text("text", furi_string_get_cstr(text));
}

void answer_gps(Words* words) {
    const char* question = next_name(words);
    if(strcmp(question, "hear") == 0) {
        hear(words);
    } else if(strcmp(question, "way") == 0) {
        way(words);
    } else {
        refuse("gps cannot %s", question);
    }
}
