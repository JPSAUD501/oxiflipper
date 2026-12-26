// SPDX-License-Identifier: GPL-3.0-only

// Plays the rules of Momentum's Asteroids. Of each game this is written, as it is after the last tick:
//
//   seed: what the random numbers begin with
//   keys: for each tick the keys that are down, as a digit in base 32: 1 Left, 2 Right, 4 Up, 8 Down, 16 OK
//   lives, score, over
//   ship: x, y, the speed in each direction, and how far it is turned
//   rock: the same, its size, and the number that gives its shape
//   bullet: x, y, and the ticks that are left
//   gift: its kind, whether it is in use, the ticks that are left, x and y
//   drone: x, y, and the ticks that are left
//   taken: how many of each kind were picked up, for who asks how much these games cover
//
// Ours does three things in another way. A shot that Momentum refuses only because of the bullets of the drone is left
// out of the keys. And a game ends before the tick in which a life or a drone is picked up and
//   - something else that lies there would be switched on, because Momentum writes to what took its place, or
//   - the drone would be lost, because there is one already.

#include <math.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "kit_random.h"

typedef void Gui, ViewPort, FuriMessageQueue, Canvas;
typedef const void* NotificationSequence[32];
typedef enum { InputKeyUp, InputKeyDown, InputKeyRight, InputKeyLeft, InputKeyOk, InputKeyBack, InputKeyMAX } InputKey;
#define STORAGE_APP_DATA_PATH_PREFIX "/data"
#define FURI_LOG_I(...)
#define FURI_LOG_D(...)
#define FURI_LOG_W(...)
#define FURI_LOG_E(...)
#define furi_record_open(name) NULL
#define notification_message(app, sequence) say(sequence)
#define view_port_update(port)
#define srand(seed)
static uint32_t clock_ms;
#define furi_get_tick() clock_ms
static void say(const void* sequence);
static const int message_vibro_on, message_vibro_off, message_sound_off, message_delay_1, message_delay_10,
    message_delay_25, message_red_255, message_red_0, message_blink_set_color_red, message_blink_start_100,
    message_blink_stop;

#include "asteroids_rules.c"

static AsteroidsApp app;
static bool is_other;
static int taken[Number_of_PowerUps];

uint32_t key_pressed_time(AsteroidsApp* app, InputKey key) {
    return 0;
}
void save_game(AsteroidsApp* app) {
}

// It picks something up: the first one that the ship is over and that was not taken yet.
static void say(const void* sequence) {
    for (int i = 0; sequence == &sequence_powerup_collected && i < app.powerUps_num; i++) {
        PowerUp* p = &app.powerUps[i];
        if (p->display_ttl > 0 && objects_are_colliding(p->x, p->y, p->size, app.ship.x, app.ship.y, 4, 1)) {
            bool is_drone = p->powerUpType == PowerUpTypeDroneBuddy;
            is_other |= (is_drone || p->powerUpType == PowerUpTypeLife) && i != app.powerUps_num - 1;
            is_other |= is_drone && app.drones_num > 0;
            taken[p->powerUpType]++;
            return;
        }
    }
}

// How far to turn to look at this place.
static float aside(float x, float y) {
    return remainderf(atan2f(app.ship.x - x, y - app.ship.y) - app.ship.rot, 2 * PI);
}

// 0 presses anything, 1 shoots at the nearest rock, 2 goes to what lies there.
static int play(int who, int before) {
    if (who == 0) {
        return choose(4) ? before : choose(32);
    }
    float x = 0, y = 0, best = 1e9;
    for (int i = 0; i < app.asteroids_num; i++) {
        Asteroid* rock = &app.asteroids[i];
        float far = distance(app.ship.x, app.ship.y, rock->x, rock->y);
        if (far < best) {
            best = far, x = rock->x, y = rock->y;
        }
    }
    bool goes = false;
    if (who == 2 && (best > 25 || isPowerUpActive(&app, PowerUpTypeShield))) {
        best = 1e9;
        for (int i = 0; i < app.powerUps_num; i++) {
            PowerUp* p = &app.powerUps[i];
            float far = distance(app.ship.x, app.ship.y, p->x, p->y);
            if (p->display_ttl > 0 && far < best) {
                best = far, x = p->x, y = p->y, goes = true;
            }
        }
    }
    float turn = aside(x, y), speed = hypotf(app.ship.vx, app.ship.vy);
    int keys = turn < -.2 ? 1 : turn > .2 ? 2 : 0;
    keys |= goes && fabsf(turn) < .4 && speed < 2 ? 4 : 0;
    keys |= speed > (goes ? 2.5 : .3) ? 8 : 0;
    keys |= fabsf(turn) < .5 ? 16 : 0;
    return choose(20) ? keys : choose(32);
}

static void write(int game, uint32_t seed, const char* keys) {
    printf("\n[game %d]\nseed: %u\nkeys: %s\n", game, seed, keys);
    printf("lives: %u\nscore: %u\nover: %d\n", app.gameover ? 0 : app.lives, app.score, app.gameover);
    Ship* ship = &app.ship;
    printf("ship: %.3f %.3f %.3f %.3f %.3f\n", ship->x, ship->y, ship->vx, ship->vy, ship->rot);
    for (int i = 0; i < app.asteroids_num; i++) {
        Asteroid* rock = &app.asteroids[i];
        printf("rock: %.3f %.3f %.3f %.3f %.3f ", rock->x, rock->y, rock->vx, rock->vy, rock->rot);
        printf("%.3f %u\n", rock->size, rock->shape_seed);
    }
    for (int i = 0; i < app.bullets_num; i++) {
        printf("bullet: %.3f %.3f %u\n", app.bullets[i].x, app.bullets[i].y, app.bullets[i].ttl);
    }
    for (int i = 0; i < app.powerUps_num; i++) {
        PowerUp* p = &app.powerUps[i];
        uint32_t left = p->isPowerUpActive ? p->ttl : p->display_ttl;
        printf("gift: %d %d %u %.0f %.0f\n", p->powerUpType, p->isPowerUpActive, left, p->x, p->y);
    }
    for (int i = 0; i < app.drones_num; i++) {
        printf("drone: %.3f %.3f %u\n", app.drones[i].x, app.drones[i].y, app.drones[i].ttl);
    }
    printf("taken:");
    for (int i = 0; i < Number_of_PowerUps; i++) {
        printf(" %d", taken[i]);
    }
    printf("\n");
}

int main(void) {
    enum { MOST = 1500 };
    for (int game = 0; game < 60; game++) {
        uint32_t seed = of_game = 2026 + game * 7919;
        of_player = seed + 1;
        memset(&app, 0, sizeof app);
        memset(taken, 0, sizeof taken);
        is_other = false;
        restart_game_after_gameover(&app);
        clock_ms = 100000;
        char keys[MOST + 1] = {0};
        int pressed = 0, since_drone = MOST;
        for (int tick = 0; tick < MOST && !app.gameover; tick++) {
            clock_ms += 100;
            pressed = play(game % 3, pressed);
            since_drone = app.drones_num ? 0 : since_drone + 1;
            bool is_full = app.bullets_num >= 5 && !isPowerUpActive(&app, PowerUpTypeFirePower);
            int given = is_full && since_drone <= TTLBUL ? pressed & ~16 : pressed;
            app.pressed[InputKeyLeft] = given & 1;
            app.pressed[InputKeyRight] = given & 2;
            app.pressed[InputKeyUp] = given & 4;
            app.pressed[InputKeyDown] = given & 8;
            app.fire = given & 16;
            AsteroidsApp before = app;
            int taken_before[Number_of_PowerUps];
            memcpy(taken_before, taken, sizeof taken);
            game_tick(&app);
            if (is_other) {
                app = before;
                memcpy(taken, taken_before, sizeof taken);
                break;
            }
            keys[tick] = "0123456789abcdefghijklmnopqrstuv"[given];
        }
        write(game, seed, keys);
    }
}
