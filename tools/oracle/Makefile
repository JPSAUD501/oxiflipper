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
	lib/infrared/encoder_decoder lib/infrared/worker lib/lfrfid lib/subghz targets/furi_hal_include targets/f7/furi_hal \
	applications/services lib/ble_profile lib/libusb_stm32/inc targets/f7/ble_glue)

# An error at an index, a shift or a cast that C does not define is written down in the answer (see src/main.c).
CHECKS := -fsanitize=bounds,shift-exponent,integer-divide-by-zero,float-cast-overflow

FLAGS := -std=gnu2x -O2 -g $(ABI) -include shim/newlib.h -D_GNU_SOURCE '-DM_MEMORY_FULL(x)=abort()' $(INCLUDES)
OURS := $(FLAGS) -Wall -Wextra -Werror
THEIRS := $(FLAGS) $(CHECKS) -w -ftrivial-auto-var-init=pattern -ffile-prefix-map=$(MOMENTUM)/=

ifneq ($(LIBC32),)
SYSROOT := -nostdinc -isystem $(GCC)/include -isystem $(LIBC32)/usr/include \
	-isystem $(LIBC32)/usr/include/x86_64-linux-gnu
LIBRARIES := -B$(LIBC32)/usr/lib32 -L$(LIBC32)/usr/lib32 -B$(LIBC32)/$(GCC)/32 -L$(LIBC32)/$(GCC)/32
endif

MOMENTUM_SOURCES := \
	furi/core/string.c \
	applications/main/bad_usb/helpers/bad_usb_hid.c applications/main/bad_usb/helpers/ble_hid_ext_profile.c \
	applications/main/bad_usb/helpers/ducky_script.c applications/main/bad_usb/helpers/ducky_script_commands.c \
	applications/main/bad_usb/helpers/ducky_script_keycodes.c \
	targets/f7/furi_hal/furi_hal_usb_hid.c lib/ble_profile/extra_profiles/hid_profile.c \
	lib/print/printf_tiny.c lib/print/wrappers.c \
	lib/toolbox/float_tools.c lib/toolbox/hex.c lib/toolbox/strint.c \
	lib/toolbox/manchester_decoder.c lib/toolbox/manchester_encoder.c \
	lib/toolbox/protocols/protocol_dict.c lib/bit_lib/bit_lib.c \
	lib/subghz/environment.c lib/subghz/receiver.c lib/subghz/registry.c lib/subghz/subghz_keystore.c \
	lib/subghz/transmitter.c \
	lib/lfrfid/lfrfid_dict_file.c lib/lfrfid/tools/fsk_demod.c lib/lfrfid/tools/fsk_ocs.c lib/lfrfid/tools/iso_3166.c \
	$(patsubst $(MOMENTUM)/%, %, $(wildcard $(addprefix $(MOMENTUM)/, \
	lib/toolbox/stream/*.c \
	lib/flipper_format/*.c \
	lib/lfrfid/protocols/*.c \
	lib/subghz/blocks/*.c lib/subghz/protocols/*.c \
	lib/infrared/encoder_decoder/*.c lib/infrared/encoder_decoder/*/*.c lib/infrared/signal/infrared_signal.c)))

OUR_OBJECTS := $(patsubst %.c, $(OBJECTS)/ours/%.o, $(wildcard src/*.c shim/*.c))
THEIR_OBJECTS := $(patsubst %.c, $(OBJECTS)/theirs/%.o, $(MOMENTUM_SOURCES))

.PHONY: record
$(FOLDER)/oracle: $(OUR_OBJECTS) $(OBJECTS)/momentum.o
	@gcc -m32 -static $(LIBRARIES) $^ -o $@ -lm

record: $(FOLDER)/oracle
	+cargo run --quiet --locked --package oxiflipper-recorder -- $(AREAS)

# One seam between Momentum and the PC: the names in symbols.txt go to the shim, and the rest of libc is the real one.
$(OBJECTS)/momentum.o: $(THEIR_OBJECTS) shim/symbols.txt
	@ld -r -m elf_i386 $(THEIR_OBJECTS) -o $@
	@objcopy --redefine-syms=shim/symbols.txt $@

$(OBJECTS)/ours/%.o: %.c Makefile
	@mkdir -p $(@D)
	@gcc $(OURS) $(SYSROOT) -MMD -c $< -o $@

$(OBJECTS)/theirs/%.o: $(MOMENTUM)/%.c Makefile
	@mkdir -p $(@D)
	@gcc $(THEIRS) $(SYSROOT) -MMD -c $< -o $@

# It mixes the start of a cipher with ARM instructions. The shim's cipher does not look at it.
$(OBJECTS)/theirs/lib/subghz/subghz_keystore.o: THEIRS += -Dasm= '-Dvolatile(...)='

-include $(OUR_OBJECTS:.o=.d) $(THEIR_OBJECTS:.o=.d)
