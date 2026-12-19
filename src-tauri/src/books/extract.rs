//! Decode by object ID so the page tree is traversed once. lopdf's page-number API
//! rebuilds that tree on each call; text chunks from a batch don't retain page IDs.
use lopdf::{
    content::{Content, Operation},
    Document, Encoding, Object, ObjectId,
};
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

// Td/TD translate the line matrix, whereas Tm replaces it. A horizontal
// reposition within a line (even a rotated one) need not separate glyphs.
const IDENTITY: [f32; 6] = [1., 0., 0., 1., 0., 0.];

struct TextPosition {
    matrix: [f32; 6],
    leading: f32,
}

impl TextPosition {
    fn translate(&mut self, x: f32, y: f32) {
        let [a, b, c, d, e, f] = &mut self.matrix;
        *e += *a * x + *c * y;
        *f += *b * x + *d * y;
    }

    fn starts_line(&mut self, op: &Operation) -> lopdf::Result<bool> {
        match (op.operator.as_str(), op.operands.as_slice()) {
            ("BT", _) => self.matrix = IDENTITY,
            ("ET", _) => return Ok(true),
            ("TL", [value]) => self.leading = value.as_float()?,
            ("T*" | "'" | "\"", _) => {
                self.translate(0., -self.leading);
                return Ok(true);
            }
            ("Td" | "TD", [x, y]) => {
                let y = y.as_float()?;
                if op.operator == "TD" {
                    self.leading = -y;
                }
                self.translate(x.as_float()?, y);
                return Ok(y != 0.);
            }
            ("Tm", [a, b, c, d, x, y]) => {
                let [u, v, _, _, old_x, old_y] = self.matrix;
                let (x, y) = (x.as_float()?, y.as_float()?);
                self.matrix = [
                    a.as_float()?,
                    b.as_float()?,
                    c.as_float()?,
                    d.as_float()?,
                    x,
                    y,
                ];
                // Project the displacement onto the old baseline's normal.
                return Ok(((y - old_y) * u - (x - old_x) * v).abs() > f32::EPSILON);
            }
            _ => {}
        }
        Ok(false)
    }
}

pub fn page(doc: &Document, id: ObjectId) -> lopdf::Result<String> {
    let encodings = doc
        .get_page_fonts(id)?
        .into_iter()
        .map(|(name, font)| Ok((name, font.get_font_encoding_with_limit(doc, PAGE_LIMIT)?)))
        .collect::<lopdf::Result<HashMap<_, _>>>()?;
    let mut text = String::new();
    let mut current = None;
    let mut position = TextPosition {
        matrix: IDENTITY,
        leading: 0.,
    };
    let content = Content::decode(&doc.get_page_content_with_limit(id, PAGE_LIMIT)?)?;
    for op in content.operations {
        if position.starts_line(&op)? && !text.is_empty() && !text.ends_with('\n') {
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
