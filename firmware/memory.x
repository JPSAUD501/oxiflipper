/* The flash has 1 MB, but the radio stack that comes on the Flipper starts at 0x080D7000. Ending here
   makes a firmware that would run into it fail to link. See docs/architecture/hardware.md. */
MEMORY
{
  FLASH : ORIGIN = 0x08000000, LENGTH = 860K
  RAM   : ORIGIN = 0x20000000, LENGTH = 192K
}
