mod code;
mod find;
mod lang;

use code::File;
use find::{Finding, Limits, Search};
use lang::Lang;
use std::collections::{BTreeMap, HashMap};
use std::ops::RangeInclusive;
use std::path::Path;
use std::process::{Command, ExitCode};

const USAGE: &str = "twice-told [<folder>] [--since <commit>] [--score <n>] [--weight <n>] [--only <path part>] [--tests]\n\
Lists code that is written again under another name. With --since, only where a line changed after the commit has a part.";

struct Asked {
    folder: String,
    since: Option<String>,
    only: String,
    tests: bool,
    limits: Limits,
}

fn asked() -> Result<Asked, String> {
    let mut asked = Asked { folder: ".".into(), since: None, only: String::new(), tests: false, limits: Limits { score: 6.0, weight: 2 } };
    let mut words = std::env::args().skip(1);
    while let Some(word) = words.next() {
        let mut value = || words.next().ok_or(format!("{word} needs a value"));
        match word.as_str() {
            "--since" => asked.since = Some(value()?),
            "--only" => asked.only = value()?,
            "--score" => asked.limits.score = value()?.parse().map_err(|_| "--score needs a number")?,
            "--weight" => asked.limits.weight = value()?.parse().map_err(|_| "--weight needs a whole number")?,
            "--tests" => asked.tests = true,
            _ if word.starts_with('-') => return Err(USAGE.into()),
            _ => asked.folder = word,
        }
    }
    Ok(asked)
}

fn git(folder: &str, args: &[&str]) -> Result<Vec<String>, String> {
    let done = Command::new("git").args(["-C", folder, "-c", "core.quotepath=off"]).args(args).output().map_err(|e| e.to_string())?;
    if !done.status.success() { return Err(String::from_utf8_lossy(&done.stderr).trim().to_string()); }
    Ok(String::from_utf8_lossy(&done.stdout).lines().map(str::to_string).collect())
}

fn read(asked: &Asked) -> Result<Vec<File>, String> {
    let mut paths = git(&asked.folder, &["ls-files", "--cached", "--others", "--exclude-standard"])?;
    paths.sort();
    paths.dedup();
    paths.retain(|p| p.contains(&asked.only) && Lang::of(p).is_some() && (asked.tests || !Lang::is_test(p)));
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get() / 2).max(1);
    let size = paths.len().div_ceil(workers).max(1);
    let mut files: Vec<File> = std::thread::scope(|scope| {
        let parts: Vec<_> = paths.chunks(size)
            .map(|part| std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(scope, move || part.iter().filter_map(|p| one(&asked.folder, p)).collect::<Vec<_>>()).expect("a thread"))
            .collect();
        parts.into_iter().flat_map(|t| t.join().expect("a file is read")).collect()
    });
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

fn one(folder: &str, path: &str) -> Option<File> {
    let text = std::fs::read_to_string(Path::new(folder).join(path)).ok()?;
    if Lang::is_generated(path, &text) { return None; }
    File::read(path.to_string(), Lang::of(path)?, text)
}

type Changes = HashMap<String, Vec<RangeInclusive<usize>>>;

fn changed_since(asked: &Asked) -> Result<Option<Changes>, String> {
    let Some(commit) = &asked.since else { return Ok(None) };
    let mut changes: Changes = HashMap::new();
    let mut path = String::new();
    for line in git(&asked.folder, &["diff", "-U0", "--relative", "--no-color", "--no-ext-diff", "--src-prefix=a/", "--dst-prefix=b/", "--merge-base", commit])? {
        if let Some(name) = line.strip_prefix("+++ b/") { path = name.to_string(); }
        if let Some(lines) = added(&line) { changes.entry(path.clone()).or_default().push(lines); }
    }
    for new in git(&asked.folder, &["ls-files", "--others", "--exclude-standard"])? { changes.insert(new, vec![0..=usize::MAX]); }
    Ok(Some(changes))
}

fn added(header: &str) -> Option<RangeInclusive<usize>> {
    let place = header.strip_prefix("@@ -")?.split_once(" +")?.1.split(' ').next()?;
    let (start, count) = place.split_once(',').unwrap_or((place, "1"));
    let (start, count): (usize, usize) = (start.parse().ok()?, count.parse().ok()?);
    (count > 0).then(|| start..=start + count - 1)
}

fn run() -> Result<(), String> {
    let asked = asked()?;
    let changed = changed_since(&asked)?;
    let files = read(&asked)?;
    let search = Search::new(&files);
    let mut found = search.all(&asked.limits);
    found.retain(|f| changed.as_ref().is_none_or(|c| f.places.iter().any(|p| files[p.file].touched(p.part, c.get(&files[p.file].path)))));
    found.sort_by(|a, b| a.kind.cmp(b.kind).then(b.score.total_cmp(&a.score)).then(a.places.cmp(&b.places)));
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for finding in &found {
        *counts.entry(finding.kind).or_default() += 1;
        print(finding, &files);
    }
    println!("{} files, {} functions; {counts:?}", files.len(), files.iter().map(|f| f.functions.len()).sum::<usize>());
    Ok(())
}

fn print(finding: &Finding, files: &[File]) {
    let places: Vec<String> = finding.places.iter().map(|p| format!("{}:{}", files[p.file].path, files[p.file].parts[p.part].line)).collect();
    let last = finding.places[finding.places.len() - 1];
    println!("{:.1}\t{}\t{}\t{}\t{}", finding.score, finding.kind, finding.name, places.join(" | "), files[last.file].shown(last.part));
}

fn main() -> ExitCode {
    let outcome = std::thread::Builder::new().stack_size(256 << 20).spawn(run).expect("a thread").join().unwrap_or(Err("stopped by a fault".into()));
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::from(2)
        }
    }
}
