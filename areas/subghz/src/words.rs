// SPDX-License-Identifier: GPL-3.0-only

//! What more than one screen says.

use oxiflipper_design::Text;
use oxiflipper_ui::{Both, Language};

/// "3 times".
pub fn times(times: impl Into<u32>, language: Language) -> Text<16> {
    let times = times.into();
    let word = if times == 1 { Both("time", "vez") } else { Both("times", "vezes") };
    Text::from_format(format_args!("{times} {}", word.of(language)))
}

pub const SIGNALS: Both = Both("Signals", "Sinais");
pub const LISTEN: Both = Both("Listen", "Ouvir");
pub const RECORD: Both = Both("Record", "Gravar");
pub const FIND: Both = Both("Find", "Procurar");
pub const REPEATER: Both = Both("Repeater", "Repetidor");
pub const HEARD: Both = Both("Heard", "Ouvidos");
pub const SAVED_ONES: Both = Both("Saved", "Salvos");
/// The folder of what was saved without a key.
pub const AUTOSAVED: Both = Both("Autosaved", "Salvos sozinhos");
/// The settings of the area, for who comes from somewhere else.
pub const RADIO: Both = Both("Sub-GHz", "Sub-GHz");
/// The same, inside of the area.
pub const SETTINGS: Both = Both("Settings", "Ajustes");

pub const OPTIONS: Both = Both("Options", "Opções");
pub const FREQUENCY: Both = Both("Frequency", "Frequência");
pub const MODULATION: Both = Both("Modulation", "Modulação");
/// It listens on several frequencies, one after the other.
pub const HOP: Both = Both("Scan", "Várias freq.");
pub const UNKNOWN_ONES: Both = Both("Unknown ones", "Desconhecidos");
pub const UNKNOWN: Both = Both("Unknown", "Desconhecido");
pub const IGNORE: Both = Both("Ignore", "Ignorar");
pub const REPEATS: Both = Both("Repeats", "Repetidos");
pub const ONE_ROW: Both = Both("Join", "Juntar");
pub const EACH_ONE: Both = Both("Split", "Separar");
pub const LIST_FULL: Both = Both("When full", "Se encher");
pub const STOP_THERE: Both = Both("Stop", "Parar");
pub const REMOVE_OLD: Both = Both("Remove old", "Tirar antigos");
pub const SAVE_ALL: Both = Both("Save all", "Salvar tudo");
pub const SOUND: Both = Both("Sound", "Som");
pub const ABOVE: Both = Both("At least", "Força mínima");
pub const ALL_OF_IT: Both = Both("All", "Tudo");
pub const TELL_BY: Both = Both("Tell me by", "Avisar por");
pub const EACH_FOR: Both = Both("Each for", "Cada um");
pub const OFF: Both = Both("Off", "Não");

pub const OUTSIDE_RADIO: Both = Both("Outside radio", "Rádio externo");
pub const RECORDING: Both = Both("Recording", "Gravação");
pub const MODULE: Both = Both("Module", "Módulo");
pub const MODULE_PIN: Both = Both("Module pin", "Pino do módulo");
pub const AUTOMATIC: Both = Both("Automatic", "Automático");
pub const INSIDE: Both = Both("Inside", "Interno");
pub const OUTSIDE: Both = Both("Outside", "Externo");
pub const GPS: Both = Both("GPS", "GPS");
pub const GPS_PINS: Both = Both("GPS pins", "Pinos GPS");
pub const COUNTER_STEP: Both = Both("Counter step", "Contador anda");
pub const TO_THE_TOP: Both = Both("To the top", "Até o fim");
pub const AT_THE_ENDS: Both = Both("At the ends", "Nas pontas");
pub const STILL: Both = Both("Still", "Parado");
pub const TYPE_IN_NAME: Both = Both("Type in name", "Tipo no nome");
pub const DATA_ON_17: Both = Both("Data on pin 17", "Dados no pino 17");
pub const REGION: Both = Both("Region", "Região");
/// The usual bands, and all that the radio can be tuned to, in MHz.
pub const BEYOND: Both = Both("300 to 928", "300 a 928");
pub const WIDER: Both = Both("281 to 962", "281 a 962");

pub const SAVE: Both = Both("Save", "Salvar");
pub const SAVE_AS: Both = Both("Save as", "Salvar como");
pub const MORE: Both = Both("More", "Mais");
pub const EDIT: Both = Both("Edit", "Editar");
/// A receiver learns the remote.
pub const TEACH: Both = Both("Teach", "Cadastrar");
pub const DELETE: Both = Both("Delete", "Apagar");
pub const REMOVE: Both = Both("Remove", "Tirar");
pub const REMOVED: Both = Both("Removed", "Tirado");
pub const UNDO: Both = Both("Undo", "Desfazer");
pub const GOT_IT: Both = Both("Got it", "Entendi");
pub const CODE: Both = Both("Code", "Código");
pub const SERIAL: Both = Both("Serial", "Série");
pub const BUTTON: Both = Both("Button", "Botão");
pub const COUNTER: Both = Both("Counter", "Contador");
pub const SEED: Both = Both("Seed", "Semente");
pub const WHAT_IS_IT: Both = Both("What is it?", "O que é?");

pub const PRESS_OK: Both = Both("Press OK", "Aperte OK");
pub const SENDING: Both = Both("Sending", "Enviando");
pub const SENT: Both = Both("Sent", "Enviado");
pub const NOT_SENT: Both = Both("Not sent", "Não enviou");
/// The device was never told where it is, and only the phone tells it.
pub const NO_REGION: Both = Both("Region not set", "Falta a região");
pub const PHONE_SETS_IT: Both = Both("The phone app sets it", "O app do celular define");
pub const SAVING: Both = Both("Saving", "Salvando");
pub const SAVED: Both = Both("Saved", "Salvo");
pub const NOT_SAVED: Both = Both("Not saved", "Não salvou");
/// Another area was to do it, and did not begin.
pub const NOTHING_CHANGED: Both = Both("Nothing changed", "Nada mudou");
pub const DOES_NOT_OPEN: Both = Both("It does not open", "Não abre");
pub const NOT_FOUND: Both = Both("Not found", "Não achei");
pub const GONE: Both = Both("It was moved or deleted", "O arquivo mudou ou foi apagado");
pub const NAME_TAKEN: Both = Both("That name is taken", "Esse nome já existe");
pub const DAMAGED: Both = Both("The file is damaged", "O arquivo está com defeito");
pub const UNKNOWN_TYPE: Both = Both("Unknown type", "Tipo desconhecido");
pub const NUMBERS_WRONG: Both = Both("A number in it cannot be", "Um número dele não existe");
pub const NO_MODULE: Both = Both("Outside radio not found", "Rádio externo não encontrado");
pub const PLUG_IT_IN: Both =
    Both("Plug the outside radio in, or use the inside one", "Encaixe o rádio externo, ou use o interno");
pub const NO_KEY: Both = Both("The key is missing", "Falta a chave");
pub const NOT_ON_CARD: Both = Both("This maker is not on the card", "Este fabricante não está no cartão");
pub const DID_NOT_START: Both = Both("The radio did not start", "O rádio não ligou");
pub const OFF_AND_ON: Both = Both("Turn it off and on", "Desligue e ligue");
pub const TRY_AGAIN: Both = Both("Try again", "Tente de novo");
pub const NO_PLACE: Both = Both("No GPS signal yet", "Sem sinal do GPS");
pub const NONE_YET: Both = Both("None yet", "Nenhum ainda");
pub const NOTHING: Both = Both("", "");
pub const BEGIN_WITH: Both = Both("Begin with", "Começar em");
