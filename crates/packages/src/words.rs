// SPDX-License-Identifier: GPL-3.0-only

//! What is said about a package, wherever the person meets one.

use oxiflipper_ui::Both;

pub const INSTALL: Both = Both("Install", "Instalar");
pub const PUT_BACK: Both = Both("Put back", "Repor");

pub const TRUST: Both = Both("Trust this one?", "Confiar nele?");
pub const UNSIGNED: Both = Both("Nobody we know signed it", "Ninguém conhecido o assinou");

pub const BATTERY: Both = Both("Battery too low", "Pouca bateria");
pub const PLUG_IT: Both = Both("Plug it in to install", "Ligue na tomada para instalar");

pub const NOT_WHOLE: Both = Both("Package not whole", "Pacote incompleto");
pub const COPY_ALL: Both = Both("Copy all of it to the SD card again", "Copie tudo de novo para o cartão SD");
pub const DAMAGED: Both = Both("Package damaged", "Pacote com defeito");
pub const COPY_AGAIN: Both = Both("Copy it to the SD card again", "Copie de novo para o cartão SD");

pub const NOT_OFF: Both = Both("Do not turn it off", "Não desligue");
pub const DID_NOT_START: Both = Both("It did not start again", "Não reiniciou");
pub const NOTHING_CHANGED: Both = Both("Nothing has changed", "Nada mudou");
