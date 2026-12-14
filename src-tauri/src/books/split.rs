//! Deterministic chapter splitting from an outline or page headings.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftSection {
    /// Index into the returned section list.
    pub parent: Option<usize>,
    pub depth: i64,
    pub title: String,
    pub start_page: i64,
    pub end_page: i64,
    pub text: String,
    /// UTF-8 byte offset of each non-empty source page in this section's own text.
    pub page_starts: Vec<(usize, usize)>,
}

#[derive(Debug)]
struct Entry {
    title: String,
    depth: i64,
    start: usize,
    end: usize,
}

/// Splits cleaned, 1-based page text into chapters and optional subsections.
pub fn split(pages: &[String], outline: &[(String, usize, usize)]) -> Vec<DraftSection> {
    let entries = outline_entries(outline, pages.len());
    if entries.len() >= 2 {
        return from_entries(pages, entries);
    }
    let headings = heading_entries(pages);
    if headings.len() >= 2 {
        return from_entries(pages, headings);
    }
    pages
        .chunks(20)
        .enumerate()
        .map(|(index, _)| {
            let start = index * 20 + 1;
            let end = (start + 19).min(pages.len());
            let (text, page_starts) = page_text(pages, start, end);
            DraftSection {
                parent: None,
                depth: 0,
                title: format!("Pages {start}–{end}"),
                start_page: start as i64,
                end_page: end as i64,
                text,
                page_starts,
            }
        })
        .collect()
}

fn outline_entries(outline: &[(String, usize, usize)], page_count: usize) -> Vec<Entry> {
    let mut usable: Vec<(usize, String, i64, usize)> = outline
        .iter()
        .filter_map(|(title, level, page)| {
            let title = crate::text::collapse_whitespace(title);
            ((*level == 1 || *level == 2) && !title.is_empty() && *page >= 1 && *page <= page_count)
                .then_some((*page, title, (*level - 1) as i64, *page))
        })
        .collect();
    usable.sort_by_key(|(page, _, _, original)| (*page, *original));

    let mut has_chapter = false;
    usable.retain(|(_, _, depth, _)| {
        if *depth == 0 {
            has_chapter = true;
            true
        } else {
            has_chapter
        }
    });
    // Page-level extraction cannot separate siblings sharing a destination.
    usable.dedup_by(|later, first| {
        if later.0 != first.0 || later.2 != first.2 {
            return false;
        }
        first.1.push_str(" / ");
        first.1.push_str(&later.1);
        true
    });
    usable
        .iter()
        .enumerate()
        .map(|(index, (_, title, depth, start))| {
            let end = usable[index + 1..]
                .iter()
                .find(|(_, _, next_depth, _)| next_depth <= depth)
                .map_or(page_count, |(_, _, _, page)| page.saturating_sub(1))
                .max(*start);
            Entry {
                title: title.clone(),
                depth: *depth,
                start: *start,
                end,
            }
        })
        .collect()
}

fn from_entries(pages: &[String], entries: Vec<Entry>) -> Vec<DraftSection> {
    let mut sections = Vec::new();
    if entries[0].start > 1 {
        add_front_matter(pages, entries[0].start - 1, &mut sections);
    }
    let mut current_chapter = None;
    for (index, entry) in entries.iter().enumerate() {
        let parent = if entry.depth == 1 {
            current_chapter
        } else {
            None
        };
        let own_end = entries
            .get(index + 1)
            .map_or(entry.end, |next| next.start.saturating_sub(1));
        let (text, page_starts) = if own_end >= entry.start {
            page_text(pages, entry.start, own_end.min(entry.end))
        } else {
            (String::new(), Vec::new())
        };
        let position = sections.len();
        sections.push(DraftSection {
            parent,
            depth: entry.depth,
            title: entry.title.clone(),
            start_page: entry.start as i64,
            end_page: entry.end as i64,
            text,
            page_starts,
        });
        if entry.depth == 0 {
            current_chapter = Some(position);
        }
    }
    sections
}

fn heading_entries(pages: &[String]) -> Vec<Entry> {
    let headings: Vec<(usize, String)> = pages
        .iter()
        .enumerate()
        .filter_map(|(index, page)| {
            page.lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .take(3)
                .find(|line| is_heading(line))
                .map(|line| (index + 1, line.to_owned()))
        })
        .collect();
    headings
        .iter()
        .enumerate()
        .map(|(index, (start, title))| Entry {
            title: title.clone(),
            depth: 0,
            start: *start,
            end: headings
                .get(index + 1)
                .map_or(pages.len(), |(page, _)| page.saturating_sub(1))
                .max(*start),
        })
        .collect()
}

pub(crate) fn is_heading(line: &str) -> bool {
    let lower = line.to_lowercase();
    for prefix in ["chapter", "part", "book"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if !rest.starts_with(char::is_whitespace) {
                continue;
            }
            let rest = rest.trim_start();
            let token = rest
                .split(|c: char| !(c.is_ascii_alphanumeric()))
                .next()
                .unwrap_or_default();
            let numbered = !token.is_empty() && token.chars().all(|c| c.is_ascii_digit());
            let roman = !token.is_empty()
                && token
                    .chars()
                    .all(|c| matches!(c, 'i' | 'v' | 'x' | 'l' | 'c' | 'd' | 'm'));
            let word = matches!(
                token,
                "one"
                    | "two"
                    | "three"
                    | "four"
                    | "five"
                    | "six"
                    | "seven"
                    | "eight"
                    | "nine"
                    | "ten"
                    | "eleven"
                    | "twelve"
                    | "thirteen"
                    | "fourteen"
                    | "fifteen"
                    | "sixteen"
                    | "seventeen"
                    | "eighteen"
                    | "nineteen"
                    | "twenty"
            );
            return numbered || roman || word;
        }
    }

    if line.chars().count() >= 80 {
        return false;
    }
    let bytes = line.as_bytes();
    let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
    if !(1..=2).contains(&digits) {
        return false;
    }
    let mut rest = &line[digits..];
    if let Some(after_dot) = rest.strip_prefix('.') {
        rest = after_dot;
    }
    if !rest.starts_with(char::is_whitespace) {
        return false;
    }
    rest.trim_start()
        .chars()
        .next()
        .is_some_and(char::is_uppercase)
}

fn add_front_matter(pages: &[String], end: usize, sections: &mut Vec<DraftSection>) {
    let (text, page_starts) = page_text(pages, 1, end);
    if !text.is_empty() {
        sections.push(DraftSection {
            parent: None,
            depth: 0,
            title: "Front matter".into(),
            start_page: 1,
            end_page: end as i64,
            text,
            page_starts,
        });
    }
}

fn page_text(pages: &[String], start: usize, end: usize) -> (String, Vec<(usize, usize)>) {
    let mut text = String::new();
    let mut spans = Vec::new();
    for (i, p) in pages[start - 1..end].iter().enumerate() {
        let p = p.trim();
        if p.is_empty() {
            continue;
        }
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        spans.push((text.len(), i + start));
        text.push_str(p);
    }
    (text, spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pages(count: usize) -> Vec<String> {
        (1..=count).map(|n| format!("page {n}")).collect()
    }

    fn outline_entry(title: &str, level: usize, page: usize) -> (String, usize, usize) {
        (title.into(), level, page)
    }

    #[test]
    fn common_destinations_have_one_text_owner() {
        let out = split(
            &pages(3),
            &[
                outline_entry("Chapter", 1, 1),
                outline_entry("A", 2, 1),
                outline_entry("B", 2, 1),
            ],
        );
        assert_eq!(
            out.iter()
                .map(|s| s.text.matches("page 1").count())
                .sum::<usize>(),
            1
        );
    }

    #[test]
    fn outline_ranges_stop_at_same_or_shallower_levels() {
        let outline = vec![
            outline_entry("One", 1, 2),
            outline_entry("One A", 2, 4),
            outline_entry("ignored", 3, 5),
            outline_entry("One B", 2, 6),
            outline_entry("Two", 1, 8),
        ];
        let mut source = pages(9);
        source[0].clear();
        let sections = split(&source, &outline);
        assert_eq!(sections.len(), 4);
        assert_eq!((sections[0].start_page, sections[0].end_page), (2, 7));
        assert_eq!(sections[0].text, "page 2\n\npage 3");
        assert_eq!(sections[1].parent, Some(0));
        assert_eq!((sections[1].start_page, sections[1].end_page), (4, 5));
        assert_eq!(sections[1].text, "page 4\n\npage 5");
        assert_eq!(sections[2].text, "page 6\n\npage 7");
        assert_eq!((sections[3].start_page, sections[3].end_page), (8, 9));
    }

    #[test]
    fn invalid_outline_pages_are_dropped_and_order_is_by_page() {
        let outline = vec![
            outline_entry("bad", 1, 0),
            outline_entry("Two", 1, 4),
            outline_entry("bad too", 2, 99),
            outline_entry("One", 1, 2),
        ];
        let mut source = pages(5);
        source[0].clear();
        let sections = split(&source, &outline);
        assert_eq!(
            sections
                .iter()
                .map(|s| s.title.as_str())
                .collect::<Vec<_>>(),
            ["One", "Two"]
        );
        assert_eq!(sections[0].end_page, 3);
    }

    #[test]
    fn front_matter_requires_meaningful_text() {
        let mut text = pages(3);
        text[0] = "word ".repeat(126);
        let outline = vec![outline_entry("One", 1, 2), outline_entry("Two", 1, 3)];
        let sections = split(&text, &outline);
        assert_eq!(sections[0].title, "Front matter");
        assert_eq!(sections[0].parent, None);
        assert_eq!(sections[1].parent, None);
        let mut source = pages(3);
        source[0].clear();
        let sections = split(&source, &outline);
        assert_eq!(sections[0].title, "One");
    }

    #[test]
    fn heuristic_recognizes_chapters_and_short_numbered_headings() {
        let mut text = pages(6);
        text[0].clear();
        text[1] = "Preface\nChapter IV: Beginning\nbody".into();
        text[3] = "12. Éclairage\nbody".into();
        let sections = split(&text, &[]);
        assert_eq!(sections.len(), 2);
        assert_eq!(sections[0].title, "Chapter IV: Beginning");
        assert_eq!((sections[0].start_page, sections[0].end_page), (2, 3));
        assert_eq!(sections[1].title, "12. Éclairage");
        assert!(is_heading("part twenty title"));
        assert!(is_heading("Book 2"));
        assert!(is_heading("Chapter twenty one"));
        assert!(!is_heading("Chapter twentyone"));
        assert!(!is_heading("123. Too many digits"));
        assert!(!is_heading("3. lowercase"));
    }

    #[test]
    fn fewer_than_two_headings_fall_back_to_twenty_page_chunks() {
        let mut text = pages(41);
        text[0] = "Chapter 1 only".into();
        let sections = split(&text, &[]);
        assert_eq!(
            sections
                .iter()
                .map(|s| s.title.as_str())
                .collect::<Vec<_>>(),
            ["Pages 1–20", "Pages 21–40", "Pages 41–41"]
        );
        assert!(sections[1].text.starts_with("page 21"));
        assert_eq!(sections[2].text, "page 41");
    }
}
