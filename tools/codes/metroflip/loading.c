// SPDX-License-Identifier: GPL-3.0-only
// Metroflip opens a file of a card of Japan in a part of the app of its own, which has functions of the same names as the
// plugin.
#include <api/suica/suica_loading.h>

void load_history(Metroflip* app, FlipperFormat* file, bool is_old);

void load_history(Metroflip* app, FlipperFormat* file, bool is_old) {
    load_suica_data(app, file, is_old);
}
