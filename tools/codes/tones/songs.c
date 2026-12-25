// SPDX-License-Identifier: GPL-3.0-only

// Reads a song with the parser of Momentum's music player and prints each note: its semitone, where 48 is the C in the
// middle and 255 a rest, its part of a whole note, its dots, and how many milliseconds it takes.
// With one word it is an RTTTL. With four they are the notes, the tempo, the length and the octave of an FMF.

#include <ctype.h>
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define furi_assert(what)
#define FURI_LOG_E(...)
#define FURI_LOG_D(...)
#define SEMITONE_PAUSE 0xFF
#define NOTE_C4 261.63f
#define NOTE_C4_SEMITONE (4.0f * 12.0f)
#define TWO_POW_TWELTH_ROOT 1.059463094359f
#define furi_kernel_get_tick_frequency() 1000

typedef struct {
    uint8_t semitone;
    uint8_t duration;
    uint8_t dots;
} NoteBlock;

typedef struct {
    NoteBlock all[256];
    int count;
} Notes;

typedef struct {
    uint32_t bpm;
    uint32_t duration;
    uint32_t octave;
    Notes notes;
} MusicWorker;

#define NoteBlockArray_push_back(notes, note) ((notes).all[(notes).count++] = (note))

#include "parser.c"

static float length(MusicWorker* instance, NoteBlock* note_block) {
#include "length.c"
    return duration;
}

int main(int count, char** words) {
    MusicWorker song = {0};
    bool is_read;
    if(count > 2) {
        song.bpm = atoi(words[2]);
        song.duration = atoi(words[3]);
        song.octave = atoi(words[4]);
        is_read = music_worker_parse_notes(&song, words[1]);
    } else {
        is_read = music_worker_load_rtttl_from_string(&song, words[1]);
    }
    if(!is_read) {
        puts("result: no");
        return 0;
    }
    for(int at = 0; at < song.notes.count; at++) {
        NoteBlock* note = &song.notes.all[at];
        printf("note: %d %d %d %.3f\n", note->semitone, note->duration, note->dots, length(&song, note));
    }
}
