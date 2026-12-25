// SPDX-License-Identifier: GPL-3.0-only

// Momentum's Space Playground. With "way" there is one asteroid among some planets: `way` is where it is after each ten
// ticks, and `gone` the tick in which it hits a planet or is too far away, when it is. The words are the gravity, the place and the
// speed of the asteroid, and then the place and the radius of each planet. With "file" and eight numbers it says what
// is in spground.cfg with these options, all of them but the time between two asteroids in `options`.

#include "firmware.h"

typedef void View, ViewDispatcher;
typedef unsigned char u_int8_t;
#define canvas_draw_disc nothing
#define canvas_draw_line nothing
#define canvas_width(canvas) 128
#define canvas_height(canvas) 64

static char written[256];
#define storage_file_write(place, text, size) sprintf(written, "%.*s", (int)(size), text)

#include "game.c"

static void view_port_update(ViewPort* port) {
}

static void furi_delay_ms(int time) {
}

static FuriStatus furi_message_queue_get(FuriMessageQueue* queue, void* event, int time) {
    return FuriStatusOk;
}

int main(int count, char** words) {
    settings_clear();
    if (!strcmp(words[1], "file")) {
        settings.gravity_force = atoi(words[2]);
        settings.num_planets = atoi(words[3]);
        settings.launch_interval = atoi(words[4]);
        settings.grid_speed = atoi(words[5]);
        settings.grid_spacing = atoi(words[6]);
        settings.trail_duration = atoi(words[7]);
        settings.asteroid_speed = atoi(words[8]);
        settings.debri_count = atoi(words[9]);
        settings_save();
        printf("options: %s %s %s %s %s %s %s\nfile: %s\n", words[2], words[3], words[5], words[6], words[7], words[8],
               words[9], written);
        return 0;
    }
    settings.gravity_force = atoi(words[2]);
    settings.debri_count = 0;
    printf("gravity: %s\nasteroid: %s %s %s %s\nplanets: ", words[2], words[3], words[4], words[5], words[6]);
    planets = new_list();
    for (int i = 7; i + 2 < count; i += 3) {
        Planet* planet = malloc(sizeof(Planet));
        planet->pos = vec2(atof(words[i]), atof(words[i + 1]));
        planet->r = atof(words[i + 2]);
        list_push(&planets, planet);
        printf(i > 7 ? " / %s %s %s" : "%s %s %s", words[i], words[i + 1], words[i + 2]);
    }
    asteroid_init();
    Asteroid* asteroid = asteroid_create(atof(words[3]), atof(words[4]), atof(words[5]), atof(words[6]));
    printf("\nway: ");
    for (int tick = 1; tick <= 400; tick++) {
        // Else another one would come.
        elapsed = 0;
        asteroid_update_asteroids(1.0 / 60.0);
        if (!asteroids.size || !asteroid->active) {
            printf("\ngone: %d\n", tick);
            return 0;
        }
        if (tick % 10 == 0) {
            printf(tick > 10 ? " / %.2f %.2f" : "%.2f %.2f", asteroid->p.x, asteroid->p.y);
        }
    }
    printf("\n");
    return 0;
}
