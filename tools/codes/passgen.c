// SPDX-License-Identifier: GPL-3.0-only

// Asks Momentum's Password Generator. The answer has a line for each kind of password: its name, a space, and what
// becomes of each of the 256 random bytes. That is a letter, or a space for a byte that is thrown away.

#include <limits.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

typedef void FuriMessageQueue, ViewPort, Gui, FuriMutex, NotificationApp;

static uint8_t given;
static int asked;
// Another byte is only asked for when the first one was thrown away. That one gives a letter with every kind.
static void furi_hal_random_fill_buf(void* buffer, size_t length) {
    *(uint8_t*)buffer = asked++ ? 0 : given;
}

#include "passgen_rules.c"

int main(void) {
    for (int level = 0; level < AlphabetLevelsCount; level++) {
        PassGen app = {.length = 1, .level = level};
        build_alphabet(&app);
        printf("%s ", AlphabetLevelNames[level]);
        for (int byte = 0; byte < 256; byte++) {
            given = byte;
            asked = 0;
            generate(&app);
            putchar(asked > 1 ? ' ' : app.password[0]);
        }
        putchar('\n');
    }
}
