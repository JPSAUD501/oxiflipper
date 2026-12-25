/* For a program that is only measured and never runs. It starts where the real one does, and has room for all that is too
   much. */
MEMORY
{
  FLASH : ORIGIN = 0x08000000, LENGTH = 16M
  RAM   : ORIGIN = 0x20000000, LENGTH = 16M
}
