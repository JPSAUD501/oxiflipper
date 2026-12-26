# SPDX-License-Identifier: GPL-3.0-only
# Builds target/mjs/mjs. Run ../oracle/fetch.sh once before.

FOLDER := ../../target/mjs
ORACLE := ../../target/oracle
MOMENTUM := $(ORACLE)/momentum
LIBC32 := $(wildcard $(ORACLE)/libc32)
GCC := $(shell gcc -print-file-name=.)

# How the Flipper sees C, as in ../oracle/Makefile.
ABI := -m32 -msse2 -mfpmath=sse -funsigned-char -fshort-enums -fsingle-precision-constant -fno-math-errno
# Ubuntu checks the bounds of a printf with another function, which the linker would not give to printf_tiny below.
FLAGS := -std=gnu2x -O2 -g $(ABI) -D_GNU_SOURCE -U_FORTIFY_SOURCE -D_FORTIFY_SOURCE=0 -include shim/furi.h -Ishim \
	$(addprefix -I$(MOMENTUM)/lib/, mjs print toolbox)

ifneq ($(LIBC32),)
SYSROOT := -nostdinc -isystem $(GCC)/include -isystem $(LIBC32)/usr/include \
	-isystem $(LIBC32)/usr/include/x86_64-linux-gnu
LIBRARIES := -B$(LIBC32)/usr/lib32 -L$(LIBC32)/usr/lib32 -B$(LIBC32)/$(GCC)/32 -L$(LIBC32)/$(GCC)/32
endif

# The file for the Flipper's own system has its place taken by main.c.
SOURCES := $(filter-out %/platform_flipper.c, $(shell find $(MOMENTUM)/lib/mjs -name '*.c')) \
	$(MOMENTUM)/lib/print/printf_tiny.c $(MOMENTUM)/lib/toolbox/strint.c
OBJECTS := $(patsubst $(MOMENTUM)/%.c, $(FOLDER)/objects/%.o, $(SOURCES))

$(FOLDER)/mjs: $(FOLDER)/objects/main.o $(FOLDER)/objects/world.o $(OBJECTS)
	@gcc -m32 -static $(LIBRARIES) -Wl,--wrap,snprintf,--wrap,vsnprintf,--wrap,printf $^ -o $@ -lm

$(FOLDER)/objects/main.o $(FOLDER)/objects/world.o: $(FOLDER)/objects/%.o: %.c host.h shim/furi.h Makefile
	@mkdir -p $(@D)
	@gcc $(FLAGS) -Wall -Wextra -Werror $(SYSROOT) -c $< -o $@

$(FOLDER)/objects/%.o: $(MOMENTUM)/%.c shim/furi.h Makefile
	@mkdir -p $(@D)
	@gcc $(FLAGS) -w $(SYSROOT) -c $< -o $@
