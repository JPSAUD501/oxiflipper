// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_arcade::{Game, Went};
use oxiflipper_design::Key;
use oxiflipper_kit::Random;

use super::Run;

#[test]
fn a_run_goes_as_in_momentum() {
    for case in oxiflipper_golden::open("apps/t_rex_runner").cases() {
        let mut chance = case.hex("chance").into_iter();
        let mut looks = case.get("looks").split_terminator(';').map(str::trim);
        let (mut run, mut went) = (Run::default(), Went::On);
        for key in case.get("moves").chars() {
            assert_eq!(went, Went::On, "{}", case.name());
            if key == 'o' {
                run.press(Key::Ok, &mut Random::new(0));
                continue;
            }
            went = run.step(|_| u32::from(chance.next().expect("more of the recording")));
            if run.steps.is_multiple_of(8) || went == Went::Over {
                let cactus = run.cactus.map_or("-".to_owned(), |cactus| cactus.to_string());
                let look = format!("{} {cactus} {}", run.height, run.passed);
                assert_eq!(Some(look.as_str()), looks.next(), "{} after step {}", case.name(), run.steps);
            }
        }
        assert_eq!(went == Went::Over, case.get("lost") == "1", "{}", case.name());
        assert_eq!((chance.next(), looks.next()), (None, None), "{}", case.name());
    }
}
