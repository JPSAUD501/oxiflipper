// SPDX-License-Identifier: GPL-3.0-only

/// What a computer saw of a script that started at this time, in the words of the golden files: each report without the
/// zeros at its end, and `+100` where time goes by. A report that says again what the last one of its kind said is left
/// out, because a computer does nothing with it.
pub fn typed(reports: &[(u32, String)], started: u32) -> String {
    let mut words = Vec::new();
    let mut time = started;
    let mut last = ["01", "0200", "03"].map(str::to_owned);
    for (at, report) in reports {
        let mut short = report.as_str();
        while let Some(rest) = short.strip_suffix("00") {
            short = rest;
        }
        let kind = usize::from_str_radix(&report[..2], 16).expect("a report starts with its number") - 1;
        // What a mouse says after its buttons is how far it goes. To go there again is not the same, and to stand still
        // is nothing.
        let (pressed, is_moving) = if kind == 1 { (&report[..4], short.len() > 4) } else { (short, false) };
        let is_news = last[kind] != pressed || is_moving;
        pressed.clone_into(&mut last[kind]);
        if is_news {
            if *at != time {
                words.push(format!("+{}", at - time));
                time = *at;
            }
            words.push(short.to_owned());
        }
    }
    words.join(" ")
}
