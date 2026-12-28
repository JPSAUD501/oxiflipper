/* How an app is linked: what it runs and reads from _code on, and what it writes from _data on. The two are far apart here,
   and next to each other in memory. `cargo apps` and `oxi app build` write the name of the app for NAME, find every
   address, and put them where they go. What only another app has is in no package.

   The stack is not here, because it is counted in what this makes. It comes right before the data. So when it is full it
   runs into what the app may not write, and not into its data. */
SECTIONS
{
  .head _code : { _first = .; KEEP(*(.head.NAME)) }
  /* First what is only called when something is wrong. A panic is where one of these was called from. */
  .text : { *(.text.unlikely .text.unlikely.*) _cold_end = .; *(.text .text.*) _text_end = .; }
  .rodata : { *(.rodata .rodata.*) . = ALIGN(8); }

  .desk _data (NOLOAD) : { KEEP(*(.bss.app_desk)) . = ALIGN(8); }
  .data : { *(.data .data.*) . = ALIGN(8); }
  .room (NOLOAD) : { *(.bss.app_room) . = ALIGN(8); }
  .bss (NOLOAD) : { *(.bss .bss.* COMMON) . = ALIGN(8); }

  /* Only for the packer. */
  .card 0 (INFO) : { KEEP(*(.app_card.NAME)) }
  .notice 0 (INFO) : { KEEP(*(.app_notice.NAME)) }
  .files 0 (INFO) : { KEEP(*(.app_files.NAME)) }
  /* Those of all others, and what is only for a debugger. Nobody unwinds a stack here. */
  /DISCARD/ : { *(.app_card.*) *(.app_notice.*) *(.app_files.*) *(.debug_*) *(.ARM.exidx .ARM.exidx.*) *(.ARM.extab .ARM.extab.*) }
}
ENTRY("NAME.app")
