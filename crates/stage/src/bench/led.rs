// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{Ending, Lasts, Leader, MESSAGE, Missing, Mistake, News, Refusal};

use super::{Act, Bench, Leads, Tools};

impl Bench {
    /// The program lets go of its button.
    pub(crate) fn let_go(&mut self, now: u32) {
        self.is_held_by_program = false;
        let is_held = |lasts| lasts == Lasts::WhileHeld;
        for part in self.parts(|with| with.begun.is_some_and(|begun| is_held(begun.lasts))) {
            self.end(part, now);
            self.news.push_back(News::Ended(part, Ending::Whole));
        }
    }
}

impl Leader for Tools<'_> {
    fn answer(&mut self, answer: Result<(), Mistake<'_>>) -> Result<(), Refusal> {
        match self.bench.led {
            Leads::Never | Leads::Not => Err(Refusal::Missing(Missing::Computer)),
            Leads::Listens => Err(Refusal::NotPossible),
            Leads::Waits => {
                self.bench.led = Leads::Listens;
                self.bench.log(self.now, Act::Tells(answer.map_err(|Mistake { code, text }| (code, text.to_owned()))));
                Ok(())
            }
        }
    }

    fn send(&mut self, bytes: &[u8]) -> Result<(), Refusal> {
        if matches!(self.bench.led, Leads::Never | Leads::Not) {
            return Err(Refusal::Missing(Missing::Computer));
        }
        if bytes.len() > MESSAGE {
            return Err(Refusal::NotPossible);
        }
        self.bench.log(self.now, Act::Gives(bytes.to_vec()));
        Ok(())
    }
}
