// SPDX-License-Identifier: GPL-3.0-only

//! What more than one tool says.

use oxiflipper_ui::Both;

pub(crate) const PINS: Both = Both("Pins", "Pinos");
pub(crate) const SERIAL: Both = Both("USB serial", "Serial USB");
pub(crate) const CONTROL: Both = Both("Control a pin", "Controlar pino");
pub(crate) const POWER: Both = Both("5 V output", "Saída 5 V");
pub(crate) const CHIPS: Both = Both("I2C chips", "Chips I2C");
pub(crate) const ALL_PINS: Both = Both("All 18 pins", "Os 18 pinos");
pub(crate) const MONITOR: Both = Both("Serial monitor", "Monitor serial");
pub(crate) const DOOR: Both = Both("Wired reader", "Leitor por fio");
pub(crate) const SFP: Both = Both("SFP module", "Módulo SFP");
pub(crate) const MODULES: Both = Both("Modules", "Módulos");

pub(crate) const HIGH: Both = Both("High", "Alto");
pub(crate) const LOW: Both = Both("Low", "Baixo");
pub(crate) const WAVE: Both = Both("Wave", "Onda");
pub(crate) const VOLTAGE: Both = Both("Voltage", "Tensão");
pub(crate) const SPEED: Both = Both("Speed", "Velocidade");
/// Under [`SPEED`]. It has to leave room for its mark when the device is upright.
pub(crate) const OTHER_SPEED: Both = Both("Type one", "Digitar uma");
pub(crate) const NONE: Both = Both("None", "Nenhum");
pub(crate) const PARITY: Both = Both("Parity", "Paridade");
pub(crate) const RIGHT: Both = Both("Right", "Correta");
pub(crate) const WRONG: Both = Both("Wrong", "Errada");
pub(crate) const CHECKSUM: Both = Both("Checksum", "Verificação");

/// It takes a while.
pub(crate) const POWER_COMES: Both = Both("Starting 5 V", "Ligando 5 V");
pub(crate) const TURN_ON: Both = Both("Turn on", "Ligar");
pub(crate) const TURN_OFF: Both = Both("Turn off", "Desligar");
pub(crate) const SAVE: Both = Both("Save", "Salvar");
pub(crate) const FIND: Both = Both("Look again", "Procurar");
pub(crate) const LOOKING: Both = Both("Looking", "Procurando");
pub(crate) const CHECK_WIRES: Both = Both("Check the wires", "Confira os fios");
pub(crate) const MODULE: Both = Both("Module", "Módulo");

pub(crate) const GROUND: Both = Both("Ground", "Terra");
