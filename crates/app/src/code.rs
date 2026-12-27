//! What the editor knows about the script text: colours, statements, and the function under the cursor.

use crate::theme;
use eframe::egui::{Color32, TextFormat, text::LayoutJob};
use native_editor_core::LIB;
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Comment,
    Text,
    Number,
    Word,
    Call,
    Option,
    Name,
    Other,
}

const WORDS: &[&str] = &[
    "as",
    "async",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "default",
    "do",
    "else",
    "export",
    "false",
    "finally",
    "for",
    "from",
    "function",
    "if",
    "import",
    "in",
    "let",
    "new",
    "null",
    "of",
    "return",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "undefined",
    "var",
    "while",
];

fn is_known(name: &str) -> bool {
    matches!(name, "film" | "json")
        || LIB.layers.get(name).is_some()
        || LIB.effects.get(name).is_some()
        || LIB.sound_effects.get(name).is_some()
        || LIB.tools.get(name).is_some()
}

/// Splits a script into parts. The parts cover the whole text.
pub fn parts(text: &str) -> Vec<(Range<usize>, Part)> {
    let b = text.as_bytes();
    let mut out: Vec<(Range<usize>, Part)> = vec![];
    let mut i = 0;
    while i < b.len() {
        let start = i;
        let until = |mut j: usize, stop: &dyn Fn(usize) -> bool| {
            while j < b.len() && !stop(j) {
                j += 1;
            }
            j
        };
        let part = match b[i] {
            b'/' if b.get(i + 1) == Some(&b'/') => {
                i = until(i, &|j| b[j] == b'\n');
                Part::Comment
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i = (until(i + 2, &|j| b[j] == b'*' && b.get(j + 1) == Some(&b'/')) + 2).min(b.len());
                Part::Comment
            }
            q @ (b'\'' | b'"' | b'`') => {
                i += 1;
                while i < b.len() && b[i] != q && (q == b'`' || b[i] != b'\n') {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                i = (i + 1).min(b.len());
                if q != b'`' && b.get(i - 1) == Some(&b'\n') {
                    i -= 1; // a quote that never closes stops at the end of its line
                }
                Part::Text
            }
            b'0'..=b'9' => {
                i = until(i, &|j| !(b[j].is_ascii_alphanumeric() || b[j] == b'.' || b[j] == b'_'));
                Part::Number
            }
            c if c.is_ascii_alphabetic() || c == b'_' || c == b'$' => {
                i = until(i, &|j| !(b[j].is_ascii_alphanumeric() || b[j] == b'_' || b[j] == b'$'));
                let name = &text[start..i];
                let next = b[i..].iter().find(|c| !c.is_ascii_whitespace());
                let after_dot = start > 0 && b[start - 1] == b'.' && (start < 2 || b[start - 2] != b'.');
                if WORDS.contains(&name) && !after_dot && !(name == "from" && next == Some(&b':')) {
                    Part::Word
                } else if next == Some(&b'(') && !after_dot && is_known(name) {
                    Part::Call
                } else if next == Some(&b':') {
                    Part::Option
                } else {
                    Part::Name
                }
            }
            _ => {
                i += 1;
                while i < b.len() && !text.is_char_boundary(i) {
                    i += 1;
                }
                Part::Other
            }
        };
        while !text.is_char_boundary(i) {
            i += 1;
        }
        match out.last_mut() {
            Some((range, last)) if *last == part && matches!(part, Part::Other) => range.end = i,
            _ => out.push((start..i, part)),
        }
    }
    out
}

/// The script with its colours, for the editor.
pub fn paint(text: &str) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    for (range, part) in parts(text) {
        let color: Color32 = match part {
            Part::Comment => theme::COMMENT,
            Part::Text => theme::STRING,
            Part::Number => theme::NUMBER,
            Part::Word => theme::WORD,
            Part::Call => theme::CALL,
            Part::Option => theme::OPTION,
            Part::Name | Part::Other => theme::TEXT,
        };
        job.append(&text[range], 0.0, TextFormat { font_id: theme::mono(13.5), color, line_height: Some(21.0), ..Default::default() });
    }
    job
}

/// Where a new statement can go: after the statement that holds `at`, never inside its brackets.
pub fn statement_end(text: &str, at: usize) -> usize {
    let mut depth = 0i32;
    for (range, part) in parts(text) {
        let inside = matches!(part, Part::Other);
        for (i, c) in text[range.clone()].char_indices() {
            if inside {
                match c {
                    '(' | '[' | '{' => depth += 1,
                    ')' | ']' | '}' => depth -= 1,
                    _ => {}
                }
            }
            let here = range.start + i;
            if c == '\n' && here >= at && depth <= 0 && matches!(part, Part::Other) {
                return here + 1;
            }
        }
    }
    text.len()
}

/// The library function whose brackets hold the cursor, and the option under the cursor.
pub fn call_at(text: &str, at: usize) -> Option<(&str, Option<&str>)> {
    let all = parts(text);
    let mut open: Vec<Option<&str>> = vec![];
    let mut name: Option<&str> = None;
    let mut word: Option<&str> = None;
    for (range, part) in &all {
        let piece = &text[range.clone()];
        if range.start <= at && at <= range.end && matches!(part, Part::Option | Part::Name | Part::Call) {
            word = Some(piece);
        }
        if *part == Part::Call && range.start <= at && at <= range.end {
            return Some((piece, None));
        }
        if range.start >= at {
            break;
        }
        match part {
            Part::Call => name = Some(piece),
            Part::Other => {
                for (i, c) in piece.char_indices() {
                    if range.start + i >= at {
                        break;
                    }
                    match c {
                        '(' => open.push(name.take()),
                        '{' | '[' => open.push(None),
                        ')' | '}' | ']' => {
                            open.pop();
                        }
                        c if !c.is_whitespace() => name = None,
                        _ => {}
                    }
                }
            }
            _ => name = None,
        }
    }
    let call = open.into_iter().rev().flatten().next()?;
    let word = word.filter(|w| LIB.options(call).is_some_and(|o| o.iter().any(|(n, _)| n == w)));
    Some((call, word))
}

/// The spaces at the start of the line that holds `at`, and more after an open bracket.
pub fn indent(text: &str, at: usize) -> String {
    let line = &text[text[..at].rfind('\n').map_or(0, |i| i + 1)..at];
    let mut spaces: String = line.chars().take_while(|c| *c == ' ').collect();
    if line.trim_end().ends_with(['{', '(', '[']) {
        spaces += "  ";
    }
    spaces
}

/// The byte where a line starts. Lines count from 1.
pub fn line_start(text: &str, line: usize) -> usize {
    text.split_inclusive('\n').take(line.saturating_sub(1)).map(str::len).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(text: &str) -> Vec<(&str, Part)> {
        parts(text).into_iter().filter(|(_, p)| *p != Part::Other).map(|(r, p)| (&text[r], p)).collect()
    }

    #[test]
    fn parts_cover_the_text_and_name_what_they_are() {
        let text = "const a = solid({ color: '#fff' }); // é (\n`x${1}` 0.5 ...rest a.solid(1) 'open\nfilm()";
        assert_eq!(parts(text).iter().map(|(r, _)| &text[r.clone()]).collect::<String>(), text);
        let n = named(text);
        assert!(n.contains(&("const", Part::Word)) && n.contains(&("solid", Part::Call)) && n.contains(&("color", Part::Option)));
        assert!(n.contains(&("'#fff'", Part::Text)) && n.contains(&("// é (", Part::Comment)) && n.contains(&("0.5", Part::Number)));
        assert!(n.contains(&("solid", Part::Name)), "a method is not a library function");
        assert_eq!(n.last(), Some(&("film", Part::Call)), "a quote that never closes ends with its line");
    }

    #[test]
    fn a_new_statement_goes_after_the_whole_statement() {
        let text = "film({\n  fps: 30, // }\n});\nsolid();\n";
        let at = text.find("fps").unwrap();
        assert_eq!(&text[statement_end(text, at)..], "solid();\n");
        assert_eq!(statement_end("solid()", 3), 7);
        assert_eq!(statement_end("", 0), 0);
    }

    #[test]
    fn the_cursor_knows_its_function() {
        let text = "adjustment([grade({ contrast: 1.1 }), blur(4)]);";
        let at = |s: &str| text.find(s).unwrap() + 1;
        assert_eq!(call_at(text, at("contrast")), Some(("grade", Some("contrast"))));
        assert_eq!(call_at(text, at("1.1")), Some(("grade", None)));
        assert_eq!(call_at(text, at("4")), Some(("blur", None)));
        assert_eq!(call_at(text, at("blur")), Some(("blur", None)));
        assert_eq!(call_at(text, at("(")), Some(("adjustment", None)));
        assert_eq!(call_at(text, 0), Some(("adjustment", None)), "the start of a name is in the name");
        assert_eq!(call_at("const a = 1;", 4), None);
    }

    #[test]
    fn a_new_line_keeps_the_indent() {
        assert_eq!(indent("  solid({", 9), "    ");
        assert_eq!(indent("a();\n  b();", 11), "  ");
        assert_eq!(line_start("a\nbb\nc", 3), 5);
    }
}
