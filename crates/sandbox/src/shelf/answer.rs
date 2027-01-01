// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Line, Text};
use oxiflipper_ports::{
    Files,
    mods::{Answer, Listed, Trouble},
};
use oxiflipper_trash::measure;

use super::{
    DATA, Errand, Keeper, Machine,
    counter::{Counter, Item, Question, Reply, Target, What},
    index,
    record::Record,
};

impl<M: Machine> Keeper<'_, M> {
    pub(super) async fn answer(&mut self, counter: &Counter, question: Question) -> Result<Answer, Trouble> {
        match question {
            Question::Folders => {
                self.index.look_again();
                self.each(async |_, record| {
                    if let Some(group) = Text::whole(record.group()).filter(|_| record.is_first)
                        && !record.group().is_empty()
                    {
                        counter.offer(Item::Folder(group)).await;
                    }
                })
                .await
            }
            Question::List { is_first } => {
                if is_first {
                    self.index.look_again();
                }
                self.each(async |files, record| {
                    // Only of those that are shown somebody looks how large their files are.
                    if counter.offer(Item::Row(record.clone())).await == Reply::Wants
                        && let Some(key) = record.key()
                    {
                        let Record { name, icon, bytes, refused, folder, .. } = record;
                        let its = file_bytes(files, folder.as_str()).await.unwrap_or_default();
                        let listed = Listed { key, name, icon, bytes: bytes.saturating_add(its), refused };
                        counter.offer(Item::Listed(listed)).await;
                    }
                })
                .await
            }
            // No script waits here. Whoever runs them has their end.
            Question::Explain { protocol, file } => self.explain(counter, protocol, &file).await.map(|()| Answer::Done),
            Question::Errand(what) => self.errand(counter, what).await,
            Question::Open(_) => Err(Trouble::Failed),
        }
    }

    /// Goes through the list, and gives how many there are.
    async fn each(&mut self, mut each: impl AsyncFnMut(&mut Files<'_>, Record)) -> Result<Answer, Trouble> {
        let count = self.count().await?;
        let mut files = Files::new(self.card);
        let mut list = index::open(&mut files).await?;
        for at in 0..count {
            let record = index::read(&mut files, &mut list, at).await?;
            each(&mut files, record).await;
        }
        Ok(Answer::Count(count))
    }

    async fn errand(&mut self, counter: &Counter, what: What) -> Result<Answer, Trouble> {
        let count = match &what {
            What::About(Target::Path(_)) => 0,
            _ => self.count().await?,
        };
        if matches!(what, What::Install { .. } | What::Delete { .. }) {
            self.index.look_again();
        }
        let errand = Errand {
            card: self.card,
            clock: self.clock,
            grants: &self.grants,
            counter,
            is_front: self.counters.is_front(counter),
            language: self.machine.language(),
            count,
            what,
        };
        self.machine.errand(errand).await.unwrap_or(Err(Trouble::Failed))
    }
}

/// How much is in the folder of a mod. None when there is nothing.
pub(super) async fn file_bytes(files: &mut Files<'_>, folder: &str) -> Option<u32> {
    if folder.is_empty() {
        return None;
    }
    let home = Line::from_format(format_args!("{DATA}/{folder}"));
    let all = measure(files, home.as_str(), &mut |_| {}).await.ok()?;
    (all.files > 0).then(|| u32::try_from(all.bytes).unwrap_or(u32::MAX))
}
