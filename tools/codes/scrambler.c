// SPDX-License-Identifier: GPL-3.0-only

// Writes as many scrambles of Momentum's Rubik's Cube Scrambler as it is asked for, one on each line.

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#define furi_hal_random_get rand
#include "scrambler_app.c"

int main(int count, char** values) {
    srand(2026);
    for (int i = atoi(values[1]); i > 0; i--) {
        scrambleReplace();
        puts(printData());
    }
}
