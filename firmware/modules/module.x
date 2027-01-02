/* How a part is linked: with everything that has to be in memory in one piece, as if it started at _base, which is 0. The
   tool that packs it writes the name of the part for NAME, finds every address in it and writes down where it is, and the
   loader corrects them. Then the tool links it somewhere else too, to see that this gives the same. */
SECTIONS
{
  .head _base : { KEEP(*(".rodata.NAME.mod")) }
  /* First what is only called when something is wrong. A panic is where one of these was called from. */
  .text : { *(.text.unlikely .text.unlikely.*) _cold_end = .; *(.text .text.*) }
  .rodata : { *(.rodata .rodata.*) }
  .data : { *(.data .data.*) . = ALIGN(8); }
  .bss (NOLOAD) : { *(.bss .bss.* COMMON) . = ALIGN(8); }
  /* Nobody unwinds a stack here. */
  /DISCARD/ : { *(.ARM.exidx .ARM.exidx.*) *(.ARM.extab .ARM.extab.*) }
}
ENTRY("NAME.mod")
ASSERT(SIZEOF(.head) == 32, "the head is not where the firmware looks for it")
