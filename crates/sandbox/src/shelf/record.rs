// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::Families;
use oxiflipper_design::Text;
use oxiflipper_ports::mods::{Dots, Key, ModName, Refusal};

/// What the list on the card has of each mod.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Record {
    /// In `apps`: `Games/tetris.oxi`.
    pub path: Text<128>,
    pub name: ModName,
    /// Of a script it is empty.
    pub id: Text<32>,
    pub purpose: Text<96>,
    /// In `apps_data`. Empty when it has none.
    pub folder: Text<48>,
    /// The kinds of files that it opens, one in each line.
    pub opens: Text<96>,
    pub explains: Families,
    pub icon: Option<Dots>,
    pub bytes: u32,
    pub refused: Option<Refusal>,
    /// No other one before it is in the same folder of `apps`.
    pub is_first: bool,
}

const REFUSALS: [Refusal; 12] = [
    Refusal::Gone,
    Refusal::Damaged,
    Refusal::Untold,
    Refusal::TooOld,
    Refusal::TooNew,
    Refusal::OtherFirmware,
    Refusal::Missing,
    Refusal::NoFiles,
    Refusal::OtherDevice,
    Refusal::Part,
    Refusal::TooBig,
    Refusal::Broke,
];

impl Record {
    pub const LENGTH: usize = 129 + 41 + 33 + 97 + 49 + 97 + 2 + 19 + 4 + 1 + 1;

    /// The folder of `apps` that it is in, or nothing.
    pub fn group(&self) -> &str {
        self.path.as_str().split_once('/').map_or("", |(group, _)| group)
    }

    /// One whose key is too long has none, and is not in the list.
    pub fn key(&self) -> Option<Key> {
        if self.id.as_str().is_empty() {
            Text::whole(self.path.as_str()).map(Key::Script)
        } else {
            Some(Key::Mod(self.id.clone()))
        }
    }

    pub fn write(&self) -> [u8; Self::LENGTH] {
        let mut bytes = [0; Self::LENGTH];
        let mut rest = &mut bytes[..];
        let mut put = |part: &[u8], room: usize| {
            if let Some((place, after)) = core::mem::take(&mut rest).split_at_mut_checked(room) {
                place[..part.len()].copy_from_slice(part);
                rest = after;
            }
        };
        let texts = [
            (self.path.as_str(), 128),
            (self.name.as_str(), 40),
            (self.id.as_str(), 32),
            (self.purpose.as_str(), 96),
            (self.folder.as_str(), 48),
            (self.opens.as_str(), 96),
        ];
        for (text, room) in texts {
            put(&[text.len() as u8], 1);
            put(text.as_bytes(), room);
        }
        put(&self.explains.bits().to_le_bytes(), 2);
        put(&[self.icon.is_some().into()], 1);
        put(&self.icon.unwrap_or_default(), 18);
        put(&self.bytes.to_le_bytes(), 4);
        let refused = self.refused.and_then(|refused| REFUSALS.iter().position(|other| *other == refused));
        put(&[refused.map_or(0, |at| at as u8 + 1)], 1);
        put(&[self.is_first.into()], 1);
        bytes
    }

    /// None is that this is no record. The list is a file, and anybody can change it.
    pub fn read(bytes: &[u8; Self::LENGTH]) -> Option<Self> {
        let mut rest = &bytes[..];
        let mut next = |count: usize| {
            let (part, after) = rest.split_at_checked(count)?;
            rest = after;
            Some(part)
        };
        let mut text = |room: usize| {
            let length = usize::from(*next(1)?.first()?);
            str::from_utf8(next(room)?.get(..length)?).ok()
        };
        let (path, name, id) = (Text::whole(text(128)?)?, Text::whole(text(40)?)?, Text::whole(text(32)?)?);
        let (purpose, folder, opens) = (Text::whole(text(96)?)?, Text::whole(text(48)?)?, Text::whole(text(96)?)?);
        let explains = Families::from_bits(u16::from_le_bytes(next(2)?.try_into().ok()?))?;
        let has_icon = next(1)? != [0];
        let icon: Dots = next(18)?.try_into().ok()?;
        let bytes = u32::from_le_bytes(next(4)?.try_into().ok()?);
        let refused = usize::from(*next(1)?.first()?);
        let refused = match refused.checked_sub(1) {
            Some(at) => Some(*REFUSALS.get(at)?),
            None => None,
        };
        let is_first = next(1)? != [0];
        let icon = has_icon.then_some(icon);
        Some(Self { path, name, id, purpose, folder, opens, explains, icon, bytes, refused, is_first })
    }
}
