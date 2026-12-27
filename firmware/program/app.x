/* How an app is linked: what it runs and reads from _code on, and what it writes from _data on. The two are far apart here,
   and next to each other in memory. `cargo apps` and `oxi app build` find every
   address, and put them where they go.

   The stack comes first in the data. So when it is full it runs into what the app may not write, and not into its data. */
SECTIONS
{
  .head _code : { KEEP(*(.head)) }
  .text : { *(.text .text.*) }
  .rodata : { *(.rodata .rodata.*) . = ALIGN(8); }

  .stack _data (NOLOAD) : { KEEP(*(.bss.app_stack)) . = ALIGN(8); }
  .desk (NOLOAD) : { KEEP(*(.bss.app_desk)) . = ALIGN(8); }
  .data : { *(.data .data.*) . = ALIGN(8); }
  .bss (NOLOAD) : { *(.bss .bss.* COMMON) . = ALIGN(8); }

  /* Only for the packer. */
  .card 0 (INFO) : { KEEP(*(.app_card)) }
  .notice 0 (INFO) : { KEEP(*(.app_notice)) }
  .files 0 (INFO) : { KEEP(*(.app_files)) }
  /* Nobody unwinds a stack here. */
  /DISCARD/ : { *(.ARM.exidx .ARM.exidx.*) *(.ARM.extab .ARM.extab.*) }
}
ENTRY(app_begins)
