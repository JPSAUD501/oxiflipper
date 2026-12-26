// SPDX-License-Identifier: GPL-3.0-only

// Asks [GB] Photo of MALVEKE for the colors of a palette, or for the image that it makes of a picture. nfc_files.py cuts
// the parts that are included here out of its source.
//
//     gb_photo AT           the short name of the palette at this place, and its colors
//     gb_photo AT image     the image with them, of the 3584 bytes that come in

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "bmp.c"
#include "gb_photo_palettes.h"

#define WIDTH  128L
#define HEIGHT 112L

typedef struct {
    uint32_t palette;
    uint8_t tile_data[16];
    FILE* camera_ram_sav;
    unsigned long palette_color_hex_a;
    unsigned long palette_color_hex_b;
    unsigned long palette_color_hex_c;
    unsigned long palette_color_hex_d;
} Boilerplate;

typedef struct {
    Boilerplate* app;
    uint8_t at;
    const char* text;
} VariableItem;

#define variable_item_get_context(item)                   ((item)->app)
#define variable_item_get_current_value_index(item)       ((item)->at)
#define variable_item_set_current_value_text(item, value) ((item)->text = (value))
#define storage_file_read(file, into, size)               fread(into, 1, size, file)
#define UNUSED(x)                                         (void)(x)

#include "gb_photo_settings.c"

int main(int count, char** words) {
    static Boilerplate chosen;
    static char bmp[14 + 40 + 3 * WIDTH * HEIGHT];
    Boilerplate* app = &chosen;
    VariableItem item = {.app = app, .at = count > 1 ? atoi(words[1]) : 0};
    boilerplate_scene_settings_set_palette(&item);
    if(count < 3) {
        printf(
            "%s\n%06lX %06lX %06lX %06lX\n",
            item.text,
            app->palette_color_hex_a,
            app->palette_color_hex_b,
            app->palette_color_hex_c,
            app->palette_color_hex_d);
        return 0;
    }
    app->camera_ram_sav = stdin;
#include "gb_photo_image.c"
    fwrite(bmp, 1, sizeof(bmp), stdout);
    return 0;
}
