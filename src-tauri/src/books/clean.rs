//! Text cleanup for PDF page extraction.

use std::collections::HashMap;

/// Removes running headers/footers and page numbers, then restores paragraphs.
pub fn clean_pages(pages: &[String]) -> Vec<String> {
    let repeated = repeated_edge_lines(pages);
    pages
        .iter()
        .enumerate()
        .map(|(i, page)| clean_page(page, &repeated, i + 1))
        .collect()
}

/// Lines occurring at an edge on more than 30% of pages, with digits normalized.
fn repeated_edge_lines(pages: &[String]) -> HashMap<String, usize> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    if pages.len() < 4 {
        return counts;
    }
    for page in pages {
        let mut lines = page.lines().map(str::trim).filter(|line| !line.is_empty());
        let (Some(first), Some(last)) = (lines.next(), lines.next_back()) else {
            // An entire page is not evidence of a running header.
            continue;
        };
        let first = normalize_edge(first);
        let last = normalize_edge(last);
        if first != last {
            *counts.entry(last).or_default() += 1;
        }
        *counts.entry(first).or_default() += 1;
    }
    counts.retain(|_, count| *count * 10 > pages.len() * 3);
    counts
}

fn normalize_edge(line: &str) -> String {
    crate::text::collapse_whitespace(line)
        .chars()
        .map(|c| if c.is_ascii_digit() { '0' } else { c })
        .collect()
}

fn strip_edges(page: &str, matches: impl Fn(&str) -> bool) -> &str {
    let (first, rest) = page.split_once('\n').unwrap_or((page, ""));
    let body = if matches(first.trim()) {
        rest.trim_start()
    } else {
        page
    };
    let (rest, last) = body.rsplit_once('\n').unwrap_or(("", body));
    if matches(last.trim()) {
        rest.trim_end()
    } else {
        body
    }
}

fn clean_page(page: &str, repeated: &HashMap<String, usize>, number: usize) -> String {
    let page = page.trim();
    let page_number = |line: &str| line.parse::<usize>() == Ok(number);
    let body = strip_edges(page, |line| {
        !repeated.is_empty()
            && !super::split::is_heading(line)
            && !line.chars().all(|c| c.is_ascii_digit())
            && repeated.contains_key(&normalize_edge(line))
    });
    // Repetition alone cannot distinguish running matter from the only
    // substantive line(s) on a page, even beside a bare page number.
    let content = strip_edges(body, page_number);
    if content.is_empty() && body != page {
        paragraphs(strip_edges(page, page_number))
    } else {
        paragraphs(content)
    }
}

fn paragraphs(text: &str) -> String {
    let mut output = String::new();
    let mut paragraph = String::new();
    let mut previous_hyphen = false;

    let flush = |output: &mut String, paragraph: &mut String| {
        if !paragraph.is_empty() {
            if !output.is_empty() {
                output.push_str("\n\n");
            }
            output.push_str(paragraph.trim());
            paragraph.clear();
        }
    };

    for line in text.lines() {
        let line = crate::text::collapse_whitespace(line);
        if line.is_empty() {
            flush(&mut output, &mut paragraph);
            previous_hyphen = false;
            continue;
        }
        // A chapter heading is its own paragraph: merging it into the body
        // would turn the whole paragraph into the section title.
        if super::split::is_heading(&line) {
            flush(&mut output, &mut paragraph);
            paragraph.push_str(&line);
            flush(&mut output, &mut paragraph);
            previous_hyphen = false;
            continue;
        }
        if previous_hyphen && line.chars().next().is_some_and(char::is_lowercase) {
            paragraph.pop();
        } else if !paragraph.is_empty() {
            paragraph.push(' ');
        }
        paragraph.push_str(&line);
        previous_hyphen = paragraph.ends_with('-')
            && paragraph[..paragraph.len() - 1]
                .chars()
                .next_back()
                .is_some_and(char::is_alphabetic);
    }
    flush(&mut output, &mut paragraph);
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retains_numbers_and_chapter_titles() {
        let pages = (1..=4)
            .map(|n| format!("Chapter {n}\nYear\n1945\nTreaty signed {n}.\nFooter"))
            .collect::<Vec<_>>();
        assert!(clean_pages(&pages)
            .iter()
            .all(|p| p.contains("1945") && p.starts_with("Chapter")));
    }

    #[test]
    fn preserves_numbered_exercises_as_the_only_content() {
        let exercises = (1..=4).map(|n| format!("Exercise {n}")).collect::<Vec<_>>();
        assert_eq!(clean_pages(&exercises), exercises);
        let numbered = (1..=4)
            .map(|n| format!("\nExercise {n}\n\n{n}\n"))
            .collect::<Vec<_>>();
        assert_eq!(clean_pages(&numbered), exercises);
        let footers = (1..=4)
            .map(|n| format!("Exercise {n}\nWorkbook"))
            .collect::<Vec<_>>();
        for (page, exercise) in clean_pages(&footers).iter().zip(&exercises) {
            assert!(page.contains(exercise));
        }
        assert_eq!(clean_pages(&["1".into()]), [""]);
    }

    #[test]
    fn removes_running_headers_footers_and_bare_page_numbers() {
        let pages = (1..=4)
            .map(|n| {
                format!("My Book {n}\n\nBody {n} stays here with enough text.\n\n{n}\nMy Book {n}")
            })
            .collect::<Vec<_>>();
        let cleaned = clean_pages(&pages);
        for (n, page) in (1..=4).zip(cleaned) {
            assert_eq!(page, format!("Body {n} stays here with enough text."));
        }
    }

    #[test]
    fn leaves_short_documents_and_non_edge_repetition_alone() {
        let pages = vec![
            "Same line\nOther line".into(),
            "Same line\nDifferent".into(),
        ];
        assert_eq!(
            clean_pages(&pages),
            ["Same line Other line", "Same line Different"]
        );
        let pages = (0..4)
            .map(|n| format!("Header\nrepeated body\nFooter {n}"))
            .collect::<Vec<_>>();
        assert!(clean_pages(&pages)
            .iter()
            .all(|p| p.contains("repeated body")));
    }

    #[test]
    fn joins_hyphenation_and_collapses_lines_but_keeps_paragraphs() {
        let pages =
            vec!["A hyphen-\nated word and\nwrapped text.\n\nNext   paragraph\ncontinues.".into()];
        assert_eq!(
            clean_pages(&pages),
            ["A hyphenated word and wrapped text.\n\nNext paragraph continues."]
        );
        assert_eq!(
            clean_pages(&["well-known\nword".into()]),
            ["well-known word"]
        );
    }
}
