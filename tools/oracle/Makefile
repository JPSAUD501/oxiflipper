# SPDX-License-Identifier: GPL-3.0-only
# Builds target/oracle/oracle. Run fetch.sh once before. `make record` asks it everything again, and writes the answers.

FOLDER := ../../target/oracle
MOMENTUM := $(FOLDER)/momentum
OBJECTS := $(FOLDER)/objects
LIBC32 := $(wildcard $(FOLDER)/libc32)
GCC := $(shell gcc -print-file-name=.)

# 32 bits, unsigned chars and short enums are how the Flipper sees C. The float flags keep x86 from being more precise
# than its floating point unit.
ABI := -m32 -msse2 -mfpmath=sse -funsigned-char -fshort-enums -fsingle-precision-constant -fno-math-errno

INCLUDES := -Ishim/furi -Ishim \
	$(addprefix -I$(MOMENTUM)/, . furi lib lib/mlib lib/mbedtls/include lib/toolbox lib/flipper_format lib/infrared \
	lib/infrared/encoder_decoder lib/infrared/worker lib/lfrfid lib/nfc lib/subghz targets/furi_hal_include \
	targets/f7/furi_hal applications/services applications applications/main/nfc lib/bit_lib lib/datetime \
	lib/flipper_application lib/ble_profile lib/libusb_stm32/inc targets/f7/ble_glue applications/system/findmy \
	lib/stm32wb_copro/wpan lib/stm32wb_copro/wpan/interface/patterns/ble_thread/tl lib/u8g2 lib/microtar/src)

# What a variable holds before someone sets it, and how the code is laid out. No answer may depend on them.
UNSET := pattern
OPTIMIZE := -O2

# An error at an index, a shift or a cast that C does not define is written down in the answer (see src/main.c).
CHECKS := -fsanitize=bounds,shift-exponent,integer-divide-by-zero,float-cast-overflow

# Where GCC checks calls to the C library by default, it renames them (`__vsnprintf_chk`), and they would go past the shim to
# the printf of the computer.
FORTIFY := -U_FORTIFY_SOURCE -D_FORTIFY_SOURCE=0

FLAGS := -std=gnu2x $(FORTIFY) $(OPTIMIZE) -g $(ABI) -include shim/newlib.h -D_GNU_SOURCE '-DM_MEMORY_FULL(x)=abort()' \
	'-DMBEDTLS_CONFIG_FILE="mbedtls_cfg.h"' $(INCLUDES)
OURS := $(FLAGS) -Wall -Wextra -Werror
THEIRS := $(FLAGS) $(CHECKS) -w -ftrivial-auto-var-init=$(UNSET) -ffile-prefix-map=$(MOMENTUM)/=

ifneq ($(LIBC32),)
SYSROOT := -nostdinc -isystem $(GCC)/include -isystem $(LIBC32)/usr/include \
	-isystem $(LIBC32)/usr/include/x86_64-linux-gnu
LIBRARIES := -B$(LIBC32)/usr/lib32 -L$(LIBC32)/usr/lib32 -B$(LIBC32)/$(GCC)/32 -L$(LIBC32)/$(GCC)/32
endif

# They start a thread and wait for it.
NEEDS_THREADS := %_poller_sync.c

# The home screen, with a clock and a display of its own (see shim/home.h).
HOME_SCREEN := $(addprefix applications/services/desktop/animations/, \
	animation_manager.c animation_storage.c views/bubble_animation_view.c) lib/momentum/asset_packs.c

# All of the letters of u8g2 but the 8 MB of its own fonts, and without the wires to the display.
LETTERS := $(patsubst $(MOMENTUM)/%, %, $(filter-out %/u8g2_fonts.c %/u8g2_glue.c, $(wildcard $(MOMENTUM)/lib/u8g2/*.c)))

MOMENTUM_SOURCES := \
	$(HOME_SCREEN) $(LETTERS) \
	applications/services/desktop/helpers/slideshow.c applications/services/gui/icon.c applications/services/gui/view.c \
	lib/heatshrink/heatshrink_decoder.c lib/heatshrink/heatshrink_encoder.c \
	lib/toolbox/compress.c lib/uzlib/src/adler32.c lib/uzlib/src/crc32.c lib/uzlib/src/tinfgzip.c \
	lib/uzlib/src/tinflate.c \
	furi/core/string.c \
	applications/main/bad_usb/helpers/bad_usb_hid.c applications/main/bad_usb/helpers/ble_hid_ext_profile.c \
	applications/main/bad_usb/helpers/ducky_script.c applications/main/bad_usb/helpers/ducky_script_commands.c \
	applications/main/bad_usb/helpers/ducky_script_keycodes.c \
	targets/f7/furi_hal/furi_hal_usb_hid.c lib/ble_profile/extra_profiles/hid_profile.c \
	lib/ble_profile/extra_services/hid_service.c applications/system/hid_app/helpers/ble_hid_ext_profile.c \
	$(patsubst %, targets/f7/ble_glue/%.c, extra_beacon gap furi_ble/event_dispatcher furi_ble/gatt \
	profiles/serial_profile services/battery_service services/dev_info_service services/serial_service) \
	applications/services/bt/bt_service/bt_keys_storage.c applications/services/bt/bt_settings.c \
	applications/system/findmy/findmy_state.c applications/system/findmy/helpers/base64.c \
	applications/system/findmy/scenes/findmy_scene_config_import.c lib/toolbox/path.c lib/toolbox/saved_struct.c \
	lib/print/printf_tiny.c lib/print/wrappers.c \
	lib/toolbox/args.c lib/toolbox/float_tools.c lib/toolbox/hex.c lib/toolbox/strint.c \
	lib/toolbox/manchester_decoder.c lib/toolbox/manchester_encoder.c lib/toolbox/pulse_joiner.c \
	lib/toolbox/cli/cli_ansi.c lib/subghz/subghz_worker.c \
	lib/toolbox/protocols/protocol_dict.c lib/bit_lib/bit_lib.c \
	lib/subghz/environment.c lib/subghz/receiver.c lib/subghz/registry.c lib/subghz/subghz_keystore.c \
	lib/subghz/transmitter.c lib/subghz/subghz_file_encoder_worker.c lib/subghz/subghz_setting.c \
	lib/subghz/devices/cc1101_configs.c applications/main/subghz/subghz_last_settings.c \
	$(patsubst %, applications/main/subghz/helpers/%.c, subghz_gen_info subghz_txrx_create_protocol_key) \
	lib/lfrfid/lfrfid_dict_file.c lib/lfrfid/tools/fsk_demod.c lib/lfrfid/tools/fsk_ocs.c lib/lfrfid/tools/iso_3166.c \
	lib/lfrfid/lfrfid_raw_file.c lib/lfrfid/tools/em4305.c lib/lfrfid/tools/t5577.c lib/lfrfid/tools/varint_pair.c \
	lib/toolbox/varint.c \
	lib/microtar/src/microtar.c lib/toolbox/tar/tar_archive.c lib/toolbox/colors.c lib/toolbox/crc32_calc.c \
	lib/toolbox/md5_calc.c lib/toolbox/name_generator.c \
	applications/services/notification/notification_messages_notes.c \
	lib/ibutton/ibutton_key.c lib/ibutton/ibutton_protocols.c lib/toolbox/pretty_format.c \
	lib/nfc/nfc_device.c lib/nfc/nfc_device_i.c lib/nfc/protocols/nfc_device_defs.c lib/nfc/protocols/nfc_protocol.c \
	lib/nfc/nfc_poller.c lib/nfc/nfc_listener.c lib/nfc/nfc_scanner.c lib/nfc/protocols/nfc_poller_defs.c \
	lib/nfc/protocols/nfc_listener_defs.c lib/toolbox/keys_dict.c \
	applications/main/nfc/helpers/mf_ultralight_auth.c applications/main/nfc/helpers/slix_unlock.c \
	applications/main/nfc/helpers/nfc_emv_parser.c \
	applications/services/locale/locale.c lib/datetime/datetime.c \
	lib/toolbox/bit_buffer.c lib/toolbox/simple_array.c \
	applications/main/subghz/helpers/minmea.c applications/main/subghz/helpers/subghz_gps.c \
	applications/services/expansion/expansion_settings.c applications/services/expansion/expansion_worker.c \
	applications/main/u2f/u2f.c applications/main/u2f/u2f_data.c applications/main/u2f/u2f_hid.c \
	targets/f7/furi_hal/furi_hal_usb_u2f.c targets/f7/furi_hal/furi_hal_usb_ccid.c \
	$(patsubst %, applications/debug/ccid_test/%.c, ccid_test_app_commands iso7816/iso7816_handler \
	iso7816/iso7816_response iso7816/iso7816_t0_apdu) \
	$(patsubst %, lib/mbedtls/library/%.c, aes asn1parse asn1write bignum bignum_core constant_time des ecdsa ecp \
	ecp_curves md md5 platform_util sha1 sha256) \
	$(patsubst $(MOMENTUM)/%, %, $(filter-out $(NEEDS_THREADS), $(wildcard $(addprefix $(MOMENTUM)/, \
	lib/toolbox/stream/*.c \
	lib/flipper_format/*.c \
	lib/lfrfid/protocols/*.c \
	lib/one_wire/*.c lib/ibutton/protocols/*.c lib/ibutton/protocols/*/*.c \
	lib/nfc/helpers/*.c lib/nfc/protocols/*/*.c \
	lib/subghz/blocks/*.c lib/subghz/protocols/*.c \
	lib/infrared/encoder_decoder/*.c lib/infrared/encoder_decoder/*/*.c lib/infrared/signal/infrared_signal.c))))

PLUGINS := applications/main/nfc/plugins/supported_cards
MOMENTUM_SOURCES += $(patsubst %, $(PLUGINS)/%.c, aic all_in_one clipper emv itso mykey myki opal sonicare trt ventra)
# Two more files make a plugin of their own for each kind of card.
VARIANTS := ndef_slix ndef_t4t ndef_ul saflok_ul

# Readers and cards, and the drivers of the radios, each with a radio of our own in the file of its name. A piece has a
# door, `answer_` and its name, so that another radio can be beside this one.
RADIOS := nfc_base nfc_chip nfc_felica nfc_ultralight cc1101 old_settings
both_sides = $(patsubst $(MOMENTUM)/%.c, $(OBJECTS)/theirs/%.o, $(foreach side, poller poller_i listener listener_i, \
	$(wildcard $(MOMENTUM)/lib/nfc/protocols/$(1)/*_$(side).c)))

# This one has a second door, for the families whose readers talk over its radio.
nfc_base_DOORS := nfc_desfire
nfc_base_PARTS := $(foreach family, iso14443_* mf_desfire emv st25tb, $(call both_sides,$(family))) \
	$(OBJECTS)/theirs/lib/nfc/helpers/nxp_native_command.o $(nfc_base_DOORS:%=$(OBJECTS)/ours/src/%.o)

nfc_felica_PARTS := $(foreach family, felica iso15693_3 slix, $(call both_sides,$(family)))

# One parser of NDEF for each place where a message can be.
ndef_of_ultralight := 1
ndef_of_classic := 2
ndef_of_slix := 3
ndef_of_type_4 := 4
NDEF := $(patsubst %, $(OBJECTS)/ndef/ndef_of_%.o, ultralight classic slix type_4)
nfc_ultralight_PARTS := $(NDEF) $(foreach family, iso14443_3a mf_ultralight type_4_tag ntag4xx mf_desfire, \
	$(call both_sides,$(family))) $(patsubst %, $(OBJECTS)/theirs/%.o, lib/nfc/helpers/nxp_native_command \
	lib/toolbox/pretty_format applications/main/nfc/helpers/mf_ultralight_auth)

# The driver of the NFC chip, with a chip of our own in src/nfc_chip.c. It is a piece too, because it moves pins and
# waits for them, and nothing else here has any.
nfc_chip_PARTS := $(patsubst %.c, $(OBJECTS)/theirs/%.o, lib/drivers/st25r3916.c lib/drivers/st25r3916_reg.c \
	$(addprefix targets/f7/furi_hal/furi_hal_nfc, .c _event.c _felica.c _irq.c _iso14443a.c _iso14443b.c _iso15693.c) \
	lib/digital_signal/digital_signal.c lib/digital_signal/presets/nfc/iso14443_3a_signal.c \
	lib/digital_signal/presets/nfc/iso15693_signal.c lib/signal_reader/parsers/iso15693/iso15693_parser.c)
$(OBJECTS)/ours/src/nfc_chip.o: OURS := -Ishim/chip $(OURS)
$(nfc_chip_PARTS): THEIRS := -Ishim/chip $(THEIRS)

# The Sub-GHz chip, with a pretend one in src/cc1101.c. The drivers of the hardware that the rest of the oracle does without
# are here, so this is one piece with one door.
cc1101_PARTS := $(patsubst %, $(OBJECTS)/cc1101/%.o, targets/f7/furi_hal/furi_hal_subghz targets/f7/furi_hal/furi_hal_region \
	lib/drivers/cc1101 lib/subghz/devices/cc1101_configs applications/drivers/subghz/cc1101_ext/cc1101_ext \
	applications/main/subghz/helpers/subghz_frequency_analyzer_worker)

# This one is no radio. It is a piece because others have a `momentum_settings` of their own.
old_settings_PARTS := $(patsubst %, $(OBJECTS)/theirs/%.o, $(addprefix applications/services/, input/input_settings \
	desktop/desktop_settings power/power_service/power_settings) $(addprefix lib/, momentum/settings momentum/namespoof \
	drivers/rgb_backlight toolbox/colors))
$(old_settings_PARTS): THEIRS += -include shim/old_settings.h -I$(MOMENTUM)/lib/drivers
# Half of it is Momentum's.
$(OBJECTS)/ours/src/old_settings.o: OURS += $(CHECKS) -ftrivial-auto-var-init=$(UNSET) -include shim/old_settings.h \
	-I$(OBJECTS) -I$(MOMENTUM)/lib/drivers

OUR_OBJECTS := $(patsubst %.c, $(OBJECTS)/ours/%.o, \
	$(filter-out $(RADIOS:%=src/%.c) $(nfc_base_DOORS:%=src/%.c), $(wildcard src/*.c shim/*.c)))
THEIR_OBJECTS := $(patsubst %.c, $(OBJECTS)/theirs/%.o, $(MOMENTUM_SOURCES)) \
	$(VARIANTS:%=$(OBJECTS)/variants/%.o)

.PHONY: record
$(FOLDER)/oracle: $(OUR_OBJECTS) $(OBJECTS)/momentum.o $(RADIOS:%=$(OBJECTS)/%.o) $(OBJECTS)/console.o
	@gcc -m32 -static $(LIBRARIES) $^ -o $@ -lm

record: $(FOLDER)/oracle
	+cargo run --quiet --locked --package oxiflipper-recorder -- $(AREAS)

# One seam between Momentum and the PC: the names in symbols.txt go to the shim, and the rest of libc is the real one.
$(OBJECTS)/momentum.o: $(THEIR_OBJECTS) shim/symbols.txt
	@ld -r -m elf_i386 $(THEIR_OBJECTS) -o $@
	@objcopy --redefine-syms=shim/symbols.txt $@

.SECONDEXPANSION:
$(RADIOS:%=$(OBJECTS)/%.o): $(OBJECTS)/%.o: $(OBJECTS)/ours/src/%.o $$($$*_PARTS) shim/symbols.txt
	@ld -r --force-group-allocation -m elf_i386 $(filter %.o, $^) -o $@
	@objcopy --redefine-syms=shim/symbols.txt $(patsubst %, --keep-global-symbol=answer_%, $* $($*_DOORS)) $@

# It has the length of a text as a constant, which gcc only works out when it optimizes.
$(NDEF): $(OBJECTS)/ndef/%.o: $(MOMENTUM)/applications/main/nfc/plugins/supported_cards/ndef.c Makefile
	@mkdir -p $(@D)
	@gcc $(THEIRS) $(OPTIMIZE:-O0=-O1) $(SYSROOT) $(addprefix -I$(MOMENTUM)/lib/, flipper_application bit_lib) -DNDEF_PROTO=$($*) \
		-Dndef_plugin_ep=$* $(foreach part, record message tlv, -Dndef_parse_$(part)=$*_$(part)) -MMD -c $< -o $@

$(OBJECTS)/ours/src/cc1101.o: OURS := -Ishim/cc1101 -I$(MOMENTUM)/lib/drivers $(OURS)

$(OBJECTS)/ours/%.o: %.c Makefile
	@mkdir -p $(@D)
	@gcc $(OURS) $(SYSROOT) -MMD -c $< -o $@

$(OBJECTS)/theirs/%.o: $(MOMENTUM)/%.c Makefile
	@mkdir -p $(@D)
	@gcc $(THEIRS) $(SYSROOT) -MMD -c $< -o $@

# On the Flipper each plugin is a file of its own, so they use the same names for different things.
# The other names are the compiler's own, and shared.
ONLY_ITS_ENTRY := objcopy --wildcard --keep-global-symbol='*_plugin_ep' --keep-global-symbol='__x86.*'

$(OBJECTS)/theirs/$(PLUGINS)/%.o: $(MOMENTUM)/$(PLUGINS)/%.c Makefile
	@mkdir -p $(@D)
	@gcc $(THEIRS) $(SYSROOT) -MMD -c $< -o $@
	@$(ONLY_ITS_ENTRY) $@

# As application.fam does: the plugin, its kind, and the name that says which kind the file is compiled for.
define VARIANT
$(OBJECTS)/variants/$(1)_$(2).o: $(MOMENTUM)/$(PLUGINS)/$(1).c Makefile
	@mkdir -p $$(@D)
	@gcc $$(THEIRS) $$(SYSROOT) -D$(3) -D$(1)_plugin_ep=$(1)_$(2)_plugin_ep -MMD -c $$< -o $$@
	@$$(ONLY_ITS_ENTRY) $$@
endef
$(eval $(call VARIANT,ndef,slix,NDEF_PROTO=NDEF_PROTO_SLIX))
$(eval $(call VARIANT,ndef,t4t,NDEF_PROTO=NDEF_PROTO_T4T))
$(eval $(call VARIANT,ndef,ul,NDEF_PROTO=NDEF_PROTO_UL))
$(eval $(call VARIANT,saflok,ul,SL_PROTO=SL_PROTO_UL))

# From where the pulses begin, these two drivers are about a timer, whose registers are not here.
.PRECIOUS: $(OBJECTS)/cc1101/%.c
$(OBJECTS)/cc1101/%.c: $(MOMENTUM)/%.c Makefile
	@mkdir -p $(@D)
	@sed -e '/^volatile uint32_t furi_hal_subghz_capture_delta_duration/,$$d' \
		-e '/^static void subghz_device_cc1101_ext_capture_ISR/,$$d' $< > $@

$(OBJECTS)/cc1101/%.o: $(OBJECTS)/cc1101/%.c
	@gcc -Ishim/cc1101 $(THEIRS) -ffile-prefix-map=$(OBJECTS)/cc1101/= $(SYSROOT) -I$(MOMENTUM)/$(*D) \
		-I$(MOMENTUM)/lib/drivers -MMD -c $< -o $@

# It finds the real keys beside it before the shim's. Read from a pipe it has no folder.
$(OBJECTS)/theirs/applications/services/input/input_settings.o: $(MOMENTUM)/applications/services/input/input_settings.c Makefile
	@mkdir -p $(@D)
	@gcc $(THEIRS) $(SYSROOT) -iquote shim/input -iquote $(<D) -MMD -MF $(@:.o=.d) -x c -c - -o $@ < $<

# The code that reads and writes a file of settings in the middle of something else. `whole` is a function, or a block, from
# its first line to the brace that closes it.
whole = -e '/^$(1)/,/^$(2)}/p'
$(OBJECTS)/ours/src/old_settings.o: $(OBJECTS)/old_settings/cut.h
$(OBJECTS)/old_settings/cut.h: $(addprefix $(MOMENTUM)/, applications/services/notification/notification_app.c \
	applications/main/bad_usb/bad_usb_app_i.h applications/main/bad_usb/bad_usb_app.c applications/system/hid_app/hid.c \
	applications/main/momentum_app/momentum_app.c targets/f7/furi_hal/furi_hal_version.c) Makefile
	@mkdir -p $(@D)
	@{ sed -n $(call whole,static bool notification_load_settings) $(call whole,static bool notification_save_settings) \
			$(word 1, $^); \
		echo 'static void notification_first_settings(NotificationApp* app) {'; \
		sed -n '/^    app->settings\./p' $(word 1, $^); \
		echo '}'; \
		sed -n '/^#define BAD_USB_APP_/p' $(word 2, $^); \
		sed -n -e '/^#define BAD_USB_SETTINGS/p' $(call whole,static void bad_usb_load_settings) \
			$(call whole,static void bad_usb_save_settings) $(word 3, $^); \
		sed -n -e '/^#define HID_BT_CFG/p' $(call whole,static void bt_hid_load_cfg) \
			$(call whole,void bt_hid_save_cfg) $(word 4, $^); \
		echo 'static void momentum_app_save(MomentumApp* app) {'; \
		sed -n $(call whole,    if(app->save_subghz),    ) $(call whole,    if(app->save_name),    ) $(word 5, $^); \
		echo '}'; \
		echo 'static void momentum_app_load(MomentumApp* app) {'; \
		echo '    FlipperFormat* file = flipper_format_file_alloc(app->storage);'; \
		sed -n '/^    if(.*file_open_existing(file, "[^"]*extend_range.txt")/,/^    }/p' $(word 5, $^); \
		echo '    flipper_format_free(file);'; \
		echo '}'; \
		sed -n $(call whole,void furi_hal_version_set_name) $(word 6, $^); } > $@

$(HOME_SCREEN:%.c=$(OBJECTS)/theirs/%.o): THEIRS += -include shim/home.h

# It divides by zero when no animation may play. C does not say what comes out, but the program of the release does, and
# src/packs.c does the same.
$(OBJECTS)/theirs/applications/services/desktop/animations/animation_manager.o: \
	THEIRS += -fno-sanitize=integer-divide-by-zero -fno-isolate-erroneous-paths-dereference

# It mixes the start of a cipher with ARM instructions. The shim's cipher does not look at it.
$(OBJECTS)/theirs/lib/subghz/subghz_keystore.o: THEIRS += -Dasm= '-Dvolatile(...)='

# On the Flipper, a header of the radio brings furi.h before it is needed.
$(OBJECTS)/theirs/lib/subghz/subghz_file_encoder_worker.o: THEIRS += -include furi.h
$(OBJECTS)/theirs/applications/services/notification/notification_messages_notes.o: THEIRS += -include furi.h

# One uses a variable that never changes where C wants a constant, and the other has functions that nobody calls for the card
# that it is compiled for. gcc takes the first and leaves the second out only when it optimizes.
$(VARIANTS:%=$(OBJECTS)/variants/%.o): THEIRS += -O1

# A Flipper is built without the checks of the strings, and one plugin asks for more letters than a number has.
$(OBJECTS)/theirs/furi/core/string.o: THEIRS += -DNDEBUG

# Bad KB has a profile of its own with the same name.
$(OBJECTS)/theirs/applications/system/hid_app/helpers/ble_hid_ext_profile.o: \
	THEIRS += -Dble_profile_hid_ext=ble_profile_hid_remote

# The parities of a Pyramid card come from memory that is not part of the card, and change from run to run (see the README).
# This is the only file that we correct, so that the card has the parities it is meant to have.
PYRAMID := lib/lfrfid/protocols/protocol_pyramid
$(OBJECTS)/corrected/$(PYRAMID).c: $(MOMENTUM)/$(PYRAMID).c Makefile
	@mkdir -p $(@D)
	@sed -e 's|^    int x;$$|    int x = 0;|' \
		-e 's|source + length / 2|(uint8_t[]){source[1] << 4 \| source[2] >> 4, source[2] << 4}|' $< > $@
	@test $$(diff $< $@ | grep -c '^>') = 2

$(OBJECTS)/theirs/$(PYRAMID).o: $(OBJECTS)/corrected/$(PYRAMID).c
	@mkdir -p $(@D)
	@gcc $(THEIRS) $(SYSROOT) -I$(MOMENTUM)/$(dir $(PYRAMID)) -MMD -c $< -o $@

# It includes all of the app, by a path from where it lies. A copy that lies elsewhere finds the shim's.
LAST_SETTINGS := applications/main/subghz/subghz_last_settings
$(OBJECTS)/theirs/$(LAST_SETTINGS).o: $(MOMENTUM)/$(LAST_SETTINGS).c Makefile
	@mkdir -p $(@D) $(OBJECTS)/moved
	@cp $< $(OBJECTS)/moved/subghz_last_settings.c
	@gcc $(THEIRS) $(SYSROOT) -Ishim/subghz -I$(MOMENTUM)/$(dir $(LAST_SETTINGS)) -MMD \
		-c $(OBJECTS)/moved/subghz_last_settings.c -o $@

$(OBJECTS)/theirs/lib/subghz/devices/cc1101_configs.o: THEIRS += -I$(MOMENTUM)/lib/drivers
$(OBJECTS)/ours/src/subghz_engine.o: OURS += -I$(MOMENTUM)/$(dir $(LAST_SETTINGS))

# The command line and the messages, with Momentum's own storage service, FatFs and command threads. The other areas have
# stand-ins with the same names, so all but one name of this part stays inside of it.
CONSOLE_INCLUDES := -Iconsole/include -I$(OBJECTS)/messages \
	$(addprefix -I$(MOMENTUM)/, lib/nanopb lib/fatfs targets/f7/fatfs targets/f7 targets/f7/inc lib/drivers lib/momentum \
	lib/flipper_application lib/update_util)

MESSAGES := flipper application desktop gpio gui property storage system

CONSOLE_SOURCES := \
	furi/core/log.c furi/core/pubsub.c lib/print/printf_tiny.c lib/print/wrappers.c lib/datetime/datetime.c \
	lib/fatfs/diskio.c lib/fatfs/ff.c lib/fatfs/ff_gen_drv.c lib/fatfs/option/unicode.c \
	targets/f7/fatfs/fatfs.c targets/f7/fatfs/user_diskio.c targets/f7/furi_hal/furi_hal_info.c \
	lib/nanopb/pb_common.c lib/nanopb/pb_decode.c lib/nanopb/pb_encode.c \
	lib/toolbox/args.c lib/toolbox/dir_walk.c lib/toolbox/md5_calc.c lib/toolbox/path.c lib/toolbox/property.c \
	lib/toolbox/stream/file_stream.c lib/toolbox/stream/stream.c \
	lib/toolbox/cli/cli_ansi.c lib/toolbox/cli/cli_command.c lib/toolbox/cli/cli_registry.c \
	lib/toolbox/cli/shell/cli_shell.c lib/toolbox/cli/shell/cli_shell_completions.c \
	lib/toolbox/cli/shell/cli_shell_line.c \
	applications/services/cli/cli_main_commands.c applications/services/cli/cli_main_shell.c \
	applications/services/input/input_cli.c applications/services/power/power_cli.c \
	applications/services/rpc/rpc.c applications/services/rpc/rpc_cli.c applications/services/rpc/rpc_property.c \
	applications/services/rpc/rpc_storage.c applications/services/rpc/rpc_system.c \
	applications/services/storage/filesystem_api.c applications/services/storage/storage_cli.c \
	applications/services/storage/storage_external_api.c applications/services/storage/storage_glue.c \
	applications/services/storage/storage_internal_api.c applications/services/storage/storage_processing.c \
	applications/services/storage/storage_sd_api.c applications/services/storage/storages/storage_ext.c

# The commands of the areas. What they talk to is in console/areas.c.
CONSOLE_SOURCES += \
	applications/services/cli/cli_command_gpio.c applications/services/cli/commands/buzzer.c \
	applications/services/crypto/crypto_cli.c applications/services/loader/loader_cli.c \
	applications/services/bt/bt_cli.c applications/system/updater/cli/updater_cli.c \
	applications/main/onewire/onewire_cli.c applications/main/ibutton/ibutton_cli.c \
	applications/main/lfrfid/lfrfid_cli.c applications/main/infrared/infrared_cli.c \
	$(addprefix applications/main/nfc/cli/, nfc_cli.c nfc_cli_commands.c nfc_cli_command_processor.c) \
	$(addprefix applications/main/nfc/cli/commands/, nfc_cli_command_emulate.c nfc_cli_command_field.c \
	nfc_cli_command_scanner.c helpers/nfc_cli_format.c helpers/nfc_cli_protocol_parser.c helpers/nfc_cli_scanner.c \
	mfu/nfc_cli_command_mfu.c mfu/nfc_cli_action_info.c mfu/nfc_cli_action_rdbl.c mfu/nfc_cli_action_wrbl.c \
	raw/nfc_cli_command_raw.c apdu/nfc_cli_command_apdu.c dump/nfc_cli_command_dump.c \
	$(foreach kind, iso14443_3a iso14443_3b felica iso15693_3, raw/protocol_handlers/$(kind)/nfc_cli_raw_$(kind).c) \
	$(foreach kind, iso14443_4a iso14443_4b iso15693_3, apdu/protocol_handlers/$(kind)/nfc_cli_apdu_$(kind).c) \
	$(foreach kind, iso14443_3a mf_ultralight, dump/protocols/$(kind)/nfc_cli_dump_$(kind).c)) \
	$(addprefix applications/main/nfc/helpers/protocol_support/, mf_ultralight/mf_ultralight_render.c \
	iso14443_3a/iso14443_3a_render.c) applications/services/notification/notification_messages_notes.c \
	lib/flipper_format/flipper_format.c lib/flipper_format/flipper_format_stream.c \
	lib/toolbox/stream/buffered_file_stream.c lib/toolbox/stream/string_stream.c lib/toolbox/stream/stream_cache.c \
	lib/lfrfid/lfrfid_raw_file.c lib/nfc/nfc_device.c lib/nfc/nfc_device_i.c \
	lib/infrared/signal/infrared_brute_force.c lib/toolbox/strint.c

SUBGHZ_OBJECTS := $(patsubst %, $(OBJECTS)/console/subghz/%.o, subghz_cli helpers/subghz_chat)

CONSOLE_OBJECTS := $(patsubst console/%.c, $(OBJECTS)/console/ours/%.o, $(wildcard console/*.c)) \
	$(patsubst %.c, $(OBJECTS)/console/theirs/%.o, $(CONSOLE_SOURCES)) \
	$(MESSAGES:%=$(OBJECTS)/console/messages/%.o) $(OBJECTS)/console/power_info.o \
	$(SUBGHZ_OBJECTS)

$(OBJECTS)/console.o: $(CONSOLE_OBJECTS) shim/symbols.txt console/symbols.txt
	@ld -r --force-group-allocation -m elf_i386 $(CONSOLE_OBJECTS) -o $(OBJECTS)/console-parts.o
	@objcopy --redefine-syms=shim/symbols.txt --redefine-syms=console/symbols.txt $(OBJECTS)/console-parts.o
	@ld -r -m elf_i386 $(OBJECTS)/console-parts.o -o $@
	@objcopy --keep-global-symbol=answer_console $@

$(OBJECTS)/messages/done: $(wildcard $(MOMENTUM)/assets/protobuf/*)
	@mkdir -p $(@D)
	@$(FOLDER)/python/bin/python $(MOMENTUM)/lib/nanopb/generator/nanopb_generator.py -q \
		-I$(MOMENTUM)/assets/protobuf -D$(@D) $(MESSAGES:%=$(MOMENTUM)/assets/protobuf/%.proto)
	@touch $@

$(CONSOLE_OBJECTS): $(OBJECTS)/messages/done

# Where memory starts, which the storage service compares its pointers with.
CONSOLE_THEIRS := $(CONSOLE_INCLUDES) $(THEIRS) -DSRV_CLI -DSRAM_BASE=0 -DPB_ENABLE_MALLOC

$(OBJECTS)/console/ours/%.o: console/%.c Makefile
	@mkdir -p $(@D)
	@gcc $(CONSOLE_INCLUDES) $(OURS) $(SYSROOT) -MMD -c $< -o $@

# They include all of the app, by a path from where they lie. The copies find ours.
SUBGHZ := $(MOMENTUM)/applications/main/subghz
$(OBJECTS)/console/subghz/copied: console/subghz_i.h $(wildcard $(SUBGHZ)/subghz_cli.? $(SUBGHZ)/helpers/subghz_chat.?)
	@mkdir -p $(@D)/helpers
	@cp console/subghz_i.h $(SUBGHZ)/subghz_cli.[ch] $(@D)
	@cp $(SUBGHZ)/helpers/subghz_chat.[ch] $(@D)/helpers
	@touch $@

$(SUBGHZ_OBJECTS): %.o: $(OBJECTS)/console/subghz/copied Makefile
	@gcc $(CONSOLE_THEIRS) $(SYSROOT) -MMD -c $(@:.o=.c) -o $@

$(OBJECTS)/console/theirs/%.o: $(MOMENTUM)/%.c Makefile
	@mkdir -p $(@D)
	@gcc $(CONSOLE_THEIRS) $(SYSROOT) -MMD -c $< -o $@

# These find the real headers of Furi beside them before the shim. Read from a pipe they have no folder.
$(OBJECTS)/console/theirs/furi/core/%.o: $(MOMENTUM)/furi/core/%.c Makefile
	@mkdir -p $(@D)
	@gcc $(CONSOLE_THEIRS) $(SYSROOT) -iquote shim/furi/core -iquote $(MOMENTUM)/furi/core -x c -c - -o $@ < $<

$(MESSAGES:%=$(OBJECTS)/console/messages/%.o): $(OBJECTS)/console/messages/%.o: $(OBJECTS)/messages/done Makefile
	@mkdir -p $(@D)
	@gcc $(CONSOLE_THEIRS) $(SYSROOT) -MMD -c $(OBJECTS)/messages/$*.pb.c -o $@

# Only the two functions at its end, which say what is known of the battery. The rest of the file is the chip.
$(OBJECTS)/console/power_info.o: $(MOMENTUM)/targets/f7/furi_hal/furi_hal_power.c Makefile
	@mkdir -p $(@D)
	@{ echo '#include "power_info.h"'; sed -n '/^void furi_hal_power_info_get/,$$p' $<; } > $(@:.o=.c)
	@gcc $(CONSOLE_THEIRS) $(SYSROOT) -MMD -c $(@:.o=.c) -o $@

-include $(OUR_OBJECTS:.o=.d) $(THEIR_OBJECTS:.o=.d) \
	$(foreach radio, $(RADIOS), $($(radio)_PARTS:.o=.d) $(OBJECTS)/ours/src/$(radio).d) \
	$(CONSOLE_OBJECTS:.o=.d)
