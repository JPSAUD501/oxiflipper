// SPDX-License-Identifier: GPL-3.0-only

/// An area whose parts are on the card.
pub struct Listed {
    pub area: &'static str,
    /// The file of each part, by its number.
    pub files: &'static [&'static str],
}

impl Listed {
    /// The files of the area with this name.
    pub fn files_of(area: &str) -> &'static [&'static str] {
        crate::LIST.iter().find(|one| one.area == area).map_or(&[], |one| one.files)
    }

    /// The file of this part of an area, or none when its code is in the flash.
    pub fn file_of(area: &str, number: u8) -> Option<&'static str> {
        Self::files_of(area).get(usize::from(number)).copied()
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
                        // No `async fn`, because one keeps what it was given beside what it made of it.
                        fn perform(mut $job: Job<'_, Self>) -> impl Future<Output = oxiflipper_ui::Ending> {
                            async move { ended(oxiflipper_ports::apart(|| $does).await) }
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
        pub const LIST: &[Listed] = &[$(
            #[cfg(any(not(feature = "code"), feature = $feature))]
            Listed { area: <$area as oxiflipper_ui::Area>::CARD.name, files: &[$($file),+] },
        )+];
    };
}
