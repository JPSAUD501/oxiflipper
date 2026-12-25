/* The flash has 1 MB, but the radio stack that comes on the Flipper starts at 0x080D7000. Ending here
   makes a firmware that would run into it fail to link. See docs/architecture/hardware.md.

   The 192 KB of RAM are in two parts. What is always there gets the first, with the stack at its end. ARENA is for what
   comes and goes. Three regions of the memory protection can cover it to the byte: see docs/architecture/modules.md. */
MEMORY
{
  FLASH : ORIGIN = 0x08000000, LENGTH = 860K
  RAM   : ORIGIN = 0x20000000, LENGTH = 52K
  ARENA : ORIGIN = 0x2000D000, LENGTH = 140K
}

_arena_start = ORIGIN(ARENA);
_arena_end = ORIGIN(ARENA) + LENGTH(ARENA);

ASSERT(ORIGIN(RAM) + LENGTH(RAM) == ORIGIN(ARENA), "what is always there ends where the arena starts");
