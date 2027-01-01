// SPDX-License-Identifier: GPL-3.0-only

/// One part, for whoever looks for its file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Listed {
    /// The name on the card of its area.
    pub area: &'static str,
    /// Which part of that area it is.
    pub number: u8,
    pub file: &'static str,
}

impl Listed {
    /// This part of the area with this name, or none when its code is in the flash.
    pub fn of(area: &str, number: u8) -> Option<&'static Self> {
        crate::LIST.iter().find(|part| part.area == area && part.number == number)
    }

    /// The part that has this file.
    pub fn by_file(file: &str) -> Option<&'static Self> {
        crate::LIST.iter().find(|part| part.file == file)
    }
}

/// Makes everything about the parts from their one list. The library of an area has nothing of the others.
macro_rules! parts {
    ($(
        $feature:literal, $module:ident::$area:ident, for<$p:lifetime> $ports:ty {
            $($number:literal, $file:literal, |$job:ident| $does:expr;)+
        }
    )+) => {
        $(
            #[cfg(any(not(feature = "code"), feature = $feature))]
            pub use ports::$module::*;

            #[cfg(any(not(feature = "code"), feature = $feature))]
            const _: () = {
                impl Works for $area {
                    type Ports<$p> = $ports;
                }

                $(
                    impl Part<$number> for $area {
                        #[allow(unused_mut, reason = "not every one of them changes what it is lent")]
                        async fn perform(mut $job: Job<'_, Self>) -> oxiflipper_ui::Ending {
                            ended(oxiflipper_ports::apart(|| $does).await)
                        }
                    }

                    #[cfg(feature = "code")]
                    #[allow(unsafe_code, reason = "a name can be there twice, and the linker says so")]
                    const _: () = {
                        // `cargo modules` finds the parts by these names.
                        #[unsafe(export_name = $file)]
                        static HEAD: Head = Head::new::<$area, $number>();
                    };
                )+

                // The numbers are those of all parts of the area, from 0 on. The one that stays in the program is the last.
                let numbers = [$($number),+];
                let stays = match <$area as oxiflipper_ui::Area>::RESIDENT {
                    Some(part) => part,
                    None => <$area as oxiflipper_ui::Area>::PARTS,
                };
                assert!(numbers.len() == stays as usize);
                let mut at = 0;
                while at < numbers.len() {
                    assert!(numbers[at] as usize == at);
                    at += 1;
                }
            };
        )+

        /// The names of the areas whose code is on the card.
        pub const AREAS: &[&str] = &[$(
            #[cfg(any(not(feature = "code"), feature = $feature))]
            <$area as oxiflipper_ui::Area>::CARD.name,
        )+];

        /// All parts that are on the card.
        pub const LIST: &[Listed] = &[$($(
            #[cfg(any(not(feature = "code"), feature = $feature))]
            Listed { area: <$area as oxiflipper_ui::Area>::CARD.name, number: $number, file: $file },
        )+)+];
    };
}
