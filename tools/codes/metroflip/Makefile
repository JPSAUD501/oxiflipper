# SPDX-License-Identifier: GPL-3.0-only
# Builds target/oracle/metroflip out of the oracle's Momentum, which has to be built before. From the root:
#     make -C tools/oracle -f ../codes/metroflip/Makefile METROFLIP=/where/it/is metroflip
include Makefile

PLACE := $(OBJECTS)/metroflip
APP := metroflip scenes/desfire scenes/metroflip_scene_save_result api/calypso/calypso_util \
	$(patsubst %, api/calypso/cards/%, intercode opus ravkav) $(patsubst %, api/calypso/transit/%, navigo opus ravkav)
SHIM := $(patsubst shim/%.c, $(OBJECTS)/ours/shim/%.o, $(wildcard shim/*.c))

# The screens are Momentum's here, and not the empty ones of the shim. So are the names of the keys and the lights, which
# the shim's own file of that name leaves out.
APP_FLAGS := -I$(MOMENTUM)/applications/services -I$(METROFLIP) $(addprefix -I$(MOMENTUM)/lib/, flipper_application \
	bit_lib datetime) $(THEIRS) $(SYSROOT) -ffile-prefix-map=$(METROFLIP)/= -ffunction-sections -fdata-sections \
	-fno-builtin-strcpy -include furi_hal_gpio.h -include $(MOMENTUM)/targets/f7/furi_hal/furi_hal_resources.h

.PHONY: metroflip
metroflip: $(FOLDER)/metroflip

# What is called and does nothing here. The rest of the menus and the drawings is never called, so nothing has to be behind
# it. The shim has two functions of the locale too, which are the same.
NOBODY := notification_message widget_add_button_element widget_reset scene_manager_next_scene view_commit_model \
	$(patsubst %, popup_%, disable_timeout enable_timeout set_callback set_context set_header set_icon set_timeout) \
	view_dispatcher_add_view view_dispatcher_switch_to_view view_dispatcher_send_custom_event $(patsubst %, view_set_%_callback, custom draw enter exit input previous) view_set_context
$(FOLDER)/metroflip: $(PLACE)/ours/metroflip.o $(PLACE)/ours/loading.o $(APP:%=$(PLACE)/%.o) $(SHIM) $(OBJECTS)/momentum.o \
		$(OBJECTS)/theirs/lib/datetime/datetime.o $(OBJECTS)/theirs/applications/services/locale/locale.o
	@ld -r -m elf_i386 $(filter-out $(SHIM) $(OBJECTS)/momentum.o, $^) -o $(PLACE)/all.o
	@objcopy --redefine-syms=shim/symbols.txt $(PLACE)/all.o
	@gcc -m32 -static $(LIBRARIES) $(PLACE)/all.o $(SHIM) $(OBJECTS)/momentum.o -o $@ -lm -Wl,--gc-sections \
		-Wl,--wrap=storage_file_open -Wl,--unresolved-symbols=ignore-all $(NOBODY:%=-Wl,--defsym=%=nobody) \
		-Wl,--allow-multiple-definition

$(PLACE)/ours/%.o: ../codes/metroflip/%.c ../codes/metroflip/Makefile
	@mkdir -p $(@D)
	@gcc $(APP_FLAGS) -c $< -o $@

$(PLACE)/%.o: $(METROFLIP)/%.c ../codes/metroflip/Makefile
	@mkdir -p $(@D)
	@gcc $(APP_FLAGS) -c $< -o $@
