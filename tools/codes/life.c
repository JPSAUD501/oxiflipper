// SPDX-License-Identifier: GPL-3.0-only

// Runs Momentum's Game of Life without the cells that it adds by chance. Each line is a number of generations and then
// the 64 rows of the field, as hex numbers whose lowest bit is on the left. The answer is the rows after them.

#include "firmware.h"

static int no_chance(void) {
    return 0;
}
#define random no_chance
#include "life_rules.c"

int main(void) {
    static char line[1 << 13];
    while (fgets(line, sizeof line, stdin)) {
        char* from = line;
        int generations = strtol(from, &from, 10);
        for (int y = 0; y < SCREEN_HEIGHT; y++) {
            from++;
            for (int digit = 31; digit >= 0; digit--, from++) {
                int four = *from <= '9' ? *from - '0' : *from - 'a' + 10;
                for (int bit = 0; bit < 4; bit++) {
                    fields[current][y * SCREEN_WIDTH + digit * 4 + bit] = four >> bit & 1;
                }
            }
        }
        State state = {0};
        for (int i = 0; i < generations; i++) {
            update_field(&state);
        }
        for (int y = 0; y < SCREEN_HEIGHT; y++) {
            for (int digit = 31; digit >= 0; digit--) {
                int four = 0;
                for (int bit = 0; bit < 4; bit++) {
                    four |= fields[current][y * SCREEN_WIDTH + digit * 4 + bit] << bit;
                }
                printf("%x", four);
            }
            printf(y + 1 < SCREEN_HEIGHT ? " " : "\n");
        }
    }
}
