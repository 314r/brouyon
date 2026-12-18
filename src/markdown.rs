use crate::theme::Theme;
use pulldown_cmark::{CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd};
use rune::{Color, Span};
use std::ops::Range;

const OPTIONS: Options = Options::ENABLE_STRIKETHROUGH.union(Options::ENABLE_TASKLISTS);

const HEADING: u8 = 1 << 0;
const STRONG: u8 = 1 << 1;
const EMPHASIS: u8 = 1 << 2;
const CODE: u8 = 1 << 3;
const LINK: u8 = 1 << 4;
const QUOTE: u8 = 1 << 5;
const MARKER: u8 = 1 << 6;
const STRIKE: u8 = 1 << 7;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parsed(Vec<(Range<usize>, u8)>);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Decorations {
    pub spans: Vec<Span>,
    pub strikes: Vec<(usize, usize, Option<Color>)>,
}

fn push_run(runs: &mut Vec<(Range<usize>, u8)>, start: usize, end: usize, marks: u8) {
    if marks == 0 || start >= end {
        return;
    }
    if let Some((last_range, last_marks)) = runs.last_mut()
        && *last_marks == marks
        && last_range.end == start
    {
        last_range.end = end;
    } else {
        runs.push((start..end, marks));
    }
}

fn close_active_through(
    active_spans: &mut Vec<(usize, u8)>,
    counts: &mut [u32; 8],
    active: &mut u8,
    cursor: &mut usize,
    limit: usize,
    runs: &mut Vec<(Range<usize>, u8)>,
) {
    while let Some(&(end, _)) = active_spans.last()
        && end <= limit
    {
        push_run(runs, *cursor, end, *active);
        *cursor = end;
        while let Some(&(e, mark)) = active_spans.last()
            && e == end
        {
            active_spans.pop();
            let idx = mark.trailing_zeros() as usize;
            counts[idx] -= 1;
            if counts[idx] == 0 {
                *active &= !mark;
            }
        }
    }
}

pub fn analyze(text: &str) -> (Parsed, usize) {
    let mut runs: Vec<(Range<usize>, u8)> = Vec::new();
    // Active spans ordered by `end` descending so the soonest-ending span is at the back.
    let mut active_spans: Vec<(usize, u8)> = Vec::new();
    let mut counts = [0u32; 8];
    let mut active = 0u8;
    let mut cursor = 0;
    let mut words = 0;
    let mut in_word = false;

    for (event, range) in Parser::new_ext(text, OPTIONS).into_offset_iter() {
        count_word_event(&event, &mut words, &mut in_word);
        let (mark, range) = match event {
            Event::Start(Tag::Heading { .. }) => (HEADING, range),
            Event::Start(Tag::Strong) => (STRONG, range),
            Event::Start(Tag::Emphasis) => (EMPHASIS, range),
            Event::Start(Tag::Strikethrough) => (STRIKE, range),
            Event::Start(Tag::Link { .. } | Tag::Image { .. }) => (LINK, range),
            Event::Start(Tag::CodeBlock(_)) | Event::Code(_) => (CODE, range),
            Event::Start(Tag::BlockQuote(_)) => (QUOTE, range),
            Event::TaskListMarker(_) | Event::Rule => (MARKER, range),
            Event::Start(Tag::Item) => {
                let bullet = text[range.clone()]
                    .find(char::is_whitespace)
                    .unwrap_or(range.len());
                (MARKER, range.start..range.start + bullet)
            }
            _ => continue,
        };
        if range.start >= range.end {
            continue;
        }
        debug_assert!(range.start >= cursor);
        let start = range.start.max(cursor);
        close_active_through(
            &mut active_spans,
            &mut counts,
            &mut active,
            &mut cursor,
            start,
            &mut runs,
        );
        push_run(&mut runs, cursor, start, active);
        cursor = start;

        let insert_at = active_spans
            .iter()
            .rposition(|&(end, _)| end >= range.end)
            .map_or(0, |pos| pos + 1);
        active_spans.insert(insert_at, (range.end, mark));
        counts[mark.trailing_zeros() as usize] += 1;
        active |= mark;
    }

    close_active_through(
        &mut active_spans,
        &mut counts,
        &mut active,
        &mut cursor,
        usize::MAX,
        &mut runs,
    );
    (Parsed(runs), words + usize::from(in_word))
}

fn mark_color(marks: u8, theme: &Theme) -> Option<rune::Color> {
    if marks & (STRIKE | QUOTE | MARKER) != 0 {
        Some(theme.secondary)
    } else if marks & LINK != 0 {
        Some(theme.accent)
    } else if marks & CODE != 0 {
        Some(theme.success)
    } else if marks & HEADING != 0 {
        Some(theme.accent)
    } else {
        None
    }
}

pub fn decorations_from(parsed: &Parsed, theme: &Theme) -> Decorations {
    let mut spans = Vec::with_capacity(parsed.0.len());
    let mut strikes = Vec::new();
    for (range, marks) in &parsed.0 {
        let marks = *marks;
        let mut span = Span::new(range.start, range.end);
        let color = mark_color(marks, theme);
        span.color = color;
        if marks & (HEADING | STRONG) != 0 {
            span.weight = Some(700.0);
        }
        if marks & EMPHASIS != 0 {
            span.italic = true;
        }
        if marks & LINK != 0 {
            span.underline = color;
        }
        if marks & STRIKE != 0 {
            strikes.push((range.start, range.end, color));
        }
        spans.push(span);
    }
    Decorations { spans, strikes }
}

pub fn decorations(text: &str, theme: &Theme) -> Decorations {
    decorations_from(&analyze(text).0, theme)
}

enum Marks {
    Kept,
    Delimiters,
    Heading,
    Fences,
    Link(Option<String>),
}

struct Open {
    marks: Marks,
    range: Range<usize>,
    inside: Option<Range<usize>>,
}

pub fn plain_text(text: &str) -> String {
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let mut open: Vec<Open> = Vec::new();
    let mut read_to = 0;
    let mut in_code = false;
    for (event, range) in Parser::new_ext(text, OPTIONS).into_offset_iter() {
        if let Event::End(end) = event {
            in_code &= end != TagEnd::CodeBlock;
            if let Some(piece) = open.pop() {
                strip(text, piece, &mut edits);
            }
            continue;
        }
        if let Some(parent) = open.last_mut() {
            match &mut parent.inside {
                Some(inside) => inside.end = range.end,
                None => parent.inside = Some(range.clone()),
            }
        }
        match event {
            Event::Start(tag) => {
                in_code |= matches!(tag, Tag::CodeBlock(_));
                let marks = match tag {
                    Tag::Emphasis | Tag::Strong | Tag::Strikethrough => Marks::Delimiters,
                    Tag::Heading { .. } => Marks::Heading,
                    Tag::CodeBlock(CodeBlockKind::Fenced(_)) => Marks::Fences,
                    Tag::Link {
                        link_type,
                        dest_url,
                        ..
                    }
                    | Tag::Image {
                        link_type,
                        dest_url,
                        ..
                    } => Marks::Link(
                        (link_type == LinkType::Inline && !dest_url.is_empty())
                            .then(|| dest_url.to_string()),
                    ),
                    _ => Marks::Kept,
                };
                open.push(Open {
                    marks,
                    range,
                    inside: None,
                });
                continue;
            }
            Event::Code(code) => edits.push((range.clone(), code.to_string())),
            Event::HardBreak => edits.push((range.clone(), "\n".into())),
            Event::Text(shown) if !in_code => {
                let typed = &text[range.clone()];
                let escaped = range.start > read_to
                    && text.as_bytes()[range.start - 1] == b'\\'
                    && typed.starts_with(|first: char| first.is_ascii_punctuation());
                if escaped {
                    edits.push((range.start - 1..range.start, String::new()));
                }
                if typed.starts_with('&') && *typed != *shown {
                    edits.push((range.clone(), shown.to_string()));
                }
            }
            _ => {}
        }
        read_to = range.end;
    }

    edits.sort_by_key(|(range, _)| range.start);
    let mut plain = String::with_capacity(text.len());
    let mut kept_to = 0;
    for (range, replacement) in edits {
        if range.start < kept_to {
            continue;
        }
        plain.push_str(&text[kept_to..range.start]);
        plain.push_str(&replacement);
        kept_to = range.end;
    }
    plain.push_str(&text[kept_to..]);
    plain
}

fn count_word_event(event: &Event<'_>, count: &mut usize, counts: &mut bool) {
    let read = match event {
        Event::Text(read) | Event::Code(read) => read.as_ref(),
        Event::InlineHtml(_)
        | Event::Start(
            Tag::Emphasis | Tag::Strong | Tag::Strikethrough | Tag::Link { .. } | Tag::Image { .. },
        )
        | Event::End(
            TagEnd::Emphasis
            | TagEnd::Strong
            | TagEnd::Strikethrough
            | TagEnd::Link
            | TagEnd::Image,
        ) => return,
        _ => {
            *count += usize::from(*counts);
            *counts = false;
            return;
        }
    };
    let bytes = read.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b < 0x80 {
            if b == b' ' || b.wrapping_sub(0x09) <= 4 {
                *count += usize::from(*counts);
                *counts = false;
            } else {
                *counts |= b.is_ascii_alphanumeric();
            }
            i += 1;
        } else if let Some(character) = read[i..].chars().next() {
            if character.is_whitespace() {
                *count += usize::from(*counts);
                *counts = false;
            } else {
                *counts |= character.is_alphanumeric();
            }
            i += character.len_utf8();
        }
    }
}

#[cfg(test)]
fn word_count(text: &str) -> usize {
    analyze(text).1
}

fn strip(text: &str, piece: Open, edits: &mut Vec<(Range<usize>, String)>) {
    let Open {
        marks,
        range,
        inside,
    } = piece;
    let label = inside.clone().map_or("", |inside| &text[inside]);
    let (before, after) = match inside {
        Some(ref inside) => (range.start..inside.start, inside.end..range.end),
        None => (range.start..range.start, range),
    };
    match marks {
        Marks::Kept => {}
        Marks::Delimiters => {
            edits.push((before, String::new()));
            edits.push((after, String::new()));
        }
        Marks::Heading => {
            edits.push((before, String::new()));
            let marks = text[after.clone()].trim_end_matches(['\n', '\r']);
            edits.push((after.start..after.start + marks.len(), String::new()));
        }
        Marks::Fences => {
            let line_end = if after.is_empty() {
                0
            } else {
                let tail = &text[after.end..];
                let spaces = tail.len() - tail.trim_start_matches([' ', '\t']).len();
                match &tail[spaces..] {
                    rest if rest.starts_with("\r\n") => spaces + 2,
                    rest if rest.starts_with('\n') => spaces + 1,
                    _ => 0,
                }
            };
            if inside.is_none() {
                let line_start = text[..after.start]
                    .rfind('\n')
                    .map_or(0, |newline| newline + 1);
                let prefix = &text[line_start..after.start];
                let delete_start = if prefix.bytes().all(|b| matches!(b, b' ' | b'\t' | b'>')) {
                    line_start
                } else {
                    after.start
                };
                edits.push((delete_start..after.end + line_end, String::new()));
            } else {
                edits.push((before, String::new()));
                edits.push((after.start..after.end + line_end, String::new()));
            }
        }
        Marks::Link(address) => {
            let address = match address {
                Some(address) if label.is_empty() => address,
                Some(address) if address != label => format!(" ({address})"),
                _ => String::new(),
            };
            edits.push((before, String::new()));
            edits.push((after, address));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_the_common_markdown_elements() {
        let t = Theme::tokyo_night();
        let d = decorations("# Title\n", &t);
        assert_eq!(d.spans.len(), 1);
        assert_eq!(d.spans[0].weight, Some(700.0));
        assert_eq!(d.spans[0].color, Some(t.accent));

        let d = decorations("```\ncode\n```", &t);
        assert_eq!(d.spans.len(), 1);
        assert_eq!(d.spans[0].color, Some(t.success));

        let d = decorations("[a](http://b)", &t);
        assert_eq!(d.spans.len(), 1);
        assert_eq!(d.spans[0].color, Some(t.accent));
        assert_eq!(d.spans[0].underline, Some(t.accent));

        let d = decorations("> quote\n", &t);
        assert_eq!(d.spans[0].color, Some(t.secondary));

        let d = decorations("a ~~b~~ c", &t);
        assert_eq!(d.spans.len(), 1);
        assert_eq!(d.spans[0].color, Some(t.secondary));
        assert_eq!(d.strikes, [(2, 7, Some(t.secondary))]);

        let d = decorations("just some words\n", &t);
        assert!(d.spans.is_empty());
        assert!(d.strikes.is_empty());
    }

    #[test]
    fn only_the_bullet_of_a_list_item_is_a_marker() {
        let t = Theme::tokyo_night();
        for (text, expected) in [
            ("- one\n- two\n", vec!["-", "-"]),
            ("1. one\n", vec!["1."]),
            ("- [x] done\n", vec!["-", "[x]"]),
        ] {
            let d = decorations(text, &t);
            let pieces: Vec<_> = d
                .spans
                .iter()
                .map(|s| &text[s.start as usize..s.end as usize])
                .collect();
            assert_eq!(pieces, expected);
            assert!(d.spans.iter().all(|s| s.color == Some(t.secondary)));
        }
    }

    #[test]
    fn nested_marks_combine() {
        let t = Theme::tokyo_night();
        let d = decorations("***both***", &t);
        assert!(d.spans.iter().any(|s| s.weight == Some(700.0) && s.italic));

        let d = decorations("# a *b*\n", &t);
        assert!(
            d.spans
                .iter()
                .any(|s| s.weight == Some(700.0) && s.italic && s.color == Some(t.accent))
        );
    }

    #[test]
    fn decorations_are_ordered_non_overlapping_and_on_char_boundaries() {
        let t = Theme::tokyo_night();
        for text in [
            "",
            "plain",
            "# Héading é\n\nwörd **grâs** *ital* `còde` ~~bàr~~\n",
            "- à\n- [x] é\n\n> çitation\n\n[lïen](http://x)\n",
            "```\nnever closed é\nstill code",
            "***\n**unterminated *nest\n`open\n",
            "日本語 **太字** テキスト\n\n# 見出し\n",
        ] {
            let d = decorations(text, &t);
            let mut prev = 0usize;
            for span in &d.spans {
                let (s, e) = (span.start as usize, span.end as usize);
                assert!(s >= prev && e > s && e <= text.len());
                assert!(text.is_char_boundary(s) && text.is_char_boundary(e));
                prev = e;
            }
            for &(s, e, _) in &d.strikes {
                assert!(e > s && e <= text.len());
                assert!(text.is_char_boundary(s) && text.is_char_boundary(e));
            }
        }
    }

    #[test]
    fn empty_fenced_block_in_quote_or_list_preserves_structure() {
        assert_eq!(plain_text("> ```\n> ```\n> after\n"), "> after\n");
        assert_eq!(plain_text("- a\n  ```\n  ```\n- b\n"), "- a\n- b\n");
    }

    #[test]
    fn link_underline_matches_overridden_quote_or_strike_color() {
        let t = Theme::tokyo_night();
        for sample in [
            "> [link](https://example.com)",
            "~~[link](https://example.com)~~",
        ] {
            let d = decorations(sample, &t);
            let underlined: Vec<_> = d.spans.iter().filter(|s| s.underline.is_some()).collect();
            assert!(!underlined.is_empty());
            for span in underlined {
                assert_eq!(span.underline, span.color, "for {sample}");
            }
        }
    }

    #[test]
    fn plain_text_drops_the_marks_and_keeps_the_words() {
        assert_eq!(plain_text("# Title\n"), "Title\n");
        assert_eq!(plain_text("## Title ##\nmore"), "Title\nmore");
        assert_eq!(plain_text("Title\n=====\nmore"), "Title\nmore");
        assert_eq!(plain_text("#\nmore"), "\nmore");
        assert_eq!(
            plain_text("a **b** *c* _d_ __e__ ~~f~~ `g` h"),
            "a b c d e f g h"
        );
        assert_eq!(plain_text("***both*** and # **bold**"), "both and # bold");
        assert_eq!(plain_text("`` a`b ``"), "a`b");
        assert_eq!(
            plain_text("1 * 2 * 3 and snake_case_name"),
            "1 * 2 * 3 and snake_case_name"
        );
    }

    #[test]
    fn plain_text_keeps_the_layout_as_typed() {
        let note = "First line\nsecond line\n\n\n  indented\n\nlast, no newline";
        assert_eq!(plain_text(note), note);
        assert_eq!(plain_text(""), "");
        assert_eq!(
            plain_text("two spaces  \nor a slash\\\nend"),
            "two spaces\nor a slash\nend"
        );
    }

    #[test]
    fn plain_text_leaves_lists_quotes_and_rules_alone() {
        let note = "- one\n  - [x] done\n  - [ ] to do\n* star\n\n1. first\n2. second\n\n\
                    > quoted\n> again\n\n---\n";
        assert_eq!(plain_text(note), note);
        assert_eq!(
            plain_text("- **bold** item\n> *quoted*\n"),
            "- bold item\n> quoted\n"
        );
    }

    #[test]
    fn plain_text_gives_a_link_its_address() {
        assert_eq!(
            plain_text("see [the site](https://omarchy.org) now"),
            "see the site (https://omarchy.org) now"
        );
        assert_eq!(
            plain_text("[**bold** link](http://a \"title\")"),
            "bold link (http://a)"
        );
        assert_eq!(plain_text("![a picture](cat.png)"), "a picture (cat.png)");
        assert_eq!(plain_text("[](http://a) and [b]()"), "http://a and b");
        assert_eq!(plain_text("[http://a](http://a)"), "http://a");
        assert_eq!(
            plain_text("<http://a> or <me@example.org>"),
            "http://a or me@example.org"
        );
        assert_eq!(
            plain_text("[a][ref]\n\n[ref]: http://a\n"),
            "a\n\n[ref]: http://a\n"
        );
        assert_eq!(plain_text("[not a link] and [x]"), "[not a link] and [x]");
    }

    #[test]
    fn plain_text_takes_the_fences_off_code_and_leaves_what_is_inside() {
        assert_eq!(
            plain_text("```\n# not **marks**\n```\n"),
            "# not **marks**\n"
        );
        assert_eq!(
            plain_text("a\n\n```rust\nlet x = 1;\n\nlet y = 2;\n```\n\nb\n"),
            "a\n\nlet x = 1;\n\nlet y = 2;\n\nb\n"
        );
        assert_eq!(plain_text("a\n\n```\n```\n\nb"), "a\n\n\nb");
        assert_eq!(
            plain_text("```\nnever closed *é*\nstill code"),
            "never closed *é*\nstill code"
        );
        assert_eq!(
            plain_text("- a\n  ```\n  code\n  ```\n- b\n"),
            "- a\n  code\n- b\n"
        );
        assert_eq!(
            plain_text("> ```\n> code\n> ```\n> after\n"),
            "> code\n> after\n"
        );
        assert_eq!(plain_text("    indented *code*\n"), "    indented *code*\n");
        assert_eq!(
            plain_text("`*code*` and \\`not code\\`"),
            "*code* and `not code`"
        );
    }

    #[test]
    fn plain_text_resolves_escapes_and_entities() {
        assert_eq!(plain_text("2 \\* 3 \\# 4, **\\*a**"), "2 * 3 # 4, *a");
        assert_eq!(plain_text("a\\b and C:\\dir"), "a\\b and C:\\dir");
        assert_eq!(plain_text("back\\\\slash"), "back\\slash");
        assert_eq!(
            plain_text("AT&amp;T &copy; R&D &nope;"),
            "AT&T © R&D &nope;"
        );
        assert_eq!(plain_text("<b>html</b> stays"), "<b>html</b> stays");
    }

    #[test]
    fn plain_text_copes_with_unfinished_markdown() {
        for text in [
            "# Héading é\n\nwörd **grâs** *ital* `còde` ~~bàr~~\n",
            "- à\n- [x] é\n\n> çitation\n\n[lïen](http://x)\n",
            "***\n**unterminated *nest\n`open\n",
            "日本語 **太字** テキスト\n\n# 見出し\n",
            "[a](\n**\\\n# \n```",
            "\\",
            "&",
        ] {
            for (end, _) in text.char_indices().chain([(text.len(), ' ')]) {
                plain_text(&text[..end]);
            }
        }
        assert_eq!(
            plain_text("**unterminated *nest\n`open\n"),
            "**unterminated *nest\n`open\n"
        );
    }

    #[test]
    fn words_are_counted_as_someone_reading_the_note_would() {
        assert_eq!(word_count(""), 0);
        assert_eq!(word_count("  \n\n "), 0);
        assert_eq!(word_count("one"), 1);
        assert_eq!(word_count("one two\nthree\n\nfour  five"), 5);
        assert_eq!(word_count("l'été à 9 h, c'est-à-dire tôt"), 6);
        assert_eq!(word_count("日本語 テキスト"), 2);
        assert_eq!(word_count("wait — what? ... & so on"), 4);
    }

    #[test]
    fn markdown_itself_is_not_counted() {
        assert_eq!(word_count("# Title\n\n## Another one ##\n"), 3);
        assert_eq!(
            word_count("- one\n- two\n  - three\n\n1. four\n2. five\n"),
            5
        );
        assert_eq!(word_count("- [x] done\n- [ ] to do\n"), 3);
        assert_eq!(word_count("> quoted words\n\n---\n\nafter"), 3);
        assert_eq!(word_count("see [the site](https://omarchy.org/a/b) now"), 4);
        assert_eq!(word_count("```rust\nlet x = 1;\n```\n"), 3);
        assert_eq!(word_count("some `inline code` here"), 4);
    }

    #[test]
    fn styling_inside_a_word_leaves_it_one_word() {
        assert_eq!(word_count("un**believ**able *it*self ~~no~~pe"), 3);
        assert_eq!(word_count("AT&amp;T and a\\*b"), 3);
        assert_eq!(word_count("**bold** *italic*"), 2);
        assert_eq!(word_count("end of one\n**start** of the next"), 7);
    }

    #[test]
    fn ascii_word_classification_matches_unicode_char_methods() {
        for b in 0u8..128 {
            let ch = b as char;
            assert_eq!(
                b == b' ' || b.wrapping_sub(0x09) <= 4,
                ch.is_whitespace(),
                "whitespace mismatch for byte {b:#x}"
            );
            assert_eq!(
                b.is_ascii_alphanumeric(),
                ch.is_alphanumeric(),
                "alphanumeric mismatch for byte {b:#x}"
            );
        }
    }

    #[test]
    fn single_pass_analyze_matches_byte_map_reference() {
        let reference = |text: &str| {
            let mut marks = vec![0u8; text.len()];
            for (event, range) in Parser::new_ext(text, OPTIONS).into_offset_iter() {
                let (mark, range) = match event {
                    Event::Start(Tag::Heading { .. }) => (HEADING, range),
                    Event::Start(Tag::Strong) => (STRONG, range),
                    Event::Start(Tag::Emphasis) => (EMPHASIS, range),
                    Event::Start(Tag::Strikethrough) => (STRIKE, range),
                    Event::Start(Tag::Link { .. } | Tag::Image { .. }) => (LINK, range),
                    Event::Start(Tag::CodeBlock(_)) | Event::Code(_) => (CODE, range),
                    Event::Start(Tag::BlockQuote(_)) => (QUOTE, range),
                    Event::TaskListMarker(_) | Event::Rule => (MARKER, range),
                    Event::Start(Tag::Item) => {
                        let bullet = text[range.clone()]
                            .find(char::is_whitespace)
                            .unwrap_or(range.len());
                        (MARKER, range.start..range.start + bullet)
                    }
                    _ => continue,
                };
                for byte in &mut marks[range] {
                    *byte |= mark;
                }
            }
            let mut runs = Vec::new();
            let mut start = 0;
            for end in 1..=marks.len() {
                if end == marks.len() || marks[end] != marks[start] {
                    if marks[start] != 0 {
                        runs.push((start..end, marks[start]));
                    }
                    start = end;
                }
            }
            Parsed(runs)
        };

        for sample in [
            "",
            "plain text without markdown",
            "# Heading **bold *both* ~~strike~~** [link `code`](https://x)\n",
            "> > nested quote\n> - [x] **task** *item*\n> - [ ] second\n",
            "***triple*** ~~**nested**~~ `code`\n\n---\n\n1. one\n2. two\n",
            "```rust\nlet x = 1;\n```\n\n> [link](http://a) and ~~[b](http://b)~~\n",
            "日本語 **太字 *斜体*** [リンク](http://x) ~~取消~~\n",
            "***\n**unterminated *nest\n`open\n",
        ] {
            assert_eq!(
                analyze(sample).0,
                reference(sample),
                "mismatch for {sample:?}"
            );
        }
    }
}
