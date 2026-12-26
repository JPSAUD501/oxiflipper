# SPDX-License-Identifier: GPL-3.0-only
# Builds target/oracle/nfc_tags out of the oracle's Momentum, which fetch.sh gets. record.py calls it.
include Makefile

PLACE := $(OBJECTS)/nfc_tags
SHIM := $(patsubst shim/%.c, $(OBJECTS)/ours/shim/%.o, $(wildcard shim/*.c))

.PHONY: nfc_tags
nfc_tags: $(FOLDER)/nfc_tags

# Most of the oracle's Momentum is never called here, so nothing has to be behind what it calls.
$(FOLDER)/nfc_tags: $(PLACE)/nfc_tags.o $(SHIM) $(OBJECTS)/momentum.o
	@gcc -m32 -static $(LIBRARIES) $^ -o $@ -lm -Wl,--unresolved-symbols=ignore-all

$(PLACE)/nfc_tags.o: ../codes/nfc_tags/nfc_tags.c $(PLACE)/cut.h ../codes/nfc_tags/Makefile
	@gcc -I$(PLACE) $(THEIRS) $(SYSROOT) -c $< -o $@
