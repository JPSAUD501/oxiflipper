/* How a piece is linked: with everything that has to be in memory in one piece, as if it started at _base, which is 0. The
   tool that makes it writes the name of the piece for NAME, and finds every address of the piece in it. What the firmware
   has is at its place in the flash. */
SECTIONS
{
  .head _base : { KEEP(*(".rodata.NAME")) }
  /* First what is only called when something is wrong. A panic is where one of these was called from. */
  .text : { *(.text.unlikely .text.unlikely.*) _cold_end = .; *(.text .text.*) }
  .rodata : { *(.rodata .rodata.*) }
  /* Nothing may be here: what a piece writes down for the next time would be gone by then. */
  .written : { *(.data .data.* .bss .bss.* COMMON .uninit .uninit.* .shared .beside .beyond) }
  /* Nobody unwinds a stack here. And what only a probe reads is in the file of the firmware, also the words of a piece. */
  /DISCARD/ : { *(.ARM.exidx .ARM.exidx.*) *(.ARM.extab .ARM.extab.*) *(.defmt .defmt.*) }
}
ENTRY("NAME")
/* Of a piece, or of a part that was cut out like one. */
ASSERT(SIZEOF(.head) == 12 || SIZEOF(.head) == 24, "the head is not where the firmware looks for it")
