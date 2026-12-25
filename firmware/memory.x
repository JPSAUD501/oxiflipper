/* The flash has 1 MB, but the radio stack that comes on the Flipper starts at 0x080D7000. Ending here
   makes a firmware that would run into it fail to link. See docs/architecture/hardware.md. */
MEMORY
{
  FLASH : ORIGIN = 0x08000000, LENGTH = 860K
  RAM   : ORIGIN = 0x20000000, LENGTH = 192K
  /* What both cores see. The second one looks for its first word, and keeps what comes after this, how much depends on
     the radio stack. second_core.rs checks that before it touches it. */
  SHARED : ORIGIN = 0x20030000, LENGTH = 10K
}
SECTIONS
{
  .shared (NOLOAD) : ALIGN(4) { *(.shared) } > SHARED
}
INSERT BEFORE .vector_table;
