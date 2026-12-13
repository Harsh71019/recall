//! Converts Anki field HTML into the plain text Recall stores.

/// Strips tags, keeps line breaks, decodes entities, replaces images and drops sounds.
pub fn to_text(html: &str) -> String {
    let mut text = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find(['<', '[', '&']) {
        text.push_str(&rest[..start]);
        rest = &rest[start..];
        if rest.starts_with('<') {
            let Some(end) = rest.find('>') else {
                text.push_str(rest);
                rest = "";
                break;
            };
            let tag = rest[1..end].trim().to_ascii_lowercase();
            let name = tag
                .trim_start_matches('/')
                .split(|c: char| c.is_whitespace() || c == '/')
                .next()
                .unwrap_or("");
            match name {
                "br" | "div" | "p" | "li" | "tr" | "h1" | "h2" | "h3" | "h4" | "hr" | "pre"
                | "blockquote"
                    if tag.starts_with('/') || matches!(name, "br" | "hr") =>
                {
                    text.push('\n')
                }
                "li" => text.push_str("• "),
                "img" => text.push_str("[image]"),
                _ => {}
            }
            rest = &rest[end + 1..];
        } else if rest.starts_with("[sound:") {
            match rest.find(']') {
                Some(end) => rest = &rest[end + 1..],
                None => {
                    rest = "";
                }
            }
        } else if rest.starts_with('&') {
            let end = rest[1..]
                .find(';')
                .map(|index| index + 1)
                .filter(|&index| index <= 10);
            let decoded = end.and_then(|end| entity(&rest[1..end]).map(|value| (value, end)));
            match decoded {
                Some((value, end)) => {
                    text.push(value);
                    rest = &rest[end + 1..];
                }
                None => {
                    text.push('&');
                    rest = &rest[1..];
                }
            }
        } else {
            text.push('[');
            rest = &rest[1..];
        }
    }
    text.push_str(rest);
    tidy(&text)
}

fn entity(name: &str) -> Option<char> {
    Some(match name {
        "nbsp" => ' ',
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" | "#39" => '\'',
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(code)?
        }
    })
}

/// Trims each line, collapses runs of blank lines and trims the whole text.
fn tidy(text: &str) -> String {
    let mut lines: Vec<&str> = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() && lines.last().is_none_or(|last| last.is_empty()) {
            continue;
        }
        lines.push(line);
    }
    lines.join("\n").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::to_text;

    #[test]
    fn keeps_structure_and_decodes_entities() {
        assert_eq!(
            to_text("Two&nbsp;<b>pointers</b><br>left &amp; right"),
            "Two pointers\nleft & right"
        );
        assert_eq!(to_text("<div>a</div><div>b</div>"), "a\nb");
        assert_eq!(to_text("<ul><li>one</li><li>two</li></ul>"), "• one\n• two");
        assert_eq!(
            to_text("x <img src=\"g.png\"> [sound:a.mp3]y"),
            "x [image] y"
        );
        assert_eq!(
            to_text("a &lt; b &#x3e; c &#65; &bogus; [x]"),
            "a < b > c A &bogus; [x]"
        );
        assert_eq!(to_text("<p>a</p><p></p><p></p><p>b</p>"), "a\n\nb");
    }
}
