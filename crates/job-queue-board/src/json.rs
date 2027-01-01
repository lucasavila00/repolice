//! JSON, as a person reads it. It knows nothing of what the names mean.

use maud::{Html, html};
use serde_json::Value;

/// The characters of `line`.
const LINE: usize = 200;
/// A text of `line` with no space, such as a hash, that is longer than this shows only its start.
const ID: usize = 32;
/// A list or an object with more items than this starts closed, but not the first one.
const OPEN: usize = 20;

/// The start of the JSON, for a table: with no quotes, and with short ids.
pub fn line(value: &Value) -> String {
    let mut text = String::new();
    write(value, true, &mut text);
    cut(&text, LINE)
}

fn write(value: &Value, is_first: bool, to: &mut String) {
    // The start is enough: the rest of a large value is not read.
    if to.len() > 4 * LINE {
        return;
    }
    let (open, close) = match value {
        Value::Object(_) if is_first => ("", ""),
        Value::Object(_) => ("{", "}"),
        Value::Array(_) => ("[", "]"),
        Value::String(text) if text.len() > ID && !text.contains(char::is_whitespace) => {
            return to.push_str(&cut(text, 10));
        }
        Value::String(text) => return to.push_str(&cut(text, LINE)),
        other => return to.push_str(&other.to_string()),
    };
    to.push_str(open);
    let mut next = "";
    let mut item = |name: Option<&String>, value| {
        to.push_str(next);
        next = ", ";
        if let Some(name) = name {
            to.push_str(name);
            to.push_str(": ");
        }
        write(value, false, to);
    };
    match value {
        Value::Object(fields) => fields.iter().for_each(|(name, value)| item(Some(name), value)),
        Value::Array(items) => items.iter().for_each(|value| item(None, value)),
        _ => {}
    }
    to.push_str(close);
}

/// The first characters of a text.
fn cut(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// The JSON as a tree that opens and closes, and as text to copy.
pub fn tree(value: &Value) -> Html {
    html! { div.json {
        (node(None, value, true))
        details.raw { summary { "As text" } pre { (format!("{value:#}")) } }
    } }
}

fn node(name: Option<&str>, value: &Value, is_first: bool) -> Html {
    let name = html! { @if let Some(name) = name { span.name { (name) } ": " } };
    let items: Vec<(String, &Value)> = match value {
        Value::Object(fields) => fields.iter().map(|(name, value)| (name.clone(), value)).collect(),
        Value::Array(items) => {
            items.iter().enumerate().map(|(at, value)| (at.to_string(), value)).collect()
        }
        _ => return html! { div.leaf { (name) (leaf(value)) } },
    };
    let (open, close) = if value.is_array() { ("[", "]") } else { ("{", "}") };
    if items.is_empty() {
        return html! { div.leaf { (name) (open) (close) } };
    }
    html! { details open[is_first || items.len() <= OPEN] {
        summary { (name) (open) span.size { (items.len()) @if items.len() == 1 { " item" } @else { " items" } } (close) }
        @for (name, value) in &items { (node(Some(name), value, false)) }
    } }
}

fn leaf(value: &Value) -> Html {
    match value {
        // Only these: a link such as `javascript:` runs code.
        Value::String(text) if text.starts_with("https://") || text.starts_with("http://") => {
            html! { a.text href=(text) rel="noopener noreferrer" { (text) } }
        }
        Value::String(text) => html! { span.text { (text) } },
        Value::Number(number) => html! { span.number { (number) } },
        other => html! { span.word { (other) } },
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{line, tree};

    #[test]
    fn a_text_is_never_html_and_only_a_web_address_is_a_link() {
        let value = json!({ "<b>": ["<i>", "javascript:alert(1)", "https://a.test/?b=\"c"], "n": null, "e": {} });
        let page = tree(&value).into_string();
        assert!(!page.contains("<b>") && !page.contains("<i>"), "{page}");
        assert_eq!(page.matches("href=").count(), 1);
        assert!(page.contains(r#"href="https://a.test/?b=&quot;c""#), "{page}");
        assert!(page.contains("3 items"));
    }

    #[test]
    fn a_line_is_short_and_ends_at_a_character() {
        let value =
            json!({ "a": "0123456789".repeat(4), "b": [1, { "c": "two words" }], "d": null });
        assert_eq!(line(&value), "a: 0123456789…, b: [1, {c: two words}], d: null");
        assert!(line(&json!("é ".repeat(300))).ends_with("é …"));
    }
}
