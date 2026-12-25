// SPDX-License-Identifier: GPL-3.0-only
#include <furi.h>
#include <furi_hal_power.h>
#include <gui/icon_i.h>
#include <system/findmy/findmy_i.h>

#include "../shim/stack.h"
#include "oracle.h"

// The screens are not here. Only the choice of a file is made, and what comes of it is written down.

const Icon I_text_10px;

static const char* chosen_path;
static const char* error;
static uint32_t percent = 100;

uint32_t furi_hal_power_get_battery_full_capacity(void) {
    return 100;
}

uint32_t furi_hal_power_get_battery_remaining_capacity(void) {
    return percent;
}

// In findmy.c, which has the screens too.
void reverse_mac_addr(uint8_t address[GAP_MAC_ADDR_SIZE]) {
    for(size_t i = 0; i < GAP_MAC_ADDR_SIZE / 2; i++) {
        uint8_t other = address[i];
        address[i] = address[GAP_MAC_ADDR_SIZE - 1 - i];
        address[GAP_MAC_ADDR_SIZE - 1 - i] = other;
    }
}

bool dialog_file_browser_show(
    DialogsApp* dialogs,
    FuriString* result,
    FuriString* path,
    const DialogsFileBrowserOptions* options) {
    UNUSED(dialogs);
    UNUSED(path);
    UNUSED(options);
    furi_string_set(result, chosen_path);
    return true;
}

void scene_manager_set_scene_state(SceneManager* manager, uint32_t scene, uint32_t state) {
    UNUSED(manager);
    if(scene == FindMySceneConfigImportResult) error = (const char*)state;
}

void scene_manager_next_scene(SceneManager* manager, uint32_t scene) {
    UNUSED(manager);
    UNUSED(scene);
}

static void put_state(const FindMyState* state) {
    put_bool("on", state->beacon_active);
    put_number("every", state->broadcast_interval);
    put_number("power", state->transmit_power);
    put_number("type", state->tag_type);
    put_bool("shows_address", state->show_mac);
    put_hex("address", state->mac, sizeof(state->mac));
    put_hex("data", state->data, findmy_state_data_size(state->tag_type));
}

static void put_file(void) {
    size_t size;
    const uint8_t* bytes = card_get(FINDMY_STATE_PATH, &size);
    if(bytes) put_bytes_as_text("file", bytes, size);
}

// Starts with a file of the card, as the Flipper does, and saves it again.
static void answer_state(Words* words) {
    percent = next_number_between(words, 0, 100);
    Word file = next_word(words);
    card_put(FINDMY_STATE_PATH, file.bytes, file.size);
    bluetooth_start();
    FindMyState state = {0};
    findmy_state_load(&state);
    put_state(&state);
    findmy_state_save_and_apply(&state);
    stack_put_lines("asked");
    put_file();
}

// The state of a Flipper that was never told of a tag, and the kind that the person chose.
static void answer_import(Words* words) {
    const char* from = next_name(words);
    bool is_haystack = strcmp(from, "haystack") == 0;
    if(!is_haystack && strcmp(from, "nrf") != 0) refuse("no tag comes from %s", from);
    FindMyType type = next_number_between(words, FindMyTypeApple, FindMyTypeTile);
    chosen_path = next_name(words);
    Word file = next_word(words);
    card_put(chosen_path, file.bytes, file.size);

    bluetooth_start();
    FindMy app = {.storage = furi_record_open(RECORD_STORAGE)};
    findmy_state_load(&app.state);
    app.state.tag_type = type;
    SceneManagerEvent event = {.type = SceneManagerEventTypeCustom, .event = is_haystack};
    findmy_scene_config_import_on_event(&app, event);
    if(error) {
        put_text("error", error);
    } else {
        put_state(&app.state);
    }
}

void answer_findmy(Words* words) {
    const char* question = next_name(words);
    if(strcmp(question, "state") == 0) {
        answer_state(words);
    } else if(strcmp(question, "import") == 0) {
        answer_import(words);
    } else {
        refuse("findmy cannot %s", question);
    }
}
