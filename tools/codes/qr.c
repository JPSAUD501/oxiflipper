// SPDX-License-Identifier: GPL-3.0-only

// Asks the QR library of Momentum's app. Each line is a mode, a version, a level and the text. The answer is the rows of
// the code, as numbers whose lowest bit is the dot on the left.

#include <stdio.h>
#include <string.h>

#include "qrcode.h"

int main(void) {
    char line[1024];
    while (fgets(line, sizeof line, stdin)) {
        line[strcspn(line, "\n")] = 0;
        int mode, version, level, start;
        if (sscanf(line, "%d %d %d %n", &mode, &version, &level, &start) != 3) {
            return 1;
        }
        QRCode code;
        uint8_t dots[qrcode_getBufferSize(version)];
        char* text = line + start;
        if (qrcode_initBytes(&code, dots, mode, version, level, (uint8_t*)text, strlen(text)) != 0) {
            return 1;
        }
        for (int y = 0; y < code.size; y++) {
            uint64_t row = 0;
            for (int x = 0; x < code.size; x++) {
                row |= (uint64_t)qrcode_getModule(&code, x, y) << x;
            }
            printf(y ? " %llx" : "%llx", (unsigned long long)row);
        }
        printf("\n");
    }
}
