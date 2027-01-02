// SPDX-License-Identifier: GPL-3.0-only

//! Answers out of the list, and changes nothing.

use oxiflipper_design::Text;
use oxiflipper_ports::{
    Files,
    mods::{Answer, Listed, Trouble},
};

use super::{
    Done, Errand,
    counter::{Item, Question, Reply},
    file::file_bytes,
    index,
    record::Record,
};

impl Errand<'_> {
    /// For everything but a [deed](Self::is_deed).
    pub async fn look(self) -> Result<Done, Trouble> {
        let count = match self.index.count(self.card, self.language).await? {
            Ok(count) => count,
            Err(digest) => return Ok(Done::Unlisted(digest)),
        };
        match self.question {
            Question::Folders => self.folders(count).await.map(Done::Answer),
            Question::List { .. } => self.list(count).await.map(Done::Answer),
            Question::Open(wanted) => self.ready(count, &wanted.key).await.map(Done::Ready),
            Question::Explain { protocol, .. } => {
                let next = self.who_knows(count, *protocol).await?;
                Ok(next.map_or(Done::Answer(Answer::Done), Done::Ready))
            }
            Question::Deed(_) => Err(Trouble::Failed),
        }
    }

    async fn folders(&self, count: u16) -> Result<Answer, Trouble> {
        self.each(count, async |_, record| {
            if let Some(group) = Text::whole(record.group()).filter(|_| record.is_first)
                && !record.group().is_empty()
            {
                self.counter.offer(Item::Folder(group)).await;
            }
        })
        .await
    }

    async fn list(&self, count: u16) -> Result<Answer, Trouble> {
        self.each(count, async |files, record| {
            // Only of those that are shown somebody looks how large their files are.
            if self.counter.offer(Item::Row(record.clone())).await == Reply::Wants
                && let Some(key) = record.key()
            {
                let Record { name, icon, bytes, refused, folder, .. } = record;
                let its = file_bytes(files, folder.as_str()).await.unwrap_or_default();
                let listed = Listed { key, name, icon, bytes: bytes.saturating_add(its), refused };
                self.counter.offer(Item::Listed(listed)).await;
            }
        })
        .await
    }

    async fn each(&self, count: u16, mut each: impl AsyncFnMut(&mut Files<'_>, Record)) -> Result<Answer, Trouble> {
        let mut files = Files::new(self.card);
        let mut list = index::open(&mut files).await?;
        for at in 0..count {
            let record = index::read(&mut files, &mut list, at).await?;
            each(&mut files, record).await;
        }
        Ok(Answer::Count(count))
    }
}
