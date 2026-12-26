// SPDX-License-Identifier: GPL-3.0-only

// Makes up a song, saves it with Momentum's Flizzer Tracker, opens that file with it, and plays it. The answer is:
//
//     file     the file, in hex
//     again    the same after it was opened and saved once more, only when it is another one
//     samples  the first 64 samples that are not silence, each as the number from 0 to 1023 that the app gives to the
//              timer of the speaker, in hex
//     sound    all samples of each 20 ticks as one number, FNV-1a, and then the position and the row that are next
//
//     flizzer SEED EFFECT TICKS          EFFECT is a number for one effect in every row, or -1 for any of them
//
// In the app two interrupts share the work: one for each tick, and one that fills half a buffer. Here a tick comes
// exactly when it is due, before the sample: each time that the rate, added up, gets to 44,100.

#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// What the engine wants from the firmware. The timers and the DMA are the part that is done here.
#define UNUSED(x) (void)(x)
#define furi_hal_interrupt_set_isr(...)
#define furi_hal_interrupt_set_isr_ex(...)
#define furi_hal_speaker_is_mine() false
#define furi_hal_speaker_release()
#define furi_hal_gpio_init(...)
#define sound_engine_init_hardware(...)
#define sound_engine_stop()
#define sound_engine_deinit_timer()
#define tracker_engine_init_hardware(rate)
#define tracker_engine_stop()

static uint8_t rate_now;
static void tracker_engine_set_rate(uint8_t rate) {
    rate_now = rate;
}

// A file is a piece of memory.
typedef struct {
    uint8_t bytes[1 << 18];
    size_t size, at;
} Stream;

static size_t stream_read(Stream* stream, uint8_t* into, size_t count) {
    size_t left = stream->size - stream->at;
    count = count < left ? count : left;
    memcpy(into, stream->bytes + stream->at, count);
    stream->at += count;
    return count;
}

static size_t stream_write(Stream* stream, const uint8_t* from, size_t count) {
    memcpy(stream->bytes + stream->size, from, count);
    stream->size += count;
    return count;
}

typedef void Storage, FuriString;
#define storage_simply_remove(storage, name) true
#define file_stream_open(stream, name, access, mode) ((stream)->size = (stream)->at = 0, true)
#define file_stream_close(stream)
#define furi_string_get_cstr(name) ""
#define furi_string_free(name)
enum { FSAM_WRITE, FSOM_OPEN_ALWAYS };

// flizzer_source.c is the source of the app, put together by record.py, which stops before this type is used.
#include "flizzer_source.c"

typedef struct {
    Storage* storage;
    Stream* stream;
    TrackerSong song;
    bool is_saving;
} FlizzerTrackerApp;

#include "flizzer_save.c"

static uint32_t chance;
static uint32_t below(uint32_t count) {
    chance ^= chance << 13;
    chance ^= chance >> 17;
    chance ^= chance << 5;
    return (chance >> 4) % count;
}

// A value for an effect. Ring modulation and hard sync with a channel that there is not is for whatever memory has.
static uint16_t command_of(int effect) {
    uint8_t value = below(3) ? below(256) : below(16);
    if(effect == 0x1b || effect == 0x1c) value = below(5) ? below(4) : 0xff;
    if(effect == 0x0f) value = 1 + below(9);
    if(effect == 0x1a) value = 25 + below(230);
    return effect << 8 | value;
}

static uint16_t program_step(void) {
    switch(below(8)) {
    case 0:
        return TE_PROGRAM_LOOP_BEGIN | below(2) << 15;
    case 1:
        return TE_PROGRAM_LOOP_END | (1 + below(4)) | below(2) << 15;
    case 2:
        return below(4) ? TE_PROGRAM_NOP : TE_PROGRAM_END;
    case 3:
        return TE_PROGRAM_JUMP | below(INST_PROG_LEN);
    default:
        return command_of(below(36)) | (below(3) == 0) << 15;
    }
}

static void make_instrument(Instrument* inst, int number) {
    set_default_instrument(inst);
    snprintf(inst->name, sizeof(inst->name), "INSTRUMENT %d", number);
    if(number == 0) return;
    static const uint8_t waves[] = {1, 2, 4, 8, 16, 32};
    inst->waveform = waves[below(6)] | (below(3) ? 0 : waves[below(6)]);
    inst->flags = below(64);
    inst->sound_engine_flags = below(32) & ~SE_ENABLE_GATE;
    inst->base_note = MIDDLE_C - 12 + below(25);
    inst->finetune = below(256);
    inst->slide_speed = below(3) ? 0 : below(256);
    inst->adsr = (InstrumentAdsr){below(20), below(60), below(256), below(60), 40 + below(100)};
    inst->pw = below(256);
    inst->ring_mod = below(5) ? below(4) : 0xff;
    inst->hard_sync = below(5) ? below(4) : 0xff;
    inst->vibrato_speed = below(256);
    inst->vibrato_depth = below(256);
    inst->vibrato_delay = below(20);
    inst->pwm_speed = below(256);
    inst->pwm_depth = below(256);
    inst->pwm_delay = below(20);
    inst->filter_cutoff = below(256);
    inst->filter_resonance = below(200);
    inst->filter_type = below(8);
    inst->program_period = below(5);
    if(below(3)) {
        for(int i = 0; i < INST_PROG_LEN; i++) {
            if(below(4) == 0) inst->program[i] = program_step();
        }
    }
}

static void make_step(TrackerSongPatternStep* step, int instruments, int effect) {
    if(below(3) == 0) {
        uint32_t kind = below(12);
        set_note(step, kind == 0 ? MUS_NOTE_CUT : kind == 1 ? MUS_NOTE_RELEASE : 24 + below(72));
        if(below(6)) set_instrument(step, below(instruments));
    }
    if(below(5) == 0) set_volume(step, below(32));
    if(effect >= 0) {
        if(below(2)) set_command(step, command_of(effect));
    } else if(below(3) == 0) {
        set_command(step, command_of(below(36)));
    }
}

static FlizzerTrackerApp app;
static Stream first, second;
static SoundEngine sound;
static TrackerEngine tracker;

static void print_file(const char* name, Stream* file) {
    printf("%s: ", name);
    for(size_t at = 0; at < file->size; at++) printf("%02x", file->bytes[at]);
    printf("\n");
}

int main(int count, char** words) {
    if(count != 4) return 1;
    chance = 0x9e3779b9u ^ (uint32_t)atoi(words[1]) * 2654435761u;
    int effect = atoi(words[2]), ticks = atoi(words[3]);
    TrackerSong* song = &app.song;
    snprintf(song->song_name, sizeof(song->song_name), "SONG %s", words[1]);
    song->speed = 1 + below(7);
    song->rate = 40 + below(60);
    song->pattern_length = 8 + below(17);
    song->num_sequence_steps = 1 + below(4);
    if(below(2)) {
        song->loop_end = below(song->num_sequence_steps);
        song->loop_start = below(song->loop_end + 1);
    }
    song->num_patterns = 5 + below(3);
    song->num_instruments = 1 + below(5);
    for(int i = 0; i < song->num_sequence_steps; i++) {
        for(int j = 0; j < SONG_MAX_CHANNELS; j++) {
            song->sequence.sequence_step[i].pattern_indices[j] = below(song->num_patterns);
        }
    }
    for(int i = 0; i < song->num_patterns; i++) {
        song->pattern[i].step = calloc(song->pattern_length, sizeof(TrackerSongPatternStep));
        set_empty_pattern(&song->pattern[i], song->pattern_length);
        for(int j = 0; i > 0 && j < song->pattern_length; j++) {
            make_step(&song->pattern[i].step[j], song->num_instruments, effect);
        }
    }
    for(int i = 0; i < song->num_instruments; i++) {
        song->instrument[i] = malloc(sizeof(Instrument));
        make_instrument(song->instrument[i], i);
    }

    app.stream = &first;
    save_song(&app, NULL);
    print_file("file", &first);
    load_song(song, &first);
    app.stream = &second;
    save_song(&app, NULL);
    if(second.size != first.size || memcmp(first.bytes, second.bytes, first.size)) print_file("again", &second);

    sound_engine_init(&sound, 44100, false, 1024);
    tracker_engine_init(&tracker, song->rate, &sound);
    // As in play_song of util.c, but for the noise: there it begins with 0, and then it stays silent for good in an
    // instrument that does not begin its wave anew.
    tracker.master_volume = 0x80;
    tracker.playing = true;
    tracker_engine_set_song(&tracker, song);
    rate_now = song->rate;

    uint32_t due = 44100, hash = 2166136261u;
    int heard = 0, ticked = 0;
    static char line[1 << 16];
    printf("samples:");
    while(true) {
        if(due >= 44100) {
            due -= 44100;
            if(ticked && ticked % 20 == 0) {
                sprintf(
                    line + strlen(line),
                    " %08x:%d:%d",
                    hash,
                    tracker.sequence_position,
                    tracker.pattern_position);
                hash = 2166136261u;
            }
            if(ticked++ == ticks) break;
            tracker_engine_advance_tick(&tracker);
            if(!tracker.playing) break;
        }
        due += rate_now;
        uint16_t sample;
        sound_engine_fill_buffer(&sound, &sample, 1);
        if((heard || sample != 512) && heard < 64) {
            printf(" %x", sample);
            heard++;
        }
        hash = (hash ^ (sample & 0xff)) * 16777619u;
        hash = (hash ^ (sample >> 8)) * 16777619u;
    }
    printf("\nsound:%s\n", line);
}
