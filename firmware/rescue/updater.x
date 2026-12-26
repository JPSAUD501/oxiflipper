/* All of it runs from RAM, at the place where every firmware for the Flipper starts an updater. Its mark comes after it.
   The rest is for its work, 54 KB, and its stack. The last 10 KB are those that both cores share, as upstream has them:
   the second core does not run now. */
MEMORY
{
  FLASH : ORIGIN = 0x20000000, LENGTH = 118K - 16
  RAM   : ORIGIN = 0x2001D800, LENGTH = 84K
}
