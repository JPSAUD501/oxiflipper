// SPDX-License-Identifier: GPL-3.0-only

// Asks Momentum's Combo Cracker. Each line is the two grooves and the resistance, by their place in its tables. The
// answer is the first number, the second ones and the third ones, each group after a comma. "labels" gives the words
// for all of them instead: the numbers and then the letters, first of the grooves and then of the resistance.

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

typedef void ViewDispatcher, NotificationApp, Submenu, View, Widget, FuriTimer;

#include "combo_rules.c"

static void print(const uint8_t* numbers, int count) {
    for (int i = 0; i < count; i++) {
        printf(" %d", numbers[i]);
    }
}

int main(void) {
    char line[64];
    while (fgets(line, sizeof line, stdin)) {
        ComboLockCrackerModel model = {0};
        int first, second, resistance;
        if (!strcmp(line, "labels\n")) {
            for (int type = 0; type < COMBO_LOCK_TYPE_COUNT; type++) {
                model.lock_type = type;
                for (int i = 0; i < LOCK_INDEX_COUNT; i++) {
                    printf(i ? " %s" : "%s", label_from_solution_index(&model, i));
                }
                printf("\n");
                for (int i = 0; i < RESISTANCE_INDEX_COUNT; i++) {
                    model.resistance_index = i;
                    printf(i ? " %s" : "%s", resistance_label_from_model(&model));
                }
                printf("\n");
            }
        } else if (sscanf(line, "%d %d %d", &first, &second, &resistance) == 3) {
            model.first_lock_index = first;
            model.second_lock_index = second;
            model.resistance_index = resistance;
            ComboLockCombination found;
            calculate_solution(&model, &found);
            printf("%d,", found.first_pin_index);
            print(found.second_pin_index, found.second_pin_count);
            printf(",");
            print(found.third_pin_index, found.third_pin_count);
            printf("\n");
        }
    }
}
