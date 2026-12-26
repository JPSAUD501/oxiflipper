/* The first six pages of the flash, without the 16 bytes of the mark that `cargo bundle` puts at their end. The updater
   is loaded to the start of the RAM and can have 128 KB, so what this program needs itself comes after it. */
MEMORY
{
  FLASH : ORIGIN = 0x08000000, LENGTH = 24K - 16
  RAM   : ORIGIN = 0x20020000, LENGTH = 64K
}
