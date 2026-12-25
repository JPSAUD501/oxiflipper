// SPDX-License-Identifier: GPL-3.0-only
//
// Some chips on JTAG, one after the other. The one whose instructions have four bits is the chip of chip.h, and the
// others know only their identity and to let everything through.

#include "chip.h"

#define LONGEST 8

typedef enum {
    Reset, Rest, SelectData, CaptureData, ShiftData, Exit1Data, PauseData, Exit2Data, UpdateData,
    SelectWord, CaptureWord, ShiftWord, Exit1Word, PauseWord, Exit2Word, UpdateWord,
} TapState;

static const TapState next_state[][2] = {
    [Reset] = {Rest, Reset},
    [Rest] = {Rest, SelectData},
    [SelectData] = {CaptureData, SelectWord},
    [CaptureData] = {ShiftData, Exit1Data},
    [ShiftData] = {ShiftData, Exit1Data},
    [Exit1Data] = {PauseData, UpdateData},
    [PauseData] = {PauseData, Exit2Data},
    [Exit2Data] = {ShiftData, UpdateData},
    [UpdateData] = {Rest, SelectData},
    [SelectWord] = {CaptureWord, Reset},
    [CaptureWord] = {ShiftWord, Exit1Word},
    [ShiftWord] = {ShiftWord, Exit1Word},
    [Exit1Word] = {PauseWord, UpdateWord},
    [PauseWord] = {PauseWord, Exit2Word},
    [Exit2Word] = {ShiftWord, UpdateWord},
    [UpdateWord] = {Rest, SelectData},
};

static struct {
    int count; // The first one is next to TDO.
    int lengths[LONGEST];
    TapState state;
    uint32_t told[LONGEST];
    uint64_t shift[LONGEST];
    int answer; // What came of the last word.
    uint32_t word;
} chain;

static int chain_width(int place) {
    bool is_word = chain.state == ShiftWord;
    if(is_word) return chain.lengths[place];
    uint32_t told = chain.told[place];
    if(chain.lengths[place] == 4 && (told == 0x8 || told == 0xA || told == 0xB)) return 35;
    return told == 0xE ? 32 : 1;
}

static int chain_out(void) {
    if(!chain.count || (chain.state != ShiftData && chain.state != ShiftWord)) return 1;
    return chain.shift[0] & 1;
}

static void chain_edge(int tms, int tdi) {
    if(chain.state == ShiftData || chain.state == ShiftWord) {
        int in = tdi;
        for(int place = chain.count - 1; place >= 0; place--) {
            int width = chain_width(place), out = chain.shift[place] & 1;
            chain.shift[place] = chain.shift[place] >> 1 | (uint64_t)in << (width - 1);
            in = out;
        }
    }
    chain.state = next_state[chain.state][tms];
    for(int place = 0; place < chain.count; place++) {
        uint64_t* shift = &chain.shift[place];
        uint32_t told = chain.told[place];
        bool is_port = chain.lengths[place] == 4;
        bool is_word = is_port && (told == 0xA || told == 0xB);
        switch(chain.state) {
        case Reset: chain.told[place] = 0xE; break;
        case CaptureWord: *shift = 1; break;
        case UpdateWord: chain.told[place] = *shift; break;
        case CaptureData:
            if(is_word) {
                *shift = (uint64_t)chain.word << 3 | (chain.answer == 2 ? 1 : 2);
            } else {
                *shift = told == 0xE ? (is_port ? 0x4BA00477 : 0x06413041 + place) : 0;
            }
            break;
        case UpdateData: {
            // A chip that was busy does not take the next word.
            if(is_port && told == 0x8) chip_write(0, *shift >> 3);
            if(!is_word) break;
            uint32_t request = (*shift & 7) << 1 | (told == 0xB);
            uint32_t word = *shift >> 3, gives = 0;
            chain.answer = chip_begin(request, &gives);
            if(chain.answer != 1) break;
            if(!(request & 2)) {
                chip_write(request, word);
            } else if(request & 1) {
                // Here a read gives its own word, one word later.
                chain.word = chip.posted;
            } else if((request & 0xC) != 0xC) {
                chain.word = gives;
            }
            break;
        }
        default: break;
        }
    }
}
