/* The first 192 KB of memory, because the radio stack holds a part of the rest. The 16 KB at the top are for the stack, and
   what is between is for `alloc`. */
ENTRY(_start)
SECTIONS {
  . = 0x08000000;
  .vectors : { LONG(0x20030000) KEEP(*(.vectors)) }
  .text : { *(.text*) *(.rodata*) }
  .data 0x20000000 : { *(.data*) *(.bss*) . = ALIGN(8); HEAP_START = .; }
  HEAP_END = 0x2002C000;
  /DISCARD/ : { *(.ARM*) }
}
