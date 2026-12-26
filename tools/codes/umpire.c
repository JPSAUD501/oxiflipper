// SPDX-License-Identifier: GPL-3.0-only

// Asks Momentum's Umpire Indicator. Each line is the balls, the strikes and the outs, one digit for each. The answer is
// what they are after Left, Up, Right and Back.

#include "firmware.h"

#include "umpire_rules.c"

int main(void) {
    static const InputKey keys[] = {InputKeyLeft, InputKeyUp, InputKeyRight, InputKeyBack};
    char line[16];
    while (fgets(line, sizeof line, stdin)) {
        for (int i = 0; i < 4; i++) {
            UmpireIndicatorState state = {
                .balls = line[0] - '0', .strikes = line[1] - '0', .outs = line[2] - '0', .state = StateCounter};
            InputEvent event = {.key = keys[i], .type = InputTypeShort};
            input_callback(&event, &state);
            printf(i < 3 ? "%d%d%d " : "%d%d%d\n", state.balls, state.strikes, state.outs);
        }
    }
}
