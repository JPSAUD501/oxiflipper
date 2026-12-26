// SPDX-License-Identifier: GPL-3.0-only

// Each line is a text, and the answer is what Momentum's Caesar Cipher makes of it: a line for each of the 25 shifts.

#include <stdio.h>
#include <string.h>

#include "caesar_rules.c"

int main(void) {
    static char input[256], output[sizeof input * 26 + 26];
    while (fgets(input, sizeof input, stdin)) {
        input[strcspn(input, "\n")] = 0;
        string_to_uppercase(input);
        build_output(input, output);
        fputs(output, stdout);
    }
}
