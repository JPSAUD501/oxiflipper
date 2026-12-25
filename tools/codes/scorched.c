// SPDX-License-Identifier: GPL-3.0-only

// Plays the rules of Momentum's Scorched Tanks. It starts with a seed, and then answers one line for each line it gets:
//
//     round             the round as it is: what chance gave for it, whose turn it is, the wind, where the tanks are
//                       and how high the ground is
//     aims              every aim that would hit now, as "angle power"
//     fire ANGLE POWER  the shot: from where it starts, whether it hits, in how many steps, and its way
//
// The app never looks whether a shot left the display on the left. It goes on with memory of something else, and so it
// does for half a column on the right. Such a shot is "outside", and the program ends.

#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// Of what the app wants from the firmware, the rules only touch the light and the motor. What draws is never called.
typedef void Canvas, FuriMutex, FuriMessageQueue, NotificationApp;
typedef struct {
    int type;
} InputEvent;
typedef struct {
    int nothing;
} NotificationMessage;
typedef const NotificationMessage* NotificationSequence[];
static const NotificationMessage message_vibro_on, message_vibro_off, message_delay_500;
static const NotificationSequence sequence_blink_white_100 = {NULL};
enum { ColorBlack, FontSecondary, FuriWaitForever };
#define furi_assert(x)
#define furi_record_open(name) NULL
#define furi_record_close(name)
#define notification_message(app, sequence)

static char chances[1 << 12];
// scorched_geometry.py puts it where the app takes the rest of a division of rand().
static int below(int count) {
    int chance = rand() % count;
    sprintf(chances + strlen(chances), " %d", chance);
    return chance;
}
#include "scorched_rules.c"

static bool is_outside(Game* game) {
    int column = round(game->bulletPosition.x);
    return column < 0 || (column >= SCREEN_WIDTH && game->bulletPosition.x <= SCREEN_WIDTH);
}

// Whether it hits, or -1 when it is outside.
static int fly(Game* game, int* steps) {
    *steps = 0;
    chances[0] = 0;
    while (game->isShooting) {
        // Where the shot will be, to see if the app would look outside of the ground.
        Game ahead = *game;
        ahead.bulletPosition.x += ahead.bulletVector.x + ((double)ahead.windSpeed - MAX_WIND / 2) / 40;
        if (is_outside(&ahead)) {
            return -1;
        }
        scorched_tanks_calculate_trajectory(game);
        ++*steps;
    }
    // A miss only takes a new wind by chance. A hit takes a whole round.
    return strchr(chances + 1, ' ') != NULL;
}

static void say_round(Game* game) {
    printf("%s; %d; %d; %d %d;", chances, game->isPlayerTurn ? 1 : 2, game->windSpeed - MAX_WIND / 2,
           game->player.locationX, game->enemy.locationX);
    for (int x = 0; x < SCREEN_WIDTH; x++) {
        printf(" %d", game->ground[x].y);
    }
    printf("\n");
}

static void aim(Game* game, int angle, int power) {
    Tank* tank = game->isPlayerTurn ? &game->player : &game->enemy;
    tank->aimAngle = angle;
    tank->firePower = power;
    scorched_tanks_fire(game);
}

int main(int count, char** given) {
    srand(atoi(given[1]));
    static Game game;
    scorched_tanks_init_game(&game);
    char line[64];
    while (fgets(line, sizeof line, stdin)) {
        int angle, power, steps;
        if (!strcmp(line, "round\n")) {
            say_round(&game);
        } else if (!strcmp(line, "aims\n")) {
            for (angle = 0; angle <= 90; angle++) {
                for (power = MIN_FIRE_POWER; power <= MAX_FIRE_POWER; power++) {
                    Game trial = game;
                    aim(&trial, angle, power);
                    if (fly(&trial, &steps) == 1) {
                        printf("%d %d,", angle, power);
                    }
                }
            }
            printf("\n");
        } else if (sscanf(line, "fire %d %d", &angle, &power) == 2) {
            aim(&game, angle, power);
            Game path = game;
            printf("%g %g;", path.bulletPosition.x, path.bulletPosition.y);
            int is_hit = fly(&game, &steps);
            if (is_hit < 0) {
                printf("outside\n");
                return 0;
            }
            printf("%s; %d;", is_hit ? "hit" : "miss", steps);
            char kept[sizeof chances];
            memcpy(kept, chances, sizeof kept);
            // A hit cleared the way of the shot, so it flies again, up to the last step.
            while (--steps) {
                scorched_tanks_calculate_trajectory(&path);
            }
            memcpy(chances, kept, sizeof kept);
            for (int at = 0; at < path.trajectoryAnimationStep; at++) {
                printf(" %d %d", path.trajectory[at].x, path.trajectory[at].y);
            }
            printf("\n");
        }
        fflush(stdout);
    }
}
