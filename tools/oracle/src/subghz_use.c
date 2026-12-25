// SPDX-License-Identifier: GPL-3.0-only
// A person with one saved remote on the screen, who does several things in a row. Momentum's library remembers a lot between
// two presses, and the app adds presses of its own, so one press alone does not say what the next one does.
//
// The app's screens cannot be built without all of its interface. What they ask the library for is written here again,
// from subghz_scene_transmitter.c, views/transmitter.c, subghz_scene_signal_settings.c, subghz_txrx.c and subghz_i.c.
#include <furi.h>
#include <string.h>
#include <subghz/blocks/custom_btn.h>
#include <subghz/protocols/public_api.h>

#include "subghz.h"

/** As many as the radio asks for before the first one is in the air. */
#define FIRST_STEPS 256

typedef struct {
    FlipperFormat* file;
    SubGhzProtocolDecoderBase* decoder;
} Remote;

static void put_text_of(const Remote* remote) {
    FuriString* text = furi_string_alloc();
    if(subghz_protocol_decoder_base_deserialize(remote->decoder, remote->file) == SubGhzProtocolStatusOk) {
        subghz_protocol_decoder_base_get_string(remote->decoder, text);
    }
    put_text("text", furi_string_get_cstr(text));
}

/** subghz_tx_start and subghz_txrx_stop. Writes the code that is in the file then. */
static bool start_sending(const Remote* remote, SubGhzTransmitter** transmitter) {
    flipper_format_rewind(remote->file);
    flipper_format_insert_or_update_uint32(remote->file, "Repeat", &(uint32_t){REPEAT_OF_THE_APP}, 1);
    *transmitter = subghz_transmitter_alloc_init(environment, remote->decoder->protocol->name);
    if(!*transmitter) return false;
    if(subghz_transmitter_deserialize(*transmitter, remote->file) != SubGhzProtocolStatusOk) return false;
    for(size_t i = 0; i < FIRST_STEPS; i++) {
        if(level_duration_is_reset(subghz_transmitter_yield(*transmitter))) break;
    }
    uint8_t code[8];
    flipper_format_rewind(remote->file);
    if(flipper_format_read_hex(remote->file, "Key", code, sizeof(code))) {
        put_hex(NULL, code, sizeof(code));
    }
    return true;
}

static void stop_sending(const Remote* remote, SubGhzTransmitter* transmitter) {
    subghz_transmitter_stop(transmitter);
    subghz_transmitter_free(transmitter);
    // It saves the file, and that takes the line out.
    if(remote->decoder->protocol->type == SubGhzProtocolTypeDynamic) {
        flipper_format_delete_key(remote->file, "Repeat");
    }
}

static void send_once(const Remote* remote) {
    SubGhzTransmitter* transmitter;
    if(start_sending(remote, &transmitter)) stop_sending(remote, transmitter);
}

static void leave_the_remote(void) {
    subghz_environment_reset_keeloq(environment);
    faac_slh_reset_prog_mode();
    subghz_custom_btns_reset();
}

static void press(const Remote* remote, uint8_t button) {
    if(button == SUBGHZ_CUSTOM_BTN_OK) {
        subghz_custom_btn_set(button);
    } else if(!subghz_custom_btn_is_allowed()) {
        put_bool("has_buttons", false);
        return;
    } else if(subghz_custom_btn_get_original()) {
        subghz_custom_btn_set(button);
    }

    open_list("sent");
    SubGhzTransmitter* transmitter;
    bool is_sending = start_sending(remote, &transmitter);
    close_list();
    if(is_sending) {
        put_text_of(remote);
        stop_sending(remote, transmitter);
    }

    if(subghz_custom_btn_get() == SUBGHZ_CUSTOM_BTN_OK) return;
    subghz_custom_btn_set(SUBGHZ_CUSTOM_BTN_OK);
    int32_t step = counter_step;
    counter_step = 0;
    open_list("sent_on_release");
    send_once(remote);
    send_once(remote);
    close_list();
    counter_step = step;
}

/** The number after "Cnt:" in the text, which is where the app takes it from. Gives how many digits it has. */
static size_t shown_counter(const Remote* remote, uint32_t* counter) {
    FuriString* text = furi_string_alloc();
    if(subghz_protocol_decoder_base_deserialize(remote->decoder, remote->file) != SubGhzProtocolStatusOk) return 0;
    subghz_protocol_decoder_base_get_string(remote->decoder, text);
    const char* place = strstr(furi_string_get_cstr(text), "Cnt:");
    if(!place) return 0;
    char digits[9] = {0};
    strncpy(digits, place + 4, 8);
    size_t count = strspn(digits, "0123456789ABCDEFabcdef");
    *counter = strtoul(digits, NULL, 16);
    return count;
}

/** How many modes the counter of this remote has, or none. */
static uint32_t count_modes(const Remote* remote) {
    static const struct {
        const char* protocol;
        uint32_t count;
    } modes[] = {{"Nice FloR-S", 3}, {"CAME Atomo", 4}, {"Alutech AT-4N", 3}, {"KeeLoq", 7}};
    for(size_t i = 0; i < COUNT_OF(modes); i++) {
        if(strcmp(modes[i].protocol, remote->decoder->protocol->name) == 0) return modes[i].count;
    }
    return 0;
}

static void write_mode(const Remote* remote, uint32_t mode) {
    flipper_format_rewind(remote->file);
    flipper_format_insert_or_update_uint32(remote->file, "CounterMode", &mode, 1);
}

static void set_mode(const Remote* remote, uint32_t mode) {
    if(mode >= count_modes(remote)) refuse("the app does not offer that for this remote");
    write_mode(remote, mode);
}

static void edit_counter(const Remote* remote, uint32_t wanted) {
    uint32_t counter;
    size_t digits = shown_counter(remote, &counter);
    if(!digits) refuse("the app does not offer that for this remote");
    bool is_long = digits > 4;
    if(!is_long && wanted > UINT16_MAX) refuse("the app takes 16 bits for this remote");

    int32_t step = counter_step;
    open_list("sent");
    counter_step = is_long ? 0xFFFFFFF : 0xFFFF;
    send_once(remote);
    if(counter == 0) {
        counter_step = 1;
        send_once(remote);
    }
    counter_step = is_long ? wanted & 0xFFFFFFF : wanted;
    send_once(remote);
    close_list();
    counter_step = step;

    // Whoever leaves these settings also saves the mode, which is 0 when the file did not say.
    if(!count_modes(remote)) return;
    uint32_t mode = 0;
    flipper_format_rewind(remote->file);
    flipper_format_read_uint32(remote->file, "CounterMode", &mode, 1);
    write_mode(remote, mode);
}

// A file and what the person does: `ok`, `up`, `down`, `left` and `right`, `again` for leaving the remote and opening it once
// more, `counter NUMBER` and `mode NUMBER` for the two lines of its settings, and `step NUMBER` for those of the radio.
void subghz_use(Words* words) {
    static const char* const buttons[] = {"ok", "up", "down", "left", "right"};
    FuriString* name = furi_string_alloc();
    Remote remote = {.file = next_file(words, name)};
    remote.decoder = decoder_of(furi_string_get_cstr(name));
    subghz_custom_btns_reset();
    put_text_of(&remote);

    open_list("steps");
    while(more_words(words)) {
        const char* what = next_name(words);
        open_object(NULL);
        size_t button = 0;
        while(button < COUNT_OF(buttons) && strcmp(buttons[button], what) != 0) button++;
        if(button < COUNT_OF(buttons)) {
            press(&remote, button);
        } else if(strcmp(what, "step") == 0) {
            counter_step = next_number_between(words, INT32_MIN, INT32_MAX);
        } else {
            leave_the_remote();
            if(strcmp(what, "counter") == 0) {
                edit_counter(&remote, next_number_between(words, 0, UINT32_MAX));
            } else if(strcmp(what, "mode") == 0) {
                set_mode(&remote, next_number_between(words, 0, UINT32_MAX));
            } else if(strcmp(what, "again") != 0) {
                refuse("a person cannot %s a remote", what);
            }
            subghz_custom_btns_reset();
            put_text_of(&remote);
        }
        close_object();
    }
    close_list();
    flipper_format_delete_key(remote.file, "Repeat");
    put_file("after", remote.file);
}
