/* This is the one place that says where things are in the flash: the build scripts, `Page` of crates/rescue and the trials
   read these lines. The flash has 1 MB, but the radio stack that comes on the Flipper starts at 0x080D7000. What would run
   into the next region fails to link.

   RESIDENT is the part that starts the firmware, and JOURNAL what it has to know after a loss of power. `cargo bundle` puts
   both before the firmware. Without them, as the emulator and a probe have it, build.rs moves the firmware to the start.
   THEME has the letters and icons that the person chose, and STORE what has to outlive a restart and an update. All of this
   is where it is for good: a firmware that had it elsewhere would not find what the one before it kept. See
   docs/architecture/update.md.

   The 192 KB of RAM are in two parts. What is always there gets the first, with the stack at its end. ARENA is for what
   comes and goes. Two regions of the memory protection can cover it to the byte: see docs/architecture/modules.md. Its end
   is also the stack of crash.rs, when nothing else goes on any more.

   The shell holds no area: each has its place in ARENA, the first screen too, and is made there. The shell itself is on
   the stack while it is made, before the first task needs much of it. */
MEMORY
{
  RESIDENT : ORIGIN = 0x08000000, LENGTH = 16K
  JOURNAL : ORIGIN = 0x08004000, LENGTH = 8K
  FLASH : ORIGIN = 0x08006000, LENGTH = 808K
  THEME : ORIGIN = 0x080D0000, LENGTH = 8K
  STORE : ORIGIN = 0x080D2000, LENGTH = 20K
  RAM   : ORIGIN = 0x20000000, LENGTH = 56K
  ARENA : ORIGIN = 0x2000E000, LENGTH = 136K
  /* What both cores see, in two halves. The second one looks for its first word. The radio stack that comes on the Flipper
     keeps what comes after this in each half, and others keep more: see beside.rs. */
  SHARED : ORIGIN = 0x20030000, LENGTH = 18K
  BEYOND : ORIGIN = 0x20038000, LENGTH = 11K
}

SECTIONS
{
  /* The stack of the card, the first thing in the memory: nothing is below that, so one that runs over is a fault. */
  .card_stack (NOLOAD) : ALIGN(8) { _card_stack = .; *(.card_stack) _card_stack_end = .; } > RAM
  .shared (NOLOAD) : ALIGN(4) { *(.shared) } > SHARED
  .beside (NOLOAD) : ALIGN(8) { *(.beside) } > SHARED
  .beyond (NOLOAD) : ALIGN(8) { *(.beyond) } > BEYOND
}
INSERT BEFORE .vector_table;

/* The functions that are marked as cold, which are those that only say that something went wrong. A panic is where one of
   them was called from. After them is what tells this build from all others, which the linker makes of all that is in it.
   Both are for crash.rs. Before them is what it knows of each of its pieces, one after the other. */
SECTIONS
{
  .pieces : ALIGN(4) { _pieces_start = .; *(.rodata.pieces.record.*) _pieces_end = .; } > FLASH
  .cold : ALIGN(4) { _cold_start = .; *(.text.unlikely .text.unlikely.*) . = ALIGN(4); _cold_end = .; } > FLASH
  .build_id : ALIGN(4) { _build_id = .; KEEP(*(.note.gnu.build-id)) } > FLASH
}
INSERT AFTER .text;

_theme_start = ORIGIN(THEME);
_theme_end = ORIGIN(THEME) + LENGTH(THEME);
_store_start = ORIGIN(STORE);
_store_end = ORIGIN(STORE) + LENGTH(STORE);
_arena_start = ORIGIN(ARENA);
_arena_end = ORIGIN(ARENA) + LENGTH(ARENA);

/* What the executor calls at each turn of a task is in tasks.rs. A program without that file, such as an example, gets the
   function of cortex-m-rt that does nothing. */
PROVIDE(_embassy_trace_v2_poll_start = DefaultPreInit);
PROVIDE(_embassy_trace_v2_task_new = DefaultPreInit);
PROVIDE(_embassy_trace_v2_task_end = DefaultPreInit);
PROVIDE(_embassy_trace_v2_task_exec_begin = DefaultPreInit);
PROVIDE(_embassy_trace_v2_task_exec_end = DefaultPreInit);
PROVIDE(_embassy_trace_v2_task_ready_begin = DefaultPreInit);
PROVIDE(_embassy_trace_v2_executor_idle = DefaultPreInit);
PROVIDE(_embassy_trace_v2_idle = DefaultPreInit);
PROVIDE(_embassy_trace_v2_task_name_set = DefaultPreInit);
PROVIDE(_embassy_trace_v2_task_priority_set = DefaultPreInit);
PROVIDE(_embassy_trace_v2_task_deadline_set = DefaultPreInit);

/* Of short.rs. tools/cut writes the table in a program that it gives short calls. */
PROVIDE(_short_calls = 0);

ASSERT(ORIGIN(FLASH) + LENGTH(FLASH) <= _theme_start, "the firmware ends before the pages that it keeps things in");
ASSERT(_theme_end == _store_start && _store_end == 0x080D7000, "and these end where the radio stack starts");
ASSERT(ORIGIN(RAM) + LENGTH(RAM) == _arena_start, "what is always there ends where the arena starts");
