use crate::error::{AppError, AppResult};

pub fn collapse_whitespace(text: &str) -> String {
    let mut words = text.split_whitespace();
    let mut out = String::from(words.next().unwrap_or_default());
    for word in words {
        out.push(' ');
        out.push_str(word);
    }
    out
}

pub fn clean_title(title: &str) -> AppResult<String> {
    let mut title = collapse_whitespace(title);
    if title.is_empty() {
        return Err(AppError::Invalid("title cannot be empty".into()));
    }
    if let Some((end, _)) = title.char_indices().nth(200) {
        title.truncate(end);
    }
    Ok(title)
}
