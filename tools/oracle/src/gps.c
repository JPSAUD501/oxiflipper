// SPDX-License-Identifier: GPL-3.0-only
#include "oracle.h"

#include <applications/main/subghz/helpers/minmea.h>
#include <applications/main/subghz/helpers/subghz_gps.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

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

// In millionths, and left out when it is not known.
static void put_float(const char* key, struct minmea_float number) {
    if(number.scale) put_number(key, (int64_t)number.value * 1000000 / number.scale);
}

static void put_time(struct minmea_time time) {
    if(time.hours < 0) return;
    char text[24];
    snprintf(text, sizeof(text), "%02d:%02d:%02d", time.hours, time.minutes, time.seconds);
    put_text("time", text);
}

static void put_letter(const char* key, char letter) {
    if(letter) put_text(key, (char[]){letter, 0});
}

static void put_moment(struct minmea_date date, struct minmea_time time) {
    struct timespec moment;
    setenv("TZ", "UTC0", 1);
    if(minmea_gettime(&moment, &date, &time) == 0) put_number("seconds", moment.tv_sec);
}

// What the parser of each kind of line says, which the app only asks about three of them.
static void line(Words* words) {
    const char* text = next_word(words).bytes;
    put_number("checksum", minmea_checksum(text));
    char talker[3];
    if(minmea_talker_id(talker, text)) put_text("talker", talker);
    union {
        struct minmea_sentence_vtg vtg;
        struct minmea_sentence_gsa gsa;
        struct minmea_sentence_gsv gsv;
        struct minmea_sentence_gst gst;
        struct minmea_sentence_gbs gbs;
        struct minmea_sentence_zda zda;
        struct minmea_sentence_rmc rmc;
    } of;
    char key[16];
    switch(minmea_sentence_id(text, false)) {
    case MINMEA_SENTENCE_VTG:
        if(!minmea_parse_vtg(&of.vtg, text)) return;
        put_text("kind", "VTG");
        put_float("true", of.vtg.true_track_degrees);
        put_float("magnetic", of.vtg.magnetic_track_degrees);
        put_float("knots", of.vtg.speed_knots);
        put_float("kph", of.vtg.speed_kph);
        put_letter("mode", of.vtg.faa_mode);
        return;
    case MINMEA_SENTENCE_GSA:
        if(!minmea_parse_gsa(&of.gsa, text)) return;
        put_text("kind", "GSA");
        put_letter("mode", of.gsa.mode);
        put_number("fix", of.gsa.fix_type);
        for(size_t i = 0; i < 12; i++) {
            snprintf(key, sizeof(key), "satellite_%zu", i);
            put_number(key, of.gsa.sats[i]);
        }
        put_float("pdop", of.gsa.pdop);
        put_float("hdop", of.gsa.hdop);
        put_float("vdop", of.gsa.vdop);
        return;
    case MINMEA_SENTENCE_GSV:
        if(!minmea_parse_gsv(&of.gsv, text)) return;
        put_text("kind", "GSV");
        put_number("lines", of.gsv.total_msgs);
        put_number("line", of.gsv.msg_nr);
        put_number("in_view", of.gsv.total_sats);
        for(size_t i = 0; i < 4; i++) {
            char value[48];
            const struct minmea_sat_info* satellite = &of.gsv.sats[i];
            snprintf(key, sizeof(key), "satellite_%zu", i);
            snprintf(value, sizeof(value), "%d %d %d %d", satellite->nr, satellite->elevation, satellite->azimuth, satellite->snr);
            put_text(key, value);
        }
        return;
    case MINMEA_SENTENCE_GST:
        if(!minmea_parse_gst(&of.gst, text)) return;
        put_text("kind", "GST");
        put_time(of.gst.time);
        put_float("ranges", of.gst.rms_deviation);
        put_float("length", of.gst.semi_major_deviation);
        put_float("width", of.gst.semi_minor_deviation);
        put_float("direction", of.gst.semi_major_orientation);
        put_float("latitude", of.gst.latitude_error_deviation);
        put_float("longitude", of.gst.longitude_error_deviation);
        put_float("height", of.gst.altitude_error_deviation);
        return;
    case MINMEA_SENTENCE_GBS:
        if(!minmea_parse_gbs(&of.gbs, text)) return;
        put_text("kind", "GBS");
        put_time(of.gbs.time);
        put_float("latitude", of.gbs.err_latitude);
        put_float("longitude", of.gbs.err_longitude);
        put_float("height", of.gbs.err_altitude);
        put_number("satellite", of.gbs.svid);
        put_float("probability", of.gbs.prob);
        put_float("bias", of.gbs.bias);
        put_float("deviation", of.gbs.stddev);
        return;
    case MINMEA_SENTENCE_ZDA:
        if(!minmea_parse_zda(&of.zda, text)) return;
        put_text("kind", "ZDA");
        put_moment(of.zda.date, of.zda.time);
        put_number("hours", of.zda.hour_offset);
        put_number("minutes", of.zda.minute_offset);
        return;
    case MINMEA_SENTENCE_RMC:
        if(!minmea_parse_rmc(&of.rmc, text)) return;
        put_text("kind", "RMC");
        put_moment(of.rmc.date, of.rmc.time);
        return;
    default:
        return;
    }
}

void answer_gps(Words* words) {
    const char* question = next_name(words);
    if(strcmp(question, "hear") == 0) {
        hear(words);
    } else if(strcmp(question, "way") == 0) {
        way(words);
    } else if(strcmp(question, "line") == 0) {
        line(words);
    } else {
        refuse("gps cannot %s", question);
    }
}
