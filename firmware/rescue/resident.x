/* RESIDENT is how many bytes ../memory.x gives it, which build.rs writes here. The last 16 are for the mark that
   `cargo bundle` puts at their end. The updater is loaded to the start of the RAM and can have 140 KB, so what this program
   needs itself comes after it. */
MEMORY
{
  FLASH : ORIGIN = 0x08000000, LENGTH = RESIDENT - 16
  RAM   : ORIGIN = 0x20023000, LENGTH = 52K
}
