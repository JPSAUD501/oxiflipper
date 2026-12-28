// SPDX-License-Identifier: GPL-3.0-only

//! A script that lies on the card while something else needs its memory. It is its block, and nothing of it has an address,
//! so the same bytes in another place are the same script.

use oxiflipper_hash::Sha256;
use oxiflipper_ports::Files;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_script::Language;
use oxiflipper_storage::Error;

use super::Machine;
use super::card::{on_card, problem};

/// Beside what the firmware keeps for itself. There is one, because one script runs at a time.
const FILE: &str = "/ext/.int/.oxi.script";

/// How much goes to the card, or comes from there, before somebody else has a turn.
const PIECE: usize = 512;

/// What has to come back.
pub struct Away {
    size: usize,
    digest: [u8; 32],
}

impl Away {
    /// Puts the script on the card, and lets go of its memory. If the card does not take it, the script stays where it is.
    pub async fn put(machine: &mut impl Machine, files: &mut Files<'_>) -> Result<Self, ProblemCode> {
        let block = machine.block();
        let mut digest = Sha256::default();
        let saved = async {
            let mut saving = files.save(on_card(FILE)?).await?;
            for piece in block.chunks(PIECE) {
                digest.update(piece);
                saving.write(piece).await?;
            }
            saving.finish().await
        };
        saved.await.map_err(problem)?;
        let away = Self { size: block.len(), digest: digest.finish() };
        machine.free();
        Ok(away)
    }

    /// Brings it back. A script that is not as it was cannot go on, because nothing in the engine expects that.
    pub async fn bring(
        &self,
        machine: &mut impl Machine,
        language: Language,
        files: &mut Files<'_>,
    ) -> Result<(), ProblemCode> {
        let block = machine.take(language, self.size).await?;
        let read = async {
            let mut file = files.open(on_card(FILE)?).await?;
            let mut digest = Sha256::default();
            let mut is_whole = file.size() == block.len() as u64;
            for (piece, at) in block.chunks_mut(PIECE).zip((0..).step_by(PIECE)) {
                is_whole = is_whole && files.read(&mut file, at, piece).await? == piece.len();
                digest.update(piece);
            }
            Ok(is_whole && digest.finish() == self.digest)
        };
        let result = match read.await {
            Ok(true) => return Ok(()),
            Ok(false) | Err(Error::NotFound) => ProblemCode::Changed,
            Err(error) => problem(error),
        };
        machine.free();
        Err(result)
    }

    /// Nobody needs it any more. If the card does not hear of that, the next one takes its place.
    pub async fn forget(self, files: &mut Files<'_>) {
        if let Ok(path) = on_card(FILE) {
            _ = files.delete(path).await;
        }
    }
}
