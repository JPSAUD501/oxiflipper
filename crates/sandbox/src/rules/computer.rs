// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::Computer;
use oxiflipper_kit::{CARD_ANSWER, MESSAGE, Nature, Part, Right, Rights, UsbRole};

use crate::guard::{Needs, Rules, Takes};

impl Rules for Computer<'_> {
    fn takes(&self, named: Rights) -> Option<Takes> {
        let cable = |right, nature, needs| Takes { part: Part::Usb, right, nature, needs };
        let terminal =
            Takes { part: Part::Terminal, right: Right::Terminal, nature: Nature::Listens, needs: Needs::Start };
        let session = |needs| Takes { part: Part::Session, right: Right::Remote, nature: Nature::Serves, needs };
        // Either of them may be what it is there for.
        let any = if named.has(Right::Keyboard) { Right::Keyboard } else { Right::Accessory };
        Some(match self {
            Self::Be(role) => role
                .read(|role| {
                    let nature = if matches!(role, UsbRole::Controls(_)) { Nature::Sends } else { Nature::Serves };
                    cable(role.right(), nature, Needs::Start)
                })
                .ok()?,
            Self::Press(_) => cable(Right::Keyboard, Nature::Sends, Needs::Begun),
            Self::Send { .. } | Self::Answer(_) => cable(any, Nature::Serves, Needs::Begun),
            Self::PutCard(_) | Self::AnswerCard { .. } => cable(Right::Accessory, Nature::Serves, Needs::Begun),
            Self::OpenTerminal(_) | Self::Print(_) | Self::TakeKeys | Self::Done => terminal,
            Self::OpenSession => session(Needs::Start),
            Self::Feed(_) | Self::Take { .. } => session(Needs::Begun),
            // The person paired the program, and the driver knows whether it is there.
            Self::AnswerLeader(_) | Self::SendLeader(_) => return None,
        })
    }

    fn is_possible(&self) -> bool {
        match self {
            Self::Be(role) => role.read(|role| role.is_possible()).unwrap_or(false),
            Self::AnswerCard { answer, .. } => answer.len() <= CARD_ANSWER,
            Self::SendLeader(bytes) => bytes.len() <= MESSAGE,
            Self::Press(_)
            | Self::Send { .. }
            | Self::Answer(_)
            | Self::PutCard(_)
            | Self::OpenTerminal(_)
            | Self::Print(_)
            | Self::TakeKeys
            | Self::Done
            | Self::OpenSession
            | Self::Feed(_)
            | Self::Take { .. }
            | Self::AnswerLeader(_) => true,
        }
    }
}
