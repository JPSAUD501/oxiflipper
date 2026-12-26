/* All of it runs from RAM, at the place where every firmware for the Flipper starts an updater. Its mark comes after it,
   and the resident part takes no more than this. The rest is for its work, 40 KB, and its stack. The last 10 KB are those
   that both cores share, as upstream has them: the second core does not run now. */
MEMORY
{
  FLASH : ORIGIN = 0x20000000, LENGTH = 128K - 16
  RAM   : ORIGIN = 0x20020000, LENGTH = 74K
}
