// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_protocol::{
    Envelope, Inbox, Outbox, Value, Write, Writer,
    app::AppState,
    bluetooth::Credit,
    oxi::{
        ActorWay, JobFound, JobState, Operation, ProblemCode, ProblemRetry, Request, ScreenImageResultTurn, ScreenKind,
        ScreenSays, TagReadResultMissingWhy,
    },
    pb::{HeardMain, SaidMain},
    read,
    system::UpdateResponseUpdateResultCode,
};

pub fn call() {
    keep![Inbox::default, Inbox::feed, Inbox::frame, Inbox::clear, hear, Envelope::read];
    keep![Outbox::default, Outbox::put, Outbox::take, Outbox::has_room_for, Outbox::is_empty, say];
    keep![Credit::new, Credit::value, Credit::received, Credit::emptied];
    keep![Operation::name, Operation::effect, Operation::longest_ms, Request::operation, Request::target];
    keep![JobFound::write, Writer::int32];
    // The device only says these. Each can be read all the same.
    keep![word::<AppState>, word::<ActorWay>, word::<JobState>, word::<ProblemCode>, word::<ProblemRetry>];
    keep![word::<ScreenImageResultTurn>, word::<ScreenKind>, word::<ScreenSays>, word::<TagReadResultMissingWhy>];
    keep![word::<UpdateResponseUpdateResultCode>];
}

fn word<'a, W: TryFrom<Value<'a>>>(value: Value<'a>) -> Option<W> {
    value.try_into().ok()
}

fn hear(bytes: &[u8]) -> bool {
    let mut main = HeardMain::default();
    let is_whole = read(bytes, &mut main).is_ok();
    core::hint::black_box(&main);
    is_whole
}

fn say(outbox: &mut Outbox, main: &SaidMain<'_>) -> bool {
    outbox.put(main).is_ok()
}
