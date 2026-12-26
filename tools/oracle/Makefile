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
	targets/f7/furi_hal applications/services applications lib/ble_profile lib/libusb_stm32/inc \
	targets/f7/ble_glue applications/system/findmy lib/stm32wb_copro/wpan \
	lib/stm32wb_copro/wpan/interface/patterns/ble_thread/tl)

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

NEEDS_A_RADIO := %/nxp_native_command.c %_poller.c %_poller_i.c %_poller_sync.c %_listener.c %_listener_i.c

MOMENTUM_SOURCES := \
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
	lib/toolbox/float_tools.c lib/toolbox/hex.c lib/toolbox/strint.c \
	lib/toolbox/manchester_decoder.c lib/toolbox/manchester_encoder.c \
	lib/toolbox/protocols/protocol_dict.c lib/bit_lib/bit_lib.c \
	lib/subghz/environment.c lib/subghz/receiver.c lib/subghz/registry.c lib/subghz/subghz_keystore.c \
	lib/subghz/transmitter.c lib/subghz/subghz_setting.c lib/subghz/devices/cc1101_configs.c \
	applications/main/subghz/subghz_last_settings.c \
	$(patsubst %, applications/main/subghz/helpers/%.c, subghz_gen_info subghz_txrx_create_protocol_key) \
	lib/lfrfid/lfrfid_dict_file.c lib/lfrfid/tools/fsk_demod.c lib/lfrfid/tools/fsk_ocs.c lib/lfrfid/tools/iso_3166.c \
	lib/lfrfid/lfrfid_raw_file.c lib/lfrfid/tools/em4305.c lib/lfrfid/tools/t5577.c lib/lfrfid/tools/varint_pair.c \
	lib/toolbox/varint.c \
	lib/nfc/nfc_device.c lib/nfc/nfc_device_i.c lib/nfc/protocols/nfc_device_defs.c lib/nfc/protocols/nfc_protocol.c \
	lib/toolbox/bit_buffer.c lib/toolbox/simple_array.c \
	applications/main/subghz/helpers/minmea.c applications/main/subghz/helpers/subghz_gps.c \
	applications/services/expansion/expansion_settings.c applications/services/expansion/expansion_worker.c \
	applications/main/u2f/u2f.c applications/main/u2f/u2f_data.c applications/main/u2f/u2f_hid.c \
	targets/f7/furi_hal/furi_hal_usb_u2f.c \
	$(patsubst %, lib/mbedtls/library/%.c, aes asn1parse asn1write bignum bignum_core constant_time des ecdsa ecp \
	ecp_curves md md5 platform_util sha1 sha256) \
	$(patsubst $(MOMENTUM)/%, %, $(filter-out $(NEEDS_A_RADIO), $(wildcard $(addprefix $(MOMENTUM)/, \
	lib/toolbox/stream/*.c \
	lib/flipper_format/*.c \
	lib/lfrfid/protocols/*.c \
	lib/nfc/helpers/*.c lib/nfc/protocols/*/*.c \
	lib/subghz/blocks/*.c lib/subghz/protocols/*.c \
	lib/infrared/encoder_decoder/*.c lib/infrared/encoder_decoder/*/*.c lib/infrared/signal/infrared_signal.c))))

# Readers and cards, and the drivers of the radios, each with a radio of our own in the file of its name. A piece has only
# the doors in its `_DOORS`, and without them one, `answer_` and its name, so that another radio can be beside this one.
RADIOS := nfc_base nfc_cards nfc_chip nfc_felica nfc_ultralight cc1101
nfc_base_DOORS := nfc_base nfc_desfire
doors = $(or $($(1)_DOORS),$(1))
both_sides = $(patsubst $(MOMENTUM)/%.c, $(OBJECTS)/theirs/%.o, $(foreach side, poller poller_i listener listener_i, \
	$(wildcard $(MOMENTUM)/lib/nfc/protocols/$(1)/*_$(side).c)))

nfc_base_PARTS := $(OBJECTS)/theirs/lib/nfc/helpers/nxp_native_command.o \
	$(foreach family, iso14443_* mf_desfire emv st25tb, $(call both_sides,$(family)))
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

# The plugins that explain a card have no radio. They are a piece because the settings of the language that they ask for are
# only here.
CARDS := applications/main/nfc/plugins/supported_cards
nfc_cards_PARTS := $(patsubst %, $(OBJECTS)/theirs/%.o, lib/datetime/datetime applications/services/locale/locale \
	applications/main/nfc/helpers/nfc_emv_parser $(addprefix $(CARDS)/, aic all_in_one clipper itso mykey myki opal \
	sonicare trt ventra))
$(nfc_cards_PARTS): THEIRS += $(addprefix -I$(MOMENTUM)/lib/, flipper_application bit_lib datetime)
$(OBJECTS)/ours/src/nfc_cards.o: OURS += $(addprefix -I$(MOMENTUM)/lib/, flipper_application datetime)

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

OUR_OBJECTS := $(patsubst %.c, $(OBJECTS)/ours/%.o, \
	$(filter-out $(foreach radio, $(RADIOS), $(patsubst %, src/%.c, $(call doors,$(radio)))), $(wildcard src/*.c shim/*.c)))
THEIR_OBJECTS := $(patsubst %.c, $(OBJECTS)/theirs/%.o, $(MOMENTUM_SOURCES))

.PHONY: record
$(FOLDER)/oracle: $(OUR_OBJECTS) $(OBJECTS)/momentum.o $(RADIOS:%=$(OBJECTS)/%.o)
	@gcc -m32 -static $(LIBRARIES) $^ -o $@ -lm

record: $(FOLDER)/oracle
	+cargo run --quiet --locked --package oxiflipper-recorder -- $(AREAS)

# One seam between Momentum and the PC: the names in symbols.txt go to the shim, and the rest of libc is the real one.
$(OBJECTS)/momentum.o: $(THEIR_OBJECTS) shim/symbols.txt
	@ld -r -m elf_i386 $(THEIR_OBJECTS) -o $@
	@objcopy --redefine-syms=shim/symbols.txt $@

.SECONDEXPANSION:
$(RADIOS:%=$(OBJECTS)/%.o): $(OBJECTS)/%.o: $$(addprefix $(OBJECTS)/ours/src/, $$(addsuffix .o, $$(call doors,$$*))) \
		$$($$*_PARTS) shim/symbols.txt
	@ld -r --force-group-allocation -m elf_i386 $(filter %.o, $^) -o $@
	@objcopy --redefine-syms=shim/symbols.txt $(addprefix --keep-global-symbol=answer_, $(call doors,$*)) $@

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

# From where the pulses begin, these two drivers are about a timer, whose registers are not here.
.PRECIOUS: $(OBJECTS)/cc1101/%.c
$(OBJECTS)/cc1101/%.c: $(MOMENTUM)/%.c Makefile
	@mkdir -p $(@D)
	@sed -e '/^volatile uint32_t furi_hal_subghz_capture_delta_duration/,$$d' \
		-e '/^static void subghz_device_cc1101_ext_capture_ISR/,$$d' $< > $@

$(OBJECTS)/cc1101/%.o: $(OBJECTS)/cc1101/%.c
	@gcc -Ishim/cc1101 $(THEIRS) -ffile-prefix-map=$(OBJECTS)/cc1101/= $(SYSROOT) -I$(MOMENTUM)/$(*D) \
		-I$(MOMENTUM)/lib/drivers -MMD -c $< -o $@

# It mixes the start of a cipher with ARM instructions. The shim's cipher does not look at it.
$(OBJECTS)/theirs/lib/subghz/subghz_keystore.o: THEIRS += -Dasm= '-Dvolatile(...)='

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

-include $(OUR_OBJECTS:.o=.d) $(THEIR_OBJECTS:.o=.d) $(foreach radio, $(RADIOS), $($(radio)_PARTS:.o=.d) \
	$(patsubst %, $(OBJECTS)/ours/src/%.d, $(call doors,$(radio))))
