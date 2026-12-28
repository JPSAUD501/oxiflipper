// SPDX-License-Identifier: GPL-3.0-only

//! Where an error was made, and who hears of it. What a script does with errors is in `modern/errors.js`.

extern crate alloc;

#[allow(dead_code, reason = "the other tests need the rest")]
mod shell;

use shell::cases;

/// Whatever ran between an error and the end of the script, the lines are the ones where it was made.
#[test]
fn an_error_that_nobody_catches_has_the_lines_where_it_was_made() {
    for (source, printed, end, lines) in [
        (
            "let f = function() {\nthrow 'x';\n};\ntry {\nf();\n} finally {\nprint('off');\n}",
            "off \n",
            "thrown: x",
            &["s.js:2", "s.js:5"][..],
        ),
        (
            "let f = function() {\nnull.a;\n};\ntry {\nf();\n} finally {\n[1, 2].slice;\nprint('off');\n}",
            "off \n",
            "type error",
            &["s.js:2", "s.js:5"],
        ),
        (
            "let error = new Error('a');\ntry {\nthrow error;\n} catch (caught) {\nthrow caught;\n}",
            "",
            "thrown: Error: a",
            &["s.js:1"],
        ),
        ("try {\nthrow 1;\n} catch {\nzork;\n}", "", "[zork] is not defined", &["s.js:4"]),
        ("try {\nzork;\n} finally {\nthrow 2;\n}", "", "thrown: 2", &["s.js:4"]),
        (
            "try {\nload('bad.js');\n} finally {\nprint('off');\n}",
            "off \n",
            "parse error: [;\n]",
            &["bad.js:2", "s.js:2"],
        ),
        (
            "let f = function(n) {\nif (n) f(n - 1);\nzork;\n};\ntry { f(20); } finally { }",
            "",
            "[zork] is not defined",
            &["s.js:3", "s.js:2", "s.js:2", "s.js:2", "s.js:2", "s.js:2", "s.js:2", "s.js:2"],
        ),
    ] {
        let outcome = cases::run_ours(source);
        assert_eq!((outcome.printed.as_str(), outcome.end.as_str()), (printed, end), "{source}");
        assert_eq!(outcome.trace, lines, "{source}");
    }
}

#[test]
fn a_script_goes_on_after_a_file_or_a_call_that_failed() {
    for (source, printed) in [
        (
            "try { load('bad.js'); } catch (error) { print(error.name, error.stack); }\nprint(load('three.js'));",
            "SyntaxError (bad.js:2)\n(s.js:1) \n3 \n",
        ),
        (
            "let f = function() { load('fails.js'); };\ntry { f(); } catch (error) { print(error.stack); } load('three.js'); print(three);",
            "(fails.js:2)\n(s.js:1)\n(s.js:2) \n3 \n",
        ),
        ("try { load('ret.js'); } catch (error) { print(error.message); }", "in \nreturn outside of a function \n"),
        ("try { load('nowhere.js'); } catch (error) { print(error.message); }", "error 0 of a module \n"),
        (
            "try { delay('a'); } catch (error) { print(error); }",
            "TypeError: argument 1 has to be a number and is a string \n",
        ),
        ("for (let i = 0; i < 3; i++) { try { require('a'); } catch { print(i); } }", "0 \n1 \n2 \n"),
    ] {
        let outcome = cases::run_ours(source);
        assert_eq!(outcome.printed, printed, "{source}: {}", outcome.end);
        assert!(outcome.trace.is_empty(), "{source}: {}", outcome.end);
    }
}
