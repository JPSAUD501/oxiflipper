// SPDX-License-Identifier: GPL-3.0-only

// Plays the rules of Momentum's Solitaire. There are two kinds of lines:
//
//   rules 10H         which cards it goes on in a column, and which in a home. A `-` is an empty one
//   play lrRk AS ...  the keys, and the 52 cards in the order in which they are dealt
//
// A key is l r u d for the arrows and k for OK. A capital letter is a key that is held: first it does what a short one
// does. The answer to the second is the keys that were pressed, a letter for what each of them did, and then the table
// with the cursor. The letters are `.` for done, `x` for the vibration of a mistake, and `-` for a held OK with nothing
// in the hand, which is a mistake there.
//
// A card that is face down and that nothing covers is turned at once, as OK does it there, so that the same keys are
// the same game in ours. Four things are left out, and are not in the keys that were pressed: a king on an ace, an ace
// on a two, a draw with a card in the hand, and OK on an empty waste right after its last card went home, which there
// gives a card that is none.

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// What the app wants from the firmware. Nothing is drawn.
typedef void Canvas, Gui, FuriPubSub, FuriPubSubSubscription, NotificationApp, Buffer;
typedef struct {
    float x, y;
} Vector;
typedef const void* NotificationSequence[];
typedef enum { InputKeyUp, InputKeyDown, InputKeyRight, InputKeyLeft, InputKeyOk, InputKeyBack } InputKey;
typedef enum { InputTypePress, InputTypeRelease, InputTypeShort, InputTypeLong, InputTypeRepeat } InputType;
enum { White, Black };
#define FURI_LOG_W(...)
#define check_pointer(x) ((x) != NULL)
#define MIN(a, b) ((a) < (b) ? (a) : (b))
#define furi_get_tick() 0
#define card_render_slot(...)
#define deck_render(...)
#define buffer_draw_rbox(...)
#define buffer_draw_rbox_frame(...)
#define buffer_draw_all(...)
static const int message_vibro_on, message_vibro_off, message_sound_off, message_delay_10, message_note_c4,
    message_note_a3;

// The firmware gives memory that is all zeros, and the lists count on it.
#define malloc(size) calloc(1, size)

static bool has_failed;
#define notification_message(app, sequence) (has_failed = true)

#include "solitaire_rules.c"

static const char* names[] = {"2", "3", "4", "5", "6", "7", "8", "9", "10", "J", "Q", "K", "A"};
static const char* letters = "HSDC";

static Card* read_card(char* word) {
    Card* card = calloc(1, sizeof(Card));
    int last = strlen(word) - 1;
    card->suit = strchr(letters, word[last]) - letters;
    word[last] = 0;
    while (strcmp(names[card->value], word)) {
        card->value++;
    }
    return card;
}

static void tell(const char* name, List* list) {
    printf("|%s:", name);
    for (ListItem* item = list->head; item; item = item->next) {
        Card* card = item->data;
        printf(" %s%c", names[card->value], letters[card->suit]);
    }
    printf("%s", list->count ? "" : " -");
}

static void press(GameState* state, InputKey key, InputType type) {
    has_failed = false;
    input_play_screen(state, key, type);
    bool failed = has_failed;
    // What a person does with OK on each card that is left on top.
    for (int x = 0; x < 7 && state->hand->count == 0; x++) {
        Card* last = list_peek_back(state->tableau[x]);
        if (last && !last->exposed) {
            uint8_t x_before = state->selected[0], y_before = state->selected[1], card_before = state->selected_card;
            state->selected[0] = x;
            state->selected[1] = 1;
            input_play_screen(state, InputKeyOk, InputTypePress);
            state->selected[0] = x_before;
            state->selected[1] = y_before;
            state->selected_card = card_before;
        }
    }
    has_failed = failed;
}

static bool is_left_out(GameState* state) {
    uint8_t x = state->selected[0], y = state->selected[1];
    if (y == 0) {
        return x == 0 && state->hand->count || x == 1 && !state->hand->count && !state->waste->count;
    }
    Card *first = list_peek_front(state->hand), *last = list_peek_back(state->tableau[x]);
    bool is_back = is_picked_from(x, 1);
    return first && last && !is_back && (first->value == KING && last->value == ACE || first->value == ACE && last->value == TWO);
}

static void play(char* keys) {
    GameState* state = calloc(1, sizeof(GameState));
    state->deck = list_make();
    state->waste = list_make();
    state->hand = list_make();
    for (int i = 0; i < 7; i++) {
        state->tableau[i] = list_make();
        if (i < 4) {
            state->foundation[i] = list_make();
        }
    }
    for (char* word; (word = strtok(NULL, " \n"));) {
        list_push_front(read_card(word), state->deck);
    }
    // As the animation at the beginning does it.
    for (int i = 0; i < 7; i++) {
        for (int j = 0; j <= i; j++) {
            list_push_back(list_pop_back(state->deck), state->tableau[i]);
        }
        ((Card*)list_peek_back(state->tableau[i]))->exposed = true;
    }
    start_play_screen(state);

    static char pressed[1 << 12], did[1 << 12];
    int count = 0;
    for (char* key = keys; *key && !solved && !(*key == 'K' && can_quick_solve); key++) {
        static const char* all = "udrlk";
        if (!strchr(all, *key | 32)) {
            continue;
        }
        InputKey which = strchr(all, *key | 32) - all;
        if (which == InputKeyOk && is_left_out(state)) {
            continue;
        }
        press(state, which, InputTypePress);
        bool failed = has_failed, was_free = !state->hand->count;
        if (*key < 'a' && !solved) {
            press(state, which, InputTypeLong);
            failed |= has_failed;
        }
        pressed[count] = *key;
        did[count++] = *key == 'K' && was_free ? '-' : failed ? 'x' : '.';
    }
    pressed[count] = did[count] = 0;
    printf("keys: %s|did: %s", pressed, did);
    tell("stock", state->deck);
    tell("waste", state->waste);
    tell("hand", state->hand);
    printf("|homes:");
    for (int i = 0; i < 4; i++) {
        Card* top = list_peek_back(state->foundation[i]);
        printf(top ? " %s%c" : " -", top ? names[top->value] : "", top ? letters[top->suit] : 0);
    }
    for (int i = 0; i < 7; i++) {
        tell("column", state->tableau[i]);
    }
    printf("|hidden:");
    for (int i = 0; i < 7; i++) {
        int hidden = 0;
        for (ListItem* item = state->tableau[i]->head; item; item = item->next) {
            hidden += !((Card*)item->data)->exposed;
        }
        printf(" %d", hidden);
    }
    printf("|cursor: %d %d %d", state->selected[0], state->selected[1], state->selected_card);
    printf("|end: %s\n", solved ? "solved" : can_quick_solve ? "quick" : "none");
}

int main(void) {
    static char line[1 << 14];
    while (fgets(line, sizeof line, stdin)) {
        char* kind = strtok(line, " ");
        char* word = strtok(NULL, " \n");
        if (!strcmp(kind, "play")) {
            play(word);
            continue;
        }
        Card* card = read_card(word);
        for (int is_home = 0; is_home < 2; is_home++) {
            bool (*test)(Card*, Card*) = is_home ? card_test_foundation : card_test_column;
            printf(is_home ? "|home:" : "column:");
            printf("%s", test(card, NULL) ? " -" : "");
            for (int at = 0; at < 52; at++) {
                Card other = {.suit = at / 13, .value = at % 13};
                if (test(card, &other)) {
                    printf(" %s%c", names[other.value], letters[other.suit]);
                }
            }
        }
        printf("\n");
    }
}
