// SPDX-License-Identifier: GPL-3.0-only

//! The computer at the cable, and the card of Momentum's test app.

use oxiflipper_ccid::{Atr, Command, Message, PACKET, Reader, Reply, Status, Step};

/// The four instructions of `ccid_test_app_commands.c`.
pub fn test_card(command: Command<'_>, reply: &mut Reply<'_>) -> Status {
    let sent = command.data.len();
    let wanted = command.expects.unwrap_or(0) as usize;
    let (is_right, answer) = match (command.class, command.instruction) {
        (1, 1) => return Status::DONE,
        (1, 2) => (sent == 0 && wanted >= 2, &b"bc"[..]),
        (1, 3) => (sent == 2, &[][..]),
        (1, 4) => (sent > 0 && wanted >= sent, command.data),
        (1, _) => return Status::NO_SUCH_COMMAND,
        _ => return Status::NO_SUCH_CLASS,
    };
    if command.parameters != [0, 0] {
        return Status::WRONG_PARAMETERS;
    }
    if !is_right {
        return Status::WRONG_LENGTH;
    }
    reply.push(answer).map_or(Status::BROKEN, |()| Status::DONE)
}

/// The packets that go over the cable.
pub fn packets(message: &Message<'_>) -> Vec<Vec<u8>> {
    message.packets().map(|packet| packet.to_vec()).collect()
}

/// Sends a message and lets the card answer at once. Gives the packets that come back.
pub fn say(
    reader: &mut Reader<'_>,
    atr: Atr,
    card: impl FnOnce(Command<'_>, &mut Reply<'_>) -> Status,
    message: &[u8],
) -> Vec<Vec<u8>> {
    let mut parts = message.chunks(PACKET).peekable();
    while let Some(part) = parts.next() {
        let answer = match reader.hear(part) {
            Step::Nothing => continue,
            Step::Reset => reader.hello(atr),
            Step::Command => reader.answer(card),
            Step::Answer(message) => Some(message),
        };
        assert!(parts.peek().is_none(), "it answers a message that is not over");
        return packets(&answer.expect("the computer waits for it"));
    }
    Vec::new()
}
