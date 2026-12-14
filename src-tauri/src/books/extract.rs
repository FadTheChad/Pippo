//! Decode by object ID so the page tree is traversed once. lopdf's page-number API
//! rebuilds that tree on each call; text chunks from a batch don't retain page IDs.
use lopdf::{content::Content, Document, Encoding, Object, ObjectId};
use std::collections::HashMap;

const PAGE_LIMIT: usize = 32 * 1024 * 1024;

fn append(text: &mut String, enc: &Encoding<'_>, values: &[Object]) -> lopdf::Result<()> {
    for value in values {
        match value {
            Object::String(bytes, _) => enc.write_to_string(bytes, text)?,
            Object::Array(parts) => {
                append(text, enc, parts)?;
                text.push(' ');
            }
            Object::Integer(space) if *space < -100 => text.push(' '),
            _ => {}
        }
    }
    Ok(())
}

pub fn page(doc: &Document, id: ObjectId) -> lopdf::Result<String> {
    let encodings = doc
        .get_page_fonts(id)?
        .into_iter()
        .map(|(name, font)| Ok((name, font.get_font_encoding_with_limit(doc, PAGE_LIMIT)?)))
        .collect::<lopdf::Result<HashMap<_, _>>>()?;
    let mut text = String::new();
    let mut current = None;
    let content = Content::decode(&doc.get_page_content_with_limit(id, PAGE_LIMIT)?)?;
    for op in content.operations {
        if matches!(op.operator.as_str(), "T*" | "ET" | "'" | "\"")
            && !text.is_empty()
            && !text.ends_with('\n')
        {
            text.push('\n');
        }
        match op.operator.as_str() {
            "Tf" => {
                current = op
                    .operands
                    .first()
                    .and_then(|v| v.as_name().ok())
                    .and_then(|name| encodings.get(name))
            }
            "Tj" | "TJ" | "'" => {
                if let Some(enc) = current {
                    append(&mut text, enc, &op.operands)?;
                }
            }
            "\"" => {
                if let (Some(enc), Some(value)) = (current, op.operands.get(2)) {
                    append(&mut text, enc, std::slice::from_ref(value))?;
                }
            }
            _ => {}
        }
    }
    Ok(text)
}
