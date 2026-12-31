use crate::code::File;
use crate::lang::Lang;
use std::collections::HashMap;
use std::io::ErrorKind;
use std::ops::RangeInclusive;
use std::path::Path;
use std::process::Command;
use std::thread;

const READER_STACK: usize = 64 << 20;

fn git(folder: &str, args: &[&str]) -> Result<Vec<String>, String> {
    let place = ["-C", folder, "-c", "core.quotepath=off"];
    let done = Command::new("git").args(place).args(args).output().map_err(|e| e.to_string())?;
    if !done.status.success() {
        return Err(String::from_utf8_lossy(&done.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&done.stdout).lines().map(str::to_string).collect())
}

pub fn files(folder: &str, only: &str, tests: bool) -> Result<(Vec<File>, Vec<String>), String> {
    let mut paths = git(folder, &["ls-files", "--cached", "--others", "--exclude-standard"])?;
    paths.sort();
    paths.dedup();
    paths.retain(|p| p.contains(only) && Lang::of(p).is_some() && (tests || !Lang::is_test(p)));
    let (mut files, mut unread) = (Vec::new(), Vec::new());
    for outcome in read_all(folder, &paths) {
        match outcome {
            Ok(file) => files.push(file),
            Err(problem) => unread.push(problem),
        }
    }
    Ok((files, unread))
}

fn read_all(folder: &str, paths: &[String]) -> Vec<Result<File, String>> {
    let workers = thread::available_parallelism().map_or(4, |n| n.get() / 2).max(1);
    let size = paths.len().div_ceil(workers).max(1);
    let read_part = |part: &[String]| part.iter().filter_map(|p| read(folder, p).transpose()).collect::<Vec<_>>();
    thread::scope(|scope| {
        let start = |part| {
            let worker = thread::Builder::new().stack_size(READER_STACK);
            worker.spawn_scoped(scope, move || read_part(part)).expect("a thread")
        };
        let parts: Vec<_> = paths.chunks(size).map(start).collect();
        parts.into_iter().flat_map(|t| t.join().expect("a file is read")).collect()
    })
}

fn read(folder: &str, path: &str) -> Result<Option<File>, String> {
    let text = match std::fs::read_to_string(Path::new(folder).join(path)) {
        Ok(text) => text,
        Err(gone) if gone.kind() == ErrorKind::NotFound => return Ok(None),
        Err(problem) => return Err(format!("{path}: {problem}")),
    };
    let lang = Lang::of(path).filter(|_| !Lang::is_generated(path, &text));
    Ok(lang.and_then(|lang| File::read(path, lang, text)))
}

#[derive(Default)]
pub struct Changes(HashMap<String, Vec<RangeInclusive<usize>>>);

impl Changes {
    pub fn touch(&self, file: &File, part: usize) -> bool {
        let lines = file.lines(part);
        let changed = self.0.get(&file.path);
        changed.into_iter().flatten().any(|c| c.start() <= lines.end() && c.end() >= lines.start())
    }

    fn add(&mut self, path: &str, lines: RangeInclusive<usize>) {
        self.0.entry(path.to_string()).or_default().push(lines);
    }
}

pub fn changes(folder: &str, commit: &str) -> Result<Changes, String> {
    let form = ["--relative", "--no-color", "--no-ext-diff", "--src-prefix=a/", "--dst-prefix=b/"];
    let diff = git(folder, &[&["diff", "-U0"], &form[..], &["--merge-base", commit]].concat())?;
    let mut changes = Changes::default();
    let mut path = "";
    for line in &diff {
        path = line.strip_prefix("+++ b/").map_or(path, |name| name.trim_end_matches('\t'));
        if let Some(lines) = added(line) {
            changes.add(path, lines);
        }
    }
    for new in git(folder, &["ls-files", "--others", "--exclude-standard"])? {
        changes.add(&new, 0..=usize::MAX);
    }
    Ok(changes)
}

fn added(header: &str) -> Option<RangeInclusive<usize>> {
    let place = header.strip_prefix("@@ -")?.split_once(" +")?.1.split(' ').next()?;
    let (start, count) = place.split_once(',').unwrap_or((place, "1"));
    let (start, count): (usize, usize) = (start.parse().ok()?, count.parse().ok()?);
    (count > 0).then(|| start..=start + count - 1)
}
