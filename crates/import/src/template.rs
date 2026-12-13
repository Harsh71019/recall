//! A small renderer for Anki card templates: `{{Field}}`, filters such as
//! `{{text:Field}}`, `{{hint:Field}}` and `{{cloze:Field}}`, conditional sections
//! `{{#Field}}…{{/Field}}` and `{{^Field}}…{{/Field}}`, and `{{FrontSide}}`.
//! Type-in-the-answer boxes, TTS and card metadata render as nothing.

use std::collections::HashMap;

/// Renders one side. `cloze` is the active cloze number for cloze note types.
/// On the answer side every deletion is revealed and `{{FrontSide}}` is omitted,
/// because Recall shows the prompt above the reference answer already.
pub fn render(
    template: &str,
    fields: &HashMap<&str, &str>,
    cloze: Option<usize>,
    answer: bool,
) -> String {
    let mut output = String::new();
    // Each open section records whether its content is shown.
    let mut sections: Vec<(String, bool)> = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        let visible = sections.iter().all(|(_, shown)| *shown);
        if visible {
            output.push_str(&rest[..start]);
        }
        let Some(end) = rest[start..].find("}}") else {
            if visible {
                output.push_str(&rest[start..]);
            }
            return output;
        };
        let tag = rest[start + 2..start + end].trim();
        rest = &rest[start + end + 2..];
        let filled = |name: &str| {
            fields
                .get(name.trim())
                .is_some_and(|value| !value.trim().is_empty())
        };
        if let Some(name) = tag.strip_prefix('#') {
            sections.push((name.trim().to_owned(), filled(name)));
        } else if let Some(name) = tag.strip_prefix('^') {
            sections.push((name.trim().to_owned(), !filled(name)));
        } else if let Some(name) = tag.strip_prefix('/') {
            if let Some(index) = sections.iter().rposition(|(open, _)| open == name.trim()) {
                sections.truncate(index);
            }
        } else if visible {
            output.push_str(&replacement(tag, fields, cloze, answer));
        }
    }
    if sections.iter().all(|(_, shown)| *shown) {
        output.push_str(rest);
    }
    output
}

fn replacement(
    tag: &str,
    fields: &HashMap<&str, &str>,
    cloze: Option<usize>,
    answer: bool,
) -> String {
    let mut parts: Vec<&str> = tag.split(':').collect();
    let name = parts.pop().unwrap_or("").trim();
    let filters: Vec<&str> = parts.iter().map(|filter| filter.trim()).collect();
    if name == "FrontSide"
        || filters
            .iter()
            .any(|filter| *filter == "type" || filter.starts_with("tts"))
    {
        return String::new();
    }
    let Some(value) = fields.get(name) else {
        return String::new();
    };
    if filters.contains(&"cloze") {
        return cloze_text(value, cloze.unwrap_or(0), answer);
    }
    // Fields may contain deletions even outside the cloze filter; show their answers.
    cloze_text(value, 0, true)
}

/// Replaces `{{cN::answer::hint}}` deletions. On the question side, deletion `active`
/// becomes `[hint]` or `[…]`; every other deletion shows its answer.
pub fn cloze_text(text: &str, active: usize, answer: bool) -> String {
    let mut output = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("{{c") {
        let after = &rest[start + 3..];
        let digits = after.chars().take_while(char::is_ascii_digit).count();
        if digits == 0 || !after[digits..].starts_with("::") {
            output.push_str(&rest[..start + 3]);
            rest = after;
            continue;
        }
        let number: usize = after[..digits].parse().unwrap_or(0);
        let body_start = start + 3 + digits + 2;
        let Some(length) = matching_close(&rest[body_start..]) else {
            break;
        };
        output.push_str(&rest[..start]);
        let body = &rest[body_start..body_start + length];
        let (shown, hint) = split_hint(body);
        if !answer && number == active {
            output.push('[');
            output.push_str(hint.map_or("…", str::trim));
            output.push(']');
        } else {
            output.push_str(&cloze_text(shown, active, answer));
        }
        rest = &rest[body_start + length + 2..];
    }
    output.push_str(rest);
    output
}

/// Length of a deletion body, allowing nested deletions inside it.
fn matching_close(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut index = 0;
    while index < text.len() {
        if text[index..].starts_with("{{") {
            depth += 1;
            index += 2;
        } else if text[index..].starts_with("}}") {
            if depth == 0 {
                return Some(index);
            }
            depth -= 1;
            index += 2;
        } else {
            index += text[index..].chars().next().map_or(1, char::len_utf8);
        }
    }
    None
}

/// Splits `answer::hint` at the last top-level `::`.
fn split_hint(body: &str) -> (&str, Option<&str>) {
    let mut depth = 0usize;
    let mut split = None;
    let bytes = body.as_bytes();
    let mut index = 0;
    while index + 1 < bytes.len() {
        match &bytes[index..index + 2] {
            b"{{" => {
                depth += 1;
                index += 2;
                continue;
            }
            b"}}" => {
                depth = depth.saturating_sub(1);
                index += 2;
                continue;
            }
            b"::" if depth == 0 => {
                split = Some(index);
                index += 2;
                continue;
            }
            _ => index += 1,
        }
    }
    match split {
        Some(index) => (&body[..index], Some(&body[index + 2..])),
        None => (body, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields<'a>(pairs: &[(&'a str, &'a str)]) -> HashMap<&'a str, &'a str> {
        pairs.iter().copied().collect()
    }

    #[test]
    fn renders_basic_and_reversed_templates() {
        let values = fields(&[
            ("Front", "Big-O of binary search"),
            ("Back", "O(log n)"),
            ("Extra", ""),
        ]);
        assert_eq!(
            render("{{Front}}", &values, None, false),
            "Big-O of binary search"
        );
        assert_eq!(
            render("{{FrontSide}}<hr id=answer>{{Back}}", &values, None, true),
            "<hr id=answer>O(log n)"
        );
        assert_eq!(
            render(
                "{{Back}}{{#Extra}}<br>{{Extra}}{{/Extra}}",
                &values,
                None,
                true
            ),
            "O(log n)"
        );
        assert_eq!(
            render(
                "{{^Extra}}none{{/Extra}} {{text:Front}} {{type:Back}}",
                &values,
                None,
                false
            ),
            "none Big-O of binary search "
        );
    }

    #[test]
    fn cloze_hides_only_the_active_deletion() {
        let text = "{{c1::Raft}} elects a {{c2::leader::role}} per {{c1::term}}";
        assert_eq!(cloze_text(text, 1, false), "[…] elects a leader per […]");
        assert_eq!(cloze_text(text, 2, false), "Raft elects a [role] per term");
        assert_eq!(cloze_text(text, 2, true), "Raft elects a leader per term");
        assert_eq!(
            cloze_text("{{c1::outer {{c2::inner}} part}}", 2, false),
            "outer […] part"
        );
        let values = fields(&[("Text", text), ("Back Extra", "Ongaro 2014")]);
        assert_eq!(
            render("{{cloze:Text}}", &values, Some(2), false),
            "Raft elects a [role] per term"
        );
        assert_eq!(
            render("{{cloze:Text}}<br>{{Back Extra}}", &values, Some(2), true),
            "Raft elects a leader per term<br>Ongaro 2014"
        );
    }
}
