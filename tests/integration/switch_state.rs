//! Offline switch inventory and Markdown check (#462).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use syn::visit::{self, Visit};
use syn::{Attribute, Expr, ExprLit, ImplItemConst, ItemConst, Lit, TraitItemConst, Type};

const PAGE: &str = "docs/switch-state.md";
const REGENERATE: &str = "VARIAX_REGENERATE_SWITCH_STATE=1 cargo test --offline --all-features --test integration switch_state::";
const STATE_DISTANCE: usize = 8;

struct Switch {
    name: String,
    file: String,
    path: String,
    state: State,
    reason: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Open,
    Closed,
}

impl State {
    fn word(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Closed => "closed",
        }
    }
}

fn files_in(dir: &Path, extension: &str, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap_or_else(|error| panic!("{}: {error}", dir.display())) {
        let entry = entry.unwrap();
        let path = entry.path();
        let kind = entry.file_type().unwrap();
        if kind.is_dir() && entry.file_name() != "target" {
            files_in(&path, extension, files);
        } else if kind.is_file() && path.extension().is_some_and(|ext| ext == extension) {
            files.push(path);
        }
    }
}

struct SourceSwitches<'a> {
    file: &'a str,
    lines: Vec<&'a str>,
    switches: &'a mut Vec<Switch>,
}

impl SourceSwitches<'_> {
    fn record(
        &mut self,
        name: String,
        ty: &Type,
        expr: &Expr,
        declaration: usize,
        attrs: &[Attribute],
    ) {
        let locked = name.contains("LOCKED");
        if (locked || name.contains("APPROVED"))
            && matches!(ty, Type::Path(ty) if ty.path.is_ident("bool"))
        {
            let location = format!("{}:{declaration}", self.file);
            let Expr::Lit(ExprLit {
                lit: Lit::Bool(value),
                ..
            }) = expr
            else {
                panic!("{location}: {name} must declare a literal bool for {PAGE}");
            };
            let first_line = attrs
                .first()
                .map_or(declaration, |attr| attr.pound_token.span.start().line);
            let comment_start = self.lines[..first_line - 1]
                .iter()
                .rposition(|line| {
                    let line = line.trim_start();
                    !line.starts_with("//") || line.starts_with("//!")
                })
                .map_or(0, |index| index + 1);
            let mut comments = self.lines[comment_start..declaration - 1]
                .iter()
                .filter_map(|line| line.trim_start().strip_prefix("//"))
                .map(|line| line.trim_start_matches('/').trim());
            let path = comments
                .next()
                .and_then(|line| line.strip_prefix("Switch path: "))
                .filter(|path| !path.is_empty())
                .unwrap_or_else(|| panic!("{location}: add a // Switch path: comment for {name}"));
            let mut reason = comments.collect::<Vec<_>>().join(" ");
            if reason.trim().is_empty() {
                reason = self.lines[..comment_start]
                    .iter()
                    .find_map(|line| line.strip_prefix("//! Switch reason: "))
                    .unwrap_or_else(|| panic!("{location}: add a reason comment for {name}"))
                    .to_owned();
            }
            self.switches.push(Switch {
                name,
                file: self.file.to_owned(),
                path: path.to_owned(),
                state: if value.value == locked {
                    State::Closed
                } else {
                    State::Open
                },
                reason,
            });
        }
    }
}

impl<'ast> Visit<'ast> for SourceSwitches<'_> {
    fn visit_item_const(&mut self, item: &'ast ItemConst) {
        self.record(
            item.ident.to_string(),
            &item.ty,
            &item.expr,
            item.const_token.span.start().line,
            &item.attrs,
        );
        visit::visit_item_const(self, item);
    }

    fn visit_impl_item_const(&mut self, item: &'ast ImplItemConst) {
        self.record(
            item.ident.to_string(),
            &item.ty,
            &item.expr,
            item.const_token.span.start().line,
            &item.attrs,
        );
        visit::visit_impl_item_const(self, item);
    }

    fn visit_trait_item_const(&mut self, item: &'ast TraitItemConst) {
        if let Some((_, expr)) = &item.default {
            self.record(
                item.ident.to_string(),
                &item.ty,
                expr,
                item.const_token.span.start().line,
                &item.attrs,
            );
        }
        visit::visit_trait_item_const(self, item);
    }
}

fn switches(root: &Path) -> Vec<Switch> {
    let mut files = Vec::new();
    for dir in ["src", "crates"] {
        files_in(&root.join(dir), "rs", &mut files);
    }
    let mut switches = Vec::new();
    for file in files {
        let relative = file.strip_prefix(root).unwrap().to_string_lossy();
        let relative = relative.replace('\\', "/");
        let source = fs::read_to_string(&file).unwrap();
        if !source.contains("LOCKED") && !source.contains("APPROVED") {
            continue;
        }
        let syntax = syn::parse_file(&source).unwrap_or_else(|error| panic!("{relative}: {error}"));
        SourceSwitches {
            file: &relative,
            lines: source.lines().collect(),
            switches: &mut switches,
        }
        .visit_file(&syntax);
    }
    switches.sort_by(|a, b| (&a.name, &a.file).cmp(&(&b.name, &b.file)));
    assert!(!switches.is_empty(), "No switch declarations found");
    switches
}

fn render(switches: &[Switch]) -> String {
    let mut page = format!(
        "# Compile-time switch state\n\n\
         Generated from Rust source. Regenerate from the repository root with\n\n\
         ```sh\n{REGENERATE}\n```\n\n\
         Each row gives the state of one switch. An open switch leaves any other\n\
         required gates, route capabilities and confirmations in effect.\n\n\
         | Constant | Source file | User-visible path | State | Reason in source |\n\
         | --- | --- | --- | --- | --- |\n"
    );
    for switch in switches {
        writeln!(
            page,
            "| `{}` | [`{}`](../{}) | {} | {} | {} |",
            switch.name,
            switch.file,
            switch.file,
            switch.path.replace('|', "\\|"),
            switch.state.word(),
            switch.reason.replace('|', "\\|")
        )
        .unwrap();
    }
    page
}

fn check_sentence(
    words: &[(usize, &str)],
    by_name: &BTreeMap<&str, Vec<&Switch>>,
    file: &str,
    failures: &mut Vec<String>,
) {
    for (index, &(line, name)) in words.iter().enumerate() {
        let Some(candidates) = by_name.get(name) else {
            continue;
        };
        let nearby = &words
            [index.saturating_sub(STATE_DISTANCE)..(index + STATE_DISTANCE + 1).min(words.len())];
        let offset = index.min(STATE_DISTANCE);
        // Prefer the following state when both words are equally close.
        let Some((_, state)) = nearby
            .iter()
            .enumerate()
            .filter_map(|(position, &(_, word))| {
                let state = if word.eq_ignore_ascii_case("open") {
                    State::Open
                } else if word.eq_ignore_ascii_case("closed") {
                    State::Closed
                } else {
                    return None;
                };
                Some(((position.abs_diff(offset), position < offset), state))
            })
            .min_by_key(|&(distance, _)| distance)
        else {
            continue;
        };
        let qualified = candidates
            .iter()
            .find(|switch| words.iter().any(|&(_, word)| word == switch.file));
        let first = candidates[0];
        if let Some(switch) = qualified.or_else(|| {
            candidates
                .iter()
                .all(|switch| switch.state == first.state)
                .then_some(&first)
        }) {
            if state != switch.state {
                failures.push(format!(
                    "{file}:{line}: {name} is written as {} but is {} in {}",
                    state.word(),
                    switch.state.word(),
                    switch.file
                ));
            }
        } else {
            failures.push(format!(
                "{file}:{line}: {name} has different states in multiple files. Name its source file or link to {PAGE}."
            ));
        }
    }
}

fn check_markdown(
    source: &str,
    by_name: &BTreeMap<&str, Vec<&Switch>>,
    file: &str,
    failures: &mut Vec<String>,
) {
    let mut words = Vec::new();
    for (index, line) in source.lines().enumerate() {
        let line = line.trim();
        let table = line.starts_with('|');
        if line.is_empty()
            || table
            || line.starts_with(['#', '>'])
            || line.starts_with("```")
            || line.starts_with("~~~")
            || line.starts_with("- ")
            || line.starts_with("* ")
        {
            check_sentence(&words, by_name, file, failures);
            words.clear();
        }
        let mut raw_words = line.split_whitespace().peekable();
        while let Some(raw_word) = raw_words.next() {
            for word in raw_word
                .split(|ch: char| !(ch.is_alphanumeric() || matches!(ch, '_' | '-' | '/' | '.')))
            {
                let word = word.trim_end_matches('.');
                if !word.is_empty() && word != "-" {
                    words.push((index + 1, word.trim_start_matches("../")));
                }
            }
            let next = raw_words.peek().copied().unwrap_or("");
            let end = raw_word.trim_end_matches(['*', '`', ')', ']', '"']);
            if end.ends_with(['!', '?']) || (end.ends_with('.') && !next.starts_with('|')) {
                check_sentence(&words, by_name, file, failures);
                words.clear();
            }
        }
        if table {
            check_sentence(&words, by_name, file, failures);
            words.clear();
        }
    }
    check_sentence(&words, by_name, file, failures);
}

#[test]
fn switch_state_matches_source_and_markdown() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let switches = switches(root);
    let expected = render(&switches);
    let page = root.join(PAGE);
    if std::env::var("VARIAX_REGENERATE_SWITCH_STATE").as_deref() == Ok("1") {
        fs::write(&page, &expected).unwrap();
    }
    assert!(
        fs::read_to_string(&page).is_ok_and(|committed| committed == expected),
        "{PAGE} differs from the Rust switches. From the repository root run:\n{REGENERATE}"
    );

    let mut by_name = BTreeMap::<&str, Vec<&Switch>>::new();
    for switch in &switches {
        by_name.entry(&switch.name).or_default().push(switch);
    }
    let mut files = [
        "AGENTS.md",
        "README.md",
        "CODE_GUIDELINES.md",
        "CONTRIBUTING.md",
    ]
    .map(|file| root.join(file))
    .to_vec();
    files_in(&root.join("docs"), "md", &mut files);
    files.sort();
    let mut failures = Vec::new();
    for file in files {
        if file != page {
            let relative = file.strip_prefix(root).unwrap().display().to_string();
            check_markdown(
                &fs::read_to_string(file).unwrap(),
                &by_name,
                &relative,
                &mut failures,
            );
        }
    }
    assert!(
        failures.is_empty(),
        "Switch state disagrees with the source. Fix the statements or link to {PAGE}.\n{}\n\
         Regenerate the inventory after a source change with:\n{REGENERATE}",
        failures.join("\n")
    );
}
