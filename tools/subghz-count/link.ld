/* The top of the memory that the program has for itself, and where it starts. */
ENTRY(_start)
SECTIONS {
  . = 0x08000000;
  .vectors : { LONG(0x20020000) KEEP(*(.vectors)) }
  .text : { *(.text*) *(.rodata*) }
  .data 0x20000000 : { *(.data*) *(.bss*) }
  /DISCARD/ : { *(.ARM*) }
}
