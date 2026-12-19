//! Read-only, grant-scoped discovery. A recursive scan never populates the
//! per-turn edit cache: the model must inspect a specific file before editing.
use super::{project_error, Grant, ProjectTools, ToolBudget};
use crate::ai::project_files::read_at;
use crate::error::{AppError, AppResult};
use globset::{GlobBuilder, GlobMatcher};
use regex::{Regex, RegexBuilder};
use rig::tool::{Tool, ToolContext, ToolExecutionError};
use serde::Deserialize;
use serde_json::{json, Value};

const MAX_SEARCH_BYTES: usize = 16 * 1024 * 1024;
const MAX_FILES: usize = 4096;
const MAX_PATTERN: usize = 512;
const MAX_QUERY: usize = 1024;
const MAX_CONTEXT: usize = 3;

fn invalid(s: &str) -> AppError {
    AppError::Invalid(s.to_owned())
}

fn matcher(pattern: &str) -> AppResult<GlobMatcher> {
    if pattern.len() > MAX_PATTERN
        || pattern.starts_with('/')
        || pattern.contains(['\\', ':'])
        || pattern.chars().any(char::is_control)
        || pattern.split('/').any(|p| matches!(p, "" | "." | ".."))
    {
        return Err(invalid(
            "Use a project-relative glob of at most 512 bytes with / separators, e.g. src/**/*.rs.",
        ));
    }
    GlobBuilder::new(pattern)
        .literal_separator(true)
        .build()
        .map(|glob| glob.compile_matcher())
        .map_err(|_| invalid("Invalid glob. Use * within one directory or ** across directories."))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct GlobArgs {
    pattern: String,
    dir: Option<String>,
    offset: Option<usize>,
}
pub(super) struct Glob(pub(super) ProjectTools);
impl Tool for Glob {
    const NAME: &'static str = "project_glob";
    type Args = GlobArgs;
    type Error = AppError;
    type Output = Value;
    fn map_error(&self, error: AppError) -> ToolExecutionError {
        project_error(error)
    }
    fn description(&self) -> String {
        "Discover project files by root-relative glob, e.g. src/**/*.vue or **/*.{rs,ts}. Optional dir narrows the walk, not the pattern. Hidden, generated and ignored files are skipped. Pass nextOffset as offset; if scanLimited, narrow dir.".into()
    }
    fn parameters(&self) -> Value {
        json!({"type":"object","properties":{
 "pattern":{"type":"string","minLength":1,"maxLength":MAX_PATTERN},"dir":{"type":"string","description":"Optional project subdirectory"},"offset":{"type":"integer","minimum":0}},"required":["pattern"],"additionalProperties":false})
    }
    async fn call(&self, _: &mut ToolContext, args: Self::Args) -> AppResult<Value> {
        self.0
            .run(move |grant, budget| {
                let pattern = matcher(&args.pattern)?;
                let dir = args.dir.as_deref().unwrap_or_default();
                let mut page = Page::new(args.offset);
                let limited = grant.walk(dir, |path, _, _| {
                    Ok(!pattern.is_match(path) || page.push(|| Value::String(path.into())))
                })?;
                page.finish(
                    budget,
                    json!({"pattern":args.pattern,"dir":dir,"scanLimited":limited}),
                    "entries",
                )
            })
            .await
    }
}

// Collect one extra hit to distinguish the final page from a full page. All I/O
// happens before acquiring the shared serialized-result budget lock.
struct Page {
    offset: usize,
    skip: usize,
    rows: Vec<Value>,
}
impl Page {
    fn new(offset: Option<usize>) -> Self {
        let offset = offset.unwrap_or_default();
        Self {
            offset,
            skip: offset,
            rows: Vec::new(),
        }
    }
    fn push(&mut self, make: impl FnOnce() -> Value) -> bool {
        if self.skip > 0 {
            self.skip -= 1;
            return true;
        }
        self.rows.push(make());
        self.rows.len() <= crate::ai::library::LIST_LIMIT
    }
    fn finish(self, budget: &ToolBudget, base: Value, key: &str) -> AppResult<Value> {
        budget.rows(base, key, Some(self.offset), self.rows.into_iter())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct GrepArgs {
    query: String,
    pattern: Option<String>,
    dir: Option<String>,
    regex: Option<bool>,
    case_sensitive: Option<bool>,
    context: Option<usize>,
    offset: Option<usize>,
}
pub(super) struct Grep(pub(super) ProjectTools);
impl Tool for Grep {
    const NAME: &'static str = "project_grep";
    type Args = GrepArgs;
    type Error = AppError;
    type Output = Value;
    fn map_error(&self, error: AppError) -> ToolExecutionError {
        project_error(error)
    }
    fn description(&self) -> String {
        "Recursively search eligible UTF-8 files. One hit per matching line, with project path, one-based line, character offset and surrounding lines. Literal and case-sensitive by default; regex uses Rust syntax, per line. Use nextOffset for more hits, narrow dir or pattern on scanLimited. Read a matched file with project_read before editing it.".into()
    }
    fn parameters(&self) -> Value {
        json!({"type":"object","properties":{
 "query":{"type":"string","minLength":1,"maxLength":MAX_QUERY},"pattern":{"type":"string","description":"Optional root-relative glob, e.g. **/*.ts"},"dir":{"type":"string"},"offset":{"type":"integer","minimum":0},"context":{"type":"integer","minimum":0,"maximum":MAX_CONTEXT,"description":"Lines before and after each match (default 1)"},"regex":{"type":"boolean"},"caseSensitive":{"type":"boolean"}},"required":["query"],"additionalProperties":false})
    }
    async fn call(&self, _: &mut ToolContext, args: Self::Args) -> AppResult<Value> {
        self.0
            .run(move |grant, budget| grep(grant, budget, args))
            .await
    }
}

fn grep(grant: &Grant, budget: &ToolBudget, args: GrepArgs) -> AppResult<Value> {
    let context = args.context.unwrap_or(1);
    if context > MAX_CONTEXT {
        return Err(invalid("Use 0 to 3 lines of context."));
    }
    if args.query.is_empty() || args.query.len() > MAX_QUERY || args.query.contains(['\r', '\n']) {
        return Err(invalid("Provide a single-line query of 1 to 1024 bytes."));
    }
    let expression = if args.regex.unwrap_or(false) {
        args.query.clone()
    } else {
        regex::escape(&args.query)
    };
    let query = RegexBuilder::new(&expression)
        .size_limit(2 * 1024 * 1024)
        .dfa_size_limit(2 * 1024 * 1024)
        .case_insensitive(!args.case_sensitive.unwrap_or(true))
        .build()
        .map_err(|_| {
            invalid(
                "Invalid or overly complex regular expression. Simplify it or use literal text.",
            )
        })?;
    let pattern = args.pattern.as_deref().map(matcher).transpose()?;
    let dir = args.dir.as_deref().unwrap_or_default();
    let mut page = Page::new(args.offset);
    let mut files = 0;
    let mut bytes = 0;
    let mut limited = false;
    let walked_to_limit = grant.walk(dir, |path, parent, name| {
        if pattern.as_ref().is_some_and(|m| !m.is_match(path)) {
            return Ok(true);
        }
        if files >= MAX_FILES || bytes >= MAX_SEARCH_BYTES {
            limited = true;
            return Ok(false);
        }
        files += 1;
        // Count bytes even for binary files that fail UTF-8 decoding.
        let Ok(meta) = parent.symlink_metadata(name) else {
            return Ok(true);
        };
        if meta.len() > crate::ai::project_files::MAX_BYTES as u64 {
            return Ok(true);
        }
        bytes += meta.len() as usize;
        if bytes > MAX_SEARCH_BYTES {
            limited = true;
            return Ok(false);
        }
        let text = match read_at(parent, name) {
            Ok((s, _)) => s,
            Err(AppError::Invalid(_) | AppError::NotFound(_)) => return Ok(true),
            Err(e) => return Err(e),
        };
        Ok(search_file(&mut page, path, &text, &query, context))
    })?;
    let mut result = json!({"dir":dir,"query":args.query,"scanLimited":limited||walked_to_limit});
    if let Some(pattern) = args.pattern {
        result["pattern"] = json!(pattern)
    }
    page.finish(budget, result, "matches")
}

fn search_file(page: &mut Page, path: &str, text: &str, query: &Regex, context: usize) -> bool {
    let mut byte = 0;
    let mut offset = 0;
    for (index, raw) in text.split_inclusive('\n').enumerate() {
        let line = raw.trim_end_matches(['\n', '\r']);
        if let Some(hit) = query.find(line) {
            if !page.push(||{
 let start=byte+hit.start();
 let prev=&text[..byte];
 let next=&text[byte+raw.len()..];
 let left=prev.match_indices('\n').rev().nth(context).map_or(0,|(i,_)|i+1);
 let right=if context==0 {byte+line.len()}else{next.match_indices('\n').nth(context-1).map_or(text.len(),|(i,_)|byte+raw.len()+i)};
 let prior=&text[left..start];
 let tail=&text[start..right];
 let first=prior.char_indices().rev().nth(159).map_or(0,|(i,_)|i);
 let last=tail.char_indices().nth(320).map_or(tail.len(),|(i,_)|i);
 json!({"path":path,"line":index+1,"offset":offset+line[..hit.start()].chars().count(),"snippet":&text[left+first..start+last]})
 }){return false;}
        }
        byte += raw.len();
        offset += raw.chars().count();
    }
    true
}

#[cfg(test)]
mod tests {
    use super::super::tests::writable_tools;
    use super::*;
    use rig::serve::adapters::ToolAdapter;
    use std::fs;
    #[tokio::test]
    async fn discovery_pages_are_stable_and_grep_does_not_grant_edit_authority() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("src/deep")).unwrap();
        fs::write(root.join(".gitignore"), "**/omit.vue\n").unwrap();
        fs::write(root.join("src/omit.vue"), "Draw()\n").unwrap();
        for i in 0..11 {
            fs::write(
                root.join(format!("src/deep/{i:02}.vue")),
                "界\r\n  Draw()\r\nend\n",
            )
            .unwrap()
        }
        fs::write(root.join("src/style.css"), "Draw()\n").unwrap();
        let tools = writable_tools(&dir, 20000);
        let glob = ToolAdapter::new(Glob(tools.clone()));
        let grep = ToolAdapter::new(Grep(tools.clone()));
        let mut offset = 0;
        let mut files = Vec::new();
        loop {
            let r = glob
                .run(json!({"pattern":"src/**/*.vue","offset":offset}))
                .await
                .unwrap();
            let data = r.as_json().unwrap();
            files.extend(data["entries"].as_array().unwrap().iter().cloned());
            let Some(next) = data["nextOffset"].as_u64() else {
                break;
            };
            assert!(next > offset);
            offset = next;
        }
        assert_eq!(
            files,
            (0..11)
                .map(|i| json!(format!("src/deep/{i:02}.vue")))
                .collect::<Vec<_>>()
        );
        let r=grep.run(json!({"query":"^ +draw[(]","regex":true,"caseSensitive":false,"pattern":"**/*.vue","dir":"src","offset":9})).await.unwrap();
        let hits = &r.as_json().unwrap()["matches"];
        assert_eq!(hits.as_array().unwrap().len(), 2);
        assert_eq!(hits[0]["path"], files[9]);
        assert_eq!(hits[0]["line"], 2);
        assert_eq!(hits[0]["offset"], 3);
        assert!(hits[0]["snippet"]
            .as_str()
            .unwrap()
            .contains("界\r\n  Draw()\r\nend"));
        assert!(tools
            .project
            .propose(files[9].as_str().unwrap(), "new".into())
            .is_err());
        let one = grep
            .run(json!({"query":"Draw()","pattern":"**/*.css","context":0}))
            .await
            .unwrap();
        assert_eq!(one.as_json().unwrap()["matches"][0]["snippet"], "Draw()");
        assert!(glob.run(json!({"pattern":"../*.rs"})).await.is_err());
        assert!(grep.run(json!({"regex":true,"query":"["})).await.is_err());
        assert!(grep.run(json!({"query":"draw","context":4})).await.is_err());
    }
    #[test]
    fn bounded_snippets_and_offsets_on_long_unicode_lines() {
        let mut page = Page::new(None);
        let text = format!("{}HIT{}\nlast", "界".repeat(800), "î".repeat(800));
        search_file(&mut page, "file", &text, &Regex::new("HIT").unwrap(), 0);
        assert_eq!(page.rows[0]["offset"], 800);
        let result = page.rows[0]["snippet"].as_str().unwrap();
        assert!(result.contains("HIT"));
        assert!(result.chars().count() <= 480);
    }
}
