// SPDX-License-Identifier: GPL-3.0-only

//! The letters of u8g2, which its program `bdfconv` writes as a text in C.

/// The bytes of the first font of a `.c` file, or none when there is no font in it.
pub fn of_c(code: &[u8]) -> Option<Vec<u8>> {
    const START: &[u8] = b"U8G2_FONT_SECTION";
    let at = code.windows(START.len()).position(|word| word == START)?;
    let mut code = code[at..].iter().copied().skip_while(|byte| *byte != b'=').peekable();
    let mut font = Vec::new();
    // Several texts one after the other are one, up to the end of the line of code.
    while code.find(|byte| matches!(byte, b'"' | b';'))? == b'"' {
        loop {
            match code.next()? {
                b'"' => break,
                b'\\' => font.push(match code.next()? {
                    first @ b'0'..=b'7' => {
                        let mut number = u32::from(first - b'0');
                        for _ in 0..2 {
                            let Some(digit) = code.next_if(|byte| matches!(byte, b'0'..=b'7')) else { break };
                            number = number * 8 + u32::from(digit - b'0');
                        }
                        u8::try_from(number).ok()?
                    }
                    b'x' => {
                        let mut number = 0;
                        while let Some(digit) = code.next_if(u8::is_ascii_hexdigit) {
                            number = number * 16 + char::from(digit).to_digit(16)?;
                            u8::try_from(number).ok()?;
                        }
                        number as u8
                    }
                    b'a' => 7,
                    b'b' => 8,
                    b't' => b'\t',
                    b'n' => b'\n',
                    b'v' => 11,
                    b'f' => 12,
                    b'r' => b'\r',
                    other => other,
                }),
                byte => font.push(byte),
            }
        }
    }
    // Every text in C has it at its end.
    font.push(0);
    Some(font)
}
