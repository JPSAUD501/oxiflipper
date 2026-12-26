// SPDX-License-Identifier: GPL-3.0-only
// The files of settings, each read by the code that reads it on the Flipper and written again by the code that writes it.
//
// Some of that code is in the middle of an app or of a service with screens, which nothing here has. The Makefile cuts it
// out into cut.h, and what it takes of the rest is made here before it is included.
#include "oracle.h"

#include <applications/main/bad_usb/helpers/bad_usb_hid.h>
#include <applications/main/infrared/infrared_settings.h>
#include <applications/services/bt/bt_settings.h>
#include <applications/services/bt/bt_settings_filename.h>
#include <applications/services/desktop/desktop_settings.h>
#include <applications/services/desktop/desktop_settings_filename.h>
#include <applications/services/expansion/expansion_settings.h>
#include <applications/services/expansion/expansion_settings_filename.h>
#include <applications/services/input/input_settings.h>
#include <applications/services/input/input_settings_filename.h>
#include <applications/services/notification/notification_app.h>
#include <applications/services/power/power_service/power_settings.h>
#include <applications/services/power/power_service/power_settings_filename.h>
#include <flipper_format/flipper_format.h>
#include <lib/momentum/namespoof.h>
#include <lib/momentum/settings_i.h>
#include <rgb_backlight.h>
#include <rgb_backlight_filename.h>
#include <storage/storage.h>
#include <string.h>
#include <toolbox/saved_struct.h>

// The remote has a profile of its own with the same name.
#define BleProfileHidExtParams BleProfileRemoteParams
#include <applications/system/hid_app/helpers/ble_hid_ext_profile.h>
#undef BleProfileHidExtParams

typedef struct {
    FuriString* keyboard_layout;
    BadUsbHidInterface interface;
    BadUsbHidConfig user_hid_cfg;
} BadUsbApp;

typedef struct {
    BleProfileRemoteParams ble_hid_cfg;
} Hid;

typedef struct {
    Storage* storage;
    bool save_name;
    char device_name[FURI_HAL_VERSION_ARRAY_NAME_LENGTH];
    bool save_subghz;
    bool subghz_extend;
    bool subghz_bypass;
} MomentumApp;

static struct {
    char name[FURI_HAL_VERSION_ARRAY_NAME_LENGTH];
    char device_name[FURI_HAL_VERSION_DEVICE_NAME_LENGTH];
    uint8_t ble_mac[6];
} furi_hal_version;

// They only go into the address of the radio, which nothing here looks at.
#define AD_TYPE_COMPLETE_LOCAL_NAME 0
#define FURI_HAL_VERSION_PLATFORM_ID 0

#include <old_settings/cut.h>

#define RADIO_LIMITS_PATH "/ext/subghz/assets/extend_range.txt"

// What Momentum's files call of the device. The colors are off, or go nowhere.

bool furi_hal_is_normal_boot(void) {
    return true;
}

uint8_t SK6805_get_led_count(void) {
    return SK6805_LED_COUNT;
}

void SK6805_set_led_color(uint8_t led_index, uint8_t r, uint8_t g, uint8_t b) {
    UNUSED(led_index);
    UNUSED(r);
    UNUSED(g);
    UNUSED(b);
}

void SK6805_update(void) {
}

static const char* custom_name;

const char* version_get_custom_name(const Version* version) {
    UNUSED(version);
    return custom_name;
}

void version_set_custom_name(Version* version, const char* name) {
    UNUSED(version);
    custom_name = name;
}

void furi_hal_version_init(void) {
    refuse("the device had no name of a person before");
}

static void keys(void) {
    InputSettings settings;
    input_settings_load(&settings);
    put_number("vibro_touch_level", settings.vibro_touch_level);
    put_number("vibro_touch_trigger_mask", settings.vibro_touch_trigger_mask);
    input_settings_save(&settings);
}

static void bluetooth(void) {
    BtSettings settings;
    bt_settings_load(&settings);
    put_bool("enabled", settings.enabled);
    bt_settings_save(&settings);
}

static void modules(void) {
    ExpansionSettings settings;
    expansion_settings_load(&settings);
    put_number("uart_index", settings.uart_index);
    expansion_settings_save(&settings);
}

static void notification(void) {
    NotificationApp* app = calloc(1, sizeof(NotificationApp));
    notification_first_settings(app);
    notification_load_settings(app);
    const NotificationSettings* settings = &app->settings;
    put_double("display_brightness", settings->display_brightness);
    put_double("led_brightness", settings->led_brightness);
    put_double("speaker_volume", settings->speaker_volume);
    put_number("display_off_delay_ms", settings->display_off_delay_ms);
    put_number("contrast", settings->contrast);
    put_bool("vibro_on", settings->vibro_on);
    notification_save_settings(app);
}

static void desktop(void) {
    DesktopSettings settings;
    desktop_settings_load(&settings);
    put_number("auto_lock_delay_ms", settings.auto_lock_delay_ms);
    put_number("auto_lock_with_pin", settings.auto_lock_with_pin);
    put_number("usb_inhibit_auto_lock", settings.usb_inhibit_auto_lock);
    put_number("display_clock", settings.display_clock);
    desktop_settings_save(&settings);
}

static void power(void) {
    PowerSettings settings = {0};
    power_settings_load(&settings);
    put_number("auto_poweroff_delay_ms", settings.auto_poweroff_delay_ms);
    put_number("charge_supress_percent", settings.charge_supress_percent);
    power_settings_save(&settings);
}

static void infrared(void) {
    InfraredSettings settings;
    infrared_settings_load(&settings);
    put_number("tx_pin", settings.tx_pin);
    put_bool("otg_enabled", settings.otg_enabled);
    put_bool("easy_mode", settings.easy_mode);
    infrared_settings_save(&settings);
}

static void backlight(void) {
    rgb_backlight_load_settings(false);
    open_list("colors");
    for(size_t i = 0; i < SK6805_LED_COUNT; i++) {
        RgbColor color;
        rgb_backlight_get_color(i, &color);
        put_hex(NULL, &color, sizeof(color));
    }
    close_list();
    put_number("rainbow_mode",rgb_backlight_get_rainbow_mode());
    put_number("rainbow_speed", rgb_backlight_get_rainbow_speed());
    put_number("rainbow_interval", rgb_backlight_get_rainbow_interval());
    put_number("rainbow_saturation", rgb_backlight_get_rainbow_saturation());
    rgb_backlight_save_settings();
}

// The files of text have the names in them, so what Momentum saves says what it read.

static void momentum(void) {
    momentum_settings_load();
    momentum_settings_save();
}

static void name(void) {
    MomentumApp app = {.storage = furi_record_open(RECORD_STORAGE), .save_name = true};
    namespoof_init();
    strlcpy(app.device_name, furi_hal_version.name, sizeof(app.device_name));
    momentum_app_save(&app);
}

static void radio_limits(void) {
    MomentumApp app = {.storage = furi_record_open(RECORD_STORAGE), .save_subghz = true};
    momentum_app_load(&app);
    momentum_app_save(&app);
}

static void badusb(void) {
    // It looks whether the layout is there, and has the size of one.
    static const uint8_t layout[256];
    card_put("/ext/badusb/assets/layouts/pt-BR.kl", layout, sizeof(layout));
    BadUsbApp app = {.keyboard_layout = furi_string_alloc()};
    bad_usb_load_settings(&app);
    bad_usb_save_settings(&app);
}

static void remote(void) {
    Hid app = {0};
    bt_hid_load_cfg(&app);
    bt_hid_save_cfg(&app);
}

static const struct {
    const char* name;
    const char* path;
    void (*again)(void);
} files[] = {
    {"keys", INPUT_SETTINGS_PATH, keys},
    {"bluetooth", BT_SETTINGS_PATH, bluetooth},
    {"modules", EXPANSION_SETTINGS_PATH, modules},
    {"notification", NOTIFICATION_SETTINGS_PATH, notification},
    {"desktop", DESKTOP_SETTINGS_PATH, desktop},
    {"power", POWER_SETTINGS_PATH, power},
    {"infrared", INFRARED_SETTINGS_PATH, infrared},
    {"backlight", RGB_BACKLIGHT_SETTINGS_PATH, backlight},
    {"momentum", MOMENTUM_SETTINGS_PATH, momentum},
    {"name", NAMESPOOF_PATH, name},
    {"radio-limits", RADIO_LIMITS_PATH, radio_limits},
    {"badusb", BAD_USB_SETTINGS_PATH, badusb},
    {"remote", HID_BT_CFG_PATH, remote},
};

void answer_old_settings(Words* words) {
    const char* wanted = next_name(words);
    for(size_t i = 0; i < COUNT_OF(files); i++) {
        if(strcmp(files[i].name, wanted) != 0) continue;
        if(more_words(words)) {
            Word file = next_word(words);
            card_put(files[i].path, file.bytes, file.size);
        }
        open_object("is");
        files[i].again();
        close_object();
        size_t size;
        const uint8_t* saved = card_get(files[i].path, &size);
        if(saved) put_bytes_as_text("saved", saved, size);
        return;
    }
    refuse("there are no settings called %s", wanted);
}
