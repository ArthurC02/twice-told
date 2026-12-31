mod code;
mod find;
mod lang;
mod repo;
mod shape;

use code::File;
use find::{Finding, Limits, Place, Search};
use std::collections::BTreeMap;
use std::process::ExitCode;
use std::thread;

const USAGE: &str = "twice-told [<folder>] [--since <commit>] [--score <n>] [--weight <n>] [--only <path part>] [--tests]\n\
Lists code that is written again under another name. With --since, only where a line changed after the commit has a part.";
const SEARCH_STACK: usize = 256 << 20;

struct Asked {
    folder: Option<String>,
    since: Option<String>,
    only: String,
    tests: bool,
    limits: Limits,
}

fn asked() -> Result<Asked, String> {
    let limits = Limits { score: 6.0, weight: 2 };
    let mut asked = Asked { folder: None, since: None, only: String::new(), tests: false, limits };
    let mut words = std::env::args().skip(1);
    while let Some(word) = words.next() {
        let mut value = || words.next().ok_or(format!("{word} needs a value"));
        match word.as_str() {
            "--since" => asked.since = Some(value()?),
            "--only" => asked.only = value()?,
            "--score" => asked.limits.score = value()?.parse().map_err(|_| "--score needs a number")?,
            "--weight" => asked.limits.weight = value()?.parse().map_err(|_| "--weight needs a whole number")?,
            "--tests" => asked.tests = true,
            _ if word.starts_with('-') || asked.folder.is_some() => return Err(USAGE.into()),
            _ => asked.folder = Some(word),
        }
    }
    Ok(asked)
}

fn run() -> Result<(), String> {
    let asked = asked()?;
    let folder = asked.folder.as_deref().unwrap_or(".");
    let changes = asked.since.as_ref().map(|commit| repo::changes(folder, commit)).transpose()?;
    let (files, unread) = repo::files(folder, &asked.only, asked.tests)?;
    let mut found = Search::new(&files).all(&asked.limits);
    if let Some(changes) = &changes {
        found.retain(|f| f.places.iter().any(|p| changes.touch(&files[p.file], p.part)));
    }
    found.sort_by(|a, b| a.kind.cmp(b.kind).then(b.score.total_cmp(&a.score)).then(a.places.cmp(&b.places)));
    print(&found, &files);
    for file in files.iter().filter(|f| !f.is_whole) {
        eprintln!("read in part, its syntax is not understood: {}", file.path);
    }
    for problem in unread {
        eprintln!("not read: {problem}");
    }
    Ok(())
}

fn print(found: &[Finding], files: &[File]) {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for finding in found {
        *counts.entry(finding.kind).or_default() += 1;
        println!("{}", row(finding, files));
    }
    let functions: usize = files.iter().map(|f| f.functions.len()).sum();
    println!("{} files, {functions} functions; {counts:?}", files.len());
}

fn row(finding: &Finding, files: &[File]) -> String {
    let shown = |p: &Place| format!("{}:{}", files[p.file].path, files[p.file].parts[p.part].line);
    let places: Vec<String> = finding.places.iter().map(shown).collect();
    let last = finding.places[finding.places.len() - 1];
    let code = files[last.file].shown(last.part);
    format!("{:.1}\t{}\t{}\t{}\t{code}", finding.score, finding.kind, finding.name, places.join(" | "))
}

fn main() -> ExitCode {
    let work = thread::Builder::new().stack_size(SEARCH_STACK).spawn(run).expect("a thread");
    match work.join().unwrap_or(Err("stopped by a fault".into())) {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::from(2)
        }
    }
}
