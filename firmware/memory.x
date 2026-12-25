/* The flash has 1 MB, but the radio stack that comes on the Flipper starts at 0x080D7000. A firmware that would run into
   it fails to link. The length leaves 32 KB for the part that starts it, which `cargo bundle` puts before it: then
   build.rs moves the start by as much. See docs/architecture/hardware.md.

   The 192 KB of RAM are in two parts. What is always there gets the first, with the stack at its end. ARENA is for what
   comes and goes. Three regions of the memory protection can cover it to the byte: see docs/architecture/modules.md. */
MEMORY
{
  FLASH : ORIGIN = 0x08000000, LENGTH = 828K
  RAM   : ORIGIN = 0x20000000, LENGTH = 52K
  ARENA : ORIGIN = 0x2000D000, LENGTH = 140K
  /* What both cores see. The second one looks for its first word, and keeps what comes after this, how much depends on
     the radio stack. second_core.rs checks that before it touches it. */
  SHARED : ORIGIN = 0x20030000, LENGTH = 10K
}

SECTIONS
{
  .shared (NOLOAD) : ALIGN(4) { *(.shared) } > SHARED
}
INSERT BEFORE .vector_table;

_arena_start = ORIGIN(ARENA);
_arena_end = ORIGIN(ARENA) + LENGTH(ARENA);

ASSERT(ORIGIN(RAM) + LENGTH(RAM) == ORIGIN(ARENA), "what is always there ends where the arena starts");
