// SPDX-License-Identifier: GPL-3.0-only

use core::future::poll_fn;

use oxiflipper_ports::{Clock, LinkTrouble, Links, Permit};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::Ending;

use crate::{Did, Found, Thing, WINDOW, Work};

/// Does it, from its start to its end. What it finds goes to `tell`, which may wait until there is room for it. It can
/// be dropped at any time, and then what it was at is either done or not done at all.
pub async fn work(
    work: &Work,
    permit: Option<&dyn Permit>,
    links: &dyn Links,
    clock: &dyn Clock,
    mut tell: impl AsyncFnMut(Found),
) -> Ending {
    let done = match (work, permit) {
        (Work::Look, _) => {
            links.ask_again();
            tell(Found::Stack(links.stack())).await;
            for at in 0.. {
                let Some(peer) = links.peer(at) else { break };
                tell(Found::Thing(Thing::new(peer, clock.date()))).await;
            }
            Ok(())
        }
        (Work::Stack, _) => {
            tell(Found::Stack(links.stack())).await;
            Ok(())
        }
        (Work::Record { of, first }, _) => {
            let of = Some(of.as_str()).filter(|name| !name.is_empty());
            for at in *first..first.saturating_add(WINDOW) {
                let (mut did, now) = (None, clock.date());
                let show = &mut |deed| did = Some(Did::new(at, deed, now));
                let count = poll_fn(|cx| links.poll_deed(cx, of, at.into(), show)).await;
                if at == *first {
                    tell(Found::Count(count.try_into().unwrap_or(u16::MAX))).await;
                }
                let Some(did) = did else { break };
                tell(Found::Did(did)).await;
            }
            Ok(())
        }
        (Work::Forget(which), Some(permit)) => poll_fn(|cx| links.poll_forget(cx, *which, permit)).await,
        (Work::Free { who }, Some(permit)) => poll_fn(|cx| links.poll_free(cx, who.as_str(), permit)).await,
        (Work::Forget(_) | Work::Free { .. }, None) => return Ending::Failed(ProblemCode::Refused),
    };
    match done {
        Ok(()) => Ending::Done,
        Err(LinkTrouble::NotFound) => Ending::Failed(ProblemCode::NotFound),
        Err(LinkTrouble::Failed) => Ending::Failed(ProblemCode::Failed),
    }
}
