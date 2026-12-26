// SPDX-License-Identifier: GPL-3.0-only

// Asks Momentum's Video Poker what a hand is. Each line is the game, 0 for Jacks or Better and 1 for Tens or Better, and
// five cards. The answer is the name of the hand, how many times the bet it pays, and with which game. The line `all 0`
// goes through the 2598960 hands that there are, and the answer is how many of them are of each kind.

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    int index;
    char* sym;
    int suit;
    int gone;
    int held;
} PokerPlayer_card;

typedef struct {
    PokerPlayer_card hand[5];
    PokerPlayer_card shand[5];
    int GameType;
} PokerPlayer;

#include "videopoker_rules.c"

static PokerPlayer_card read_card(char* word) {
    static const char* names[] = {"2", "3", "4", "5", "6", "7", "8", "9", "10", "J", "Q", "K", "A"};
    static const char* letters = "CDHS";
    PokerPlayer_card card = {.index = 1};
    int last = strlen(word) - 1;
    card.suit = strchr(letters, word[last]) - letters;
    word[last] = 0;
    while (strcmp(names[card.index - 1], word)) {
        card.index++;
    }
    return card;
}

int main(void) {
    static char line[1 << 10];
    while (fgets(line, sizeof line, stdin)) {
        PokerPlayer player = {0};
        char* first = strtok(line, " ");
        if (strcmp(first, "all")) {
            player.GameType = atoi(first);
            for (int i = 0; i < 5; i++) {
                player.hand[i] = read_card(strtok(NULL, " \n"));
            }
            int what = recognize(&player);
            printf("%s|%d\n", poker_handname[what], paytable[what]);
            continue;
        }
        player.GameType = atoi(strtok(NULL, " \n"));
        PokerPlayer_card pack[52] = {0};
        for (int i = 0; i < 52; i++) {
            pack[i].index = i % 13 + 1;
            pack[i].suit = i / 13;
        }
        int counts[10] = {0};
        for (int a = 0; a < 52; a++) {
            for (int b = a + 1; b < 52; b++) {
                for (int c = b + 1; c < 52; c++) {
                    for (int d = c + 1; d < 52; d++) {
                        for (int e = d + 1; e < 52; e++) {
                            player.hand[0] = pack[a];
                            player.hand[1] = pack[b];
                            player.hand[2] = pack[c];
                            player.hand[3] = pack[d];
                            player.hand[4] = pack[e];
                            counts[recognize(&player)]++;
                        }
                    }
                }
            }
        }
        for (int i = 0; i < 10; i++) {
            printf("%s%s=%d", i ? "|" : "", poker_handname[i], counts[i]);
        }
        printf("\n");
    }
}
