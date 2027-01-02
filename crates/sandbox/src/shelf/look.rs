// SPDX-License-Identifier: GPL-3.0-only

//! Answers out of the list, and changes nothing.

use core::ops::ControlFlow;

use oxiflipper_design::Text;
use oxiflipper_ports::{
    Here, PlainFiles, Stand, Stop,
    mods::{Answer, Listed, Trouble},
};

use super::{
    Done, Errand,
    counter::{Item, Reply, What},
    errand::Desk,
    file::file_bytes,
    index::List,
    record::Record,
};

impl Errand<'_> {
    /// For everything but a [deed](Self::is_deed).
    #[inline(never)]
    pub fn look(mut self, here: &dyn Here) -> Result<Done, Trouble> {
        let never = Stop::new();
        let files = PlainFiles::new(self.card, Stand::new(here, &never));
        let desk = Desk { files, counter: self.counter };
        let count = match self.index.count(files, self.language)? {
            Ok(count) => count,
            Err(digest) => return Ok(Done::Unlisted(digest)),
        };
        let counter = self.counter;
        let question = counter.question().ok_or(Trouble::Failed)?;
        let is_ready = match question.what {
            What::Folders => return folders(desk, count),
            What::List { .. } => return list(desk, count),
            What::Open => self.ready(files, count, 0, &question.wanted.key).map(|()| true)?,
            What::Explain(protocol) => self.who_knows(files, count, protocol)?,
            _ => return Err(Trouble::Failed),
        };
        Ok(if is_ready { Done::Ready } else { Done::Answered })
    }
}

fn folders(desk: Desk<'_>, count: u16) -> Result<Done, Trouble> {
    List::open(desk.files, count)?.each(0, &mut |_, record| {
        let group = Text::whole(record.group()).filter(|group| record.is_first() && !group.as_str().is_empty());
        if let Some(group) = group {
            desk.offer(Item::Folder(group))?;
        }
        Ok(ControlFlow::Continue(()))
    })?;
    desk.counter.tell(Answer::Count(count));
    Ok(Done::Answered)
}

/// The counter knows how many of them the asker wanted.
fn list(desk: Desk<'_>, count: u16) -> Result<Done, Trouble> {
    List::open(desk.files, count)?.each(0, &mut |_, record| {
        // Only of those that are shown somebody looks how large their files are.
        if desk.offer(Item::Row(record.clone()))? == Reply::Wants
            && let Some(key) = record.key()
        {
            let its = file_bytes(desk.files, record.text(Record::FOLDER)).unwrap_or_default();
            desk.offer(Item::Listed(Listed {
                key,
                name: Text::of(record.text(Record::NAME)),
                icon: record.icon(),
                bytes: record.size().saturating_add(its),
                refused: record.refused(),
            }))?;
        }
        Ok(ControlFlow::Continue(()))
    })?;
    Ok(Done::Answered)
}
