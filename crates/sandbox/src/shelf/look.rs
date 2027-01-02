// SPDX-License-Identifier: GPL-3.0-only

//! Answers out of the list, and changes nothing.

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
    pub fn look(self, here: &dyn Here) -> Result<Done, Trouble> {
        let never = Stop::new();
        let files = PlainFiles::new(self.card, Stand::new(here, &never));
        let desk = Desk { files, counter: self.counter };
        let count = match self.index.count(files, self.language)? {
            Ok(count) => count,
            Err(digest) => return Ok(Done::Unlisted(digest)),
        };
        let question = self.counter.question().ok_or(Trouble::Failed)?;
        let ready = match question.what {
            What::Folders => return folders(desk, count),
            What::List { .. } => return list(desk, count),
            What::Open => Some(self.ready(files, count, &question.wanted.key)?),
            What::Explain(protocol) => self.who_knows(files, count, protocol)?,
            _ => return Err(Trouble::Failed),
        };
        let done = if ready.is_some() { Done::Ready } else { Done::Answered };
        *self.ready = ready;
        Ok(done)
    }
}

fn folders(desk: Desk<'_>, count: u16) -> Result<Done, Trouble> {
    List::open(desk.files, count)?.find::<()>(0, &mut |_, record| {
        let group = Text::whole(record.group()).filter(|group| record.is_first && !group.as_str().is_empty());
        if let Some(group) = group {
            desk.offer(Item::Folder(group))?;
        }
        Ok(None)
    })?;
    desk.counter.tell(Answer::Count(count));
    Ok(Done::Answered)
}

/// The counter knows how many of them the asker wanted.
fn list(desk: Desk<'_>, count: u16) -> Result<Done, Trouble> {
    List::open(desk.files, count)?.find::<()>(0, &mut |_, record| {
        // Only of those that are shown somebody looks how large their files are.
        if desk.offer(Item::Row(record.clone()))? == Reply::Wants
            && let Some(key) = record.key()
        {
            let Record { name, icon, bytes, refused, folder, .. } = record;
            let its = file_bytes(desk.files, folder.as_str()).unwrap_or_default();
            desk.offer(Item::Listed(Listed { key, name, icon, bytes: bytes.saturating_add(its), refused }))?;
        }
        Ok(None)
    })?;
    Ok(Done::Answered)
}
