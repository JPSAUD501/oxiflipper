// SPDX-License-Identifier: GPL-3.0-only

// Plays the rules of Momentum's Blackjack. There are two kinds of lines:
//
//   count 10H AS      what these cards are worth
//   play 200 10 hsd   the money, the price of a round, what the player does (hit, stay, double), and then, for each
//   AS 2C ... / ...   round, the cards from the top of the deck
//
// The answer to the second is one word for each round: the cards of the player, those of the dealer, and the money
// after it. A last word says whether the app then ended the game. A double that it does not offer is a hit.

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// What the app wants from the firmware. Nothing is drawn, and the clock goes on by itself.
typedef void Canvas, FuriMutex, FuriMessageQueue, FuriString, FlipperFormat, Storage, FuriTimer;
typedef struct Icon Icon;
typedef struct {
    int type;
    int key;
} InputEvent;
typedef struct {
    float x, y;
} Vector;

#include "blackjack_rules.h"

#define FURI_LOG_D(...)
#define furi_assert(x)
#define furi_mutex_acquire(...)
#define furi_mutex_release(...)
#define furi_message_queue_put(...)
#define dolphin_deed(...)
#define elements_multiline_text_aligned(...)
#define canvas_set_color(...)
#define canvas_draw_frame(...)
#define canvas_draw_icon(...)
#define quadratic_2d(...) ((Vector){0, 0})
#define draw_card_animation(...)
#define draw_card_back_at(...)
#define card_pos_at_index(...) ((Vector){0, 0})
#define draw_money(...)
#define draw_score(...)
#define draw_player_scene(...)
#define draw_dealer_scene(...)
#define settings_page(...)
#define popup_frame(...)
#define render_menu(...)

// The firmware gives memory that is all zeros, and the queue counts on it.
#define malloc(size) calloc(1, size)

static unsigned now;
static unsigned furi_get_tick(void) {
    return now++;
}

static Settings settings;
Settings load_settings() {
    return settings;
}

// The rounds that were given, and which one is next.
enum { ROUNDS = 64, CARDS = 40 };
static Card given[ROUNDS][CARDS];
static int rounds, round_now;

static Card read_card(char* word) {
    static const char* letters = "SHDC";
    static const char* names[] = {"2", "3", "4", "5", "6", "7", "8", "9", "10", "J", "Q", "K", "A"};
    Card card = {0};
    int last = strlen(word) - 1;
    card.pip = strchr(letters, word[last]) - letters;
    word[last] = 0;
    while (strcmp(names[card.character], word)) {
        card.character++;
    }
    return card;
}

// How many cards both had, because the app forgets it before the money goes where it goes.
static int players, dealers;
static GameState state;

static void tell(void) {
    if (players) {
        printf("%d:%d:%u ", players, dealers, state.player_score);
    }
    players = dealers = 0;
}

// Momentum calls this as a round begins, just before it takes the price.
void shuffle_deck(Deck* deck) {
    tell();
    deck->index = 0;
    if (round_now < rounds) {
        memcpy(deck->cards, given[round_now], sizeof given[0]);
    }
    round_now++;
}

#include "blackjack_rules.c"

static void play(char* line) {
    unsigned money = atoi(strtok(line, " ")), price = atoi(strtok(NULL, " "));
    char* actions = strtok(NULL, " \n");
    rounds = round_now = players = dealers = 0;
    int count = 0;
    for (char* word; (word = strtok(NULL, " \n"));) {
        if (*word == '/') {
            rounds++;
            count = 0;
        } else {
            given[rounds][count++] = read_card(word);
        }
    }
    rounds++;
    settings = (Settings){.starting_money = money, .round_price = price, .animation_duration = 1, .message_duration = 1};
    static Menu menu;
    memset(&menu, 0, sizeof menu);
    memset(&state, 0, sizeof state);
    state.menu = &menu;
    add_menu(&menu, "Double", doubleAction);
    add_menu(&menu, "Hit", hitAction);
    add_menu(&menu, "Stay", stayAction);
    init(&state);
    while (state.state != GameStateGameOver && round_now <= rounds) {
        bool is_turn = state.state == GameStatePlay && state.started && !state.queue_state.current;
        state.selectDirection = None;
        if (is_turn && !state.doubled && hand_count(state.player_cards, state.player_card_count) < 21) {
            char what = *actions ? *actions++ : 's';
            menu.current_menu = what == 's' ? 2 : what == 'd' && menu.items[0].enabled ? 0 : 1;
            state.selectDirection = Select;
        }
        tick(&state);
        dealers = state.dealer_card_count ? state.dealer_card_count : dealers;
        players = state.player_card_count ? state.player_card_count : players;
    }
    tell();
    printf("%d\n", state.state == GameStateGameOver);
}

int main(void) {
    static char line[1 << 16];
    while (fgets(line, sizeof line, stdin)) {
        char* kind = strtok(line, " ");
        if (strcmp(kind, "count")) {
            play(line + strlen(kind) + 1);
            continue;
        }
        Card hand[32];
        int count = 0;
        for (char* word; (word = strtok(NULL, " \n"));) {
            hand[count++] = read_card(word);
        }
        printf("%d\n", hand_count(hand, count));
    }
}
