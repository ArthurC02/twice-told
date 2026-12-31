use std::path::PathBuf;
use std::process::Command;

struct Repo(PathBuf);

impl Repo {
    fn new(name: &str, files: &[(&str, &str)]) -> Repo {
        let repo = Repo(std::env::temp_dir().join(format!("twice-told-{name}-{}", std::process::id())));
        std::fs::create_dir_all(&repo.0).unwrap();
        repo.git(&["init", "-q"]);
        for (path, text) in files {
            repo.write(path, text);
        }
        repo
    }

    fn write(&self, path: &str, text: &str) {
        std::fs::write(self.0.join(path), text).unwrap();
    }

    fn git(&self, args: &[&str]) {
        let done = Command::new("git")
            .arg("-C")
            .arg(&self.0)
            .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "core.autocrlf=false"])
            .args(args)
            .output()
            .unwrap();
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    }

    fn run(&self, args: &[&str]) -> std::process::Output {
        Command::new(std::env::var("TWICE_TOLD").unwrap_or(env!("CARGO_BIN_EXE_twice-told").into()))
            .arg(&self.0)
            .args(args)
            .output()
            .unwrap()
    }

    fn found(&self, args: &[&str]) -> Vec<String> {
        let done = self.run(args);
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
        String::from_utf8(done.stdout)
            .unwrap()
            .lines()
            .filter(|l| l.contains('\t'))
            .map(|l| l.split('\t').skip(1).take(3).collect::<Vec<_>>().join(" "))
            .collect()
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn csharp_finds_a_function_written_out_under_other_names() {
    let repo = Repo::new(
        "cs",
        &[
            (
                "a.cs",
                "class A {\n  static string Head(string text, int most) => text.Length > most ? text[..most] : text;\n}\n",
            ),
            (
                "b.cs",
                "class B {\n  void Show(string line) {\n    var cut = line.Length > Max ? line[..Max] : line;\n    Print(cut);\n  }\n}\n",
            ),
        ],
    );
    assert_eq!(repo.found(&[]), ["function written out again Head a.cs:2 | b.cs:3"]);
}

#[test]
fn go_joins_two_functions_that_do_the_same() {
    let repo = Repo::new(
        "go",
        &[
            ("a.go", "package a\n\nfunc isDigit(c byte) bool { return c >= '0' && c <= '9' }\n"),
            ("b.go", "package b\n\nfunc isDecimal(b byte) bool {\n\treturn b >= '0' && b <= '9'\n}\n"),
        ],
    );
    assert_eq!(repo.found(&[]), ["function written out again isDecimal, isDigit a.go:3 | b.go:4"]);
}

#[test]
fn typescript_finds_it_in_plain_and_in_react_files() {
    let repo = Repo::new(
        "ts",
        &[
            (
                "a.ts",
                "export const isText = (value: unknown) => typeof value === \"string\" && value.trim().length > 0;\n",
            ),
            (
                "b.tsx",
                "export function Row(p: { name: unknown }) {\n  const shown = typeof p.name === \"string\" && p.name.trim().length > 0;\n  return shown ? <b /> : null;\n}\n",
            ),
        ],
    );
    assert_eq!(repo.found(&[]), ["function written out again isText a.ts:1 | b.tsx:2"]);
}

#[test]
fn python_finds_it_and_a_long_constant() {
    let repo = Repo::new(
        "py",
        &[
            (
                "a.py",
                "GOODS = [\"apple\", \"pear\", \"plum\"]\n\ndef words(text):\n    return [w.strip() for w in text.split(\",\") if w.strip()]\n",
            ),
            (
                "b.py",
                "FRUIT = [\"apple\", \"pear\", \"plum\"]\n\ndef run(line):\n    parts = [p.strip() for p in line.split(\",\") if p.strip()]\n    print(parts)\n",
            ),
        ],
    );
    assert_eq!(
        repo.found(&[]),
        [
            "function written out again words a.py:4 | b.py:4",
            "same constant under two names GOODS, FRUIT a.py:1 | b.py:1"
        ]
    );
}

#[test]
fn other_calls_and_a_value_given_twice_do_not_match() {
    let repo = Repo::new(
        "no",
        &[
            (
                "a.go",
                "package a\n\nfunc inside(x, low, high int) bool { return x >= low && x <= high }\nfunc lower(s string) string { return strings.ToLower(strings.TrimSpace(s)) }\n",
            ),
            (
                "b.go",
                "package b\n\nfunc f(a, b, c, d int) { use(a >= c && b <= d) }\nfunc g(s string) { use(strings.ToUpper(strings.TrimSpace(s))) }\n",
            ),
        ],
    );
    assert_eq!(repo.found(&[]), Vec::<String>::new());
}

#[test]
fn since_shows_only_what_the_changed_lines_have_a_part_in() {
    let old = "package a\n\nfunc isDigit(c byte) bool { return c >= '0' && c <= '9' }\n\nfunc read(b byte) { use(b >= '0' && b <= '9') }\n";
    let repo = Repo::new("since", &[("a.go", old)]);
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "first"]);
    repo.write("a.go", &format!("{old}\nfunc other() {{}}\n"));
    assert_eq!(repo.found(&["--since", "HEAD"]), Vec::<String>::new());
    repo.write("b.go", "package a\n\nfunc next(n byte) bool {\n\tok := n >= '0' && n <= '9'\n\treturn !ok\n}\n");
    assert_eq!(repo.found(&["--since", "HEAD"]), ["function written out again isDigit a.go:3 | a.go:5 | b.go:4"]);
}

const SHARED: [(&str, &str); 2] = [
    (
        "a.go",
        "package a\n\nfunc first(x string) { log(\"first\")\n\tsave(strings.TrimSpace(x) + \"#\" + strconv.Itoa(len(x)))\n}\n",
    ),
    (
        "b.go",
        "package a\n\nfunc second(y string) int { count()\n\tsave(strings.TrimSpace(y) + \"#\" + strconv.Itoa(len(y)))\n\treturn 1\n}\n",
    ),
];
const DIGIT: (&str, &str) = ("a.go", "package a\n\nfunc isDigit(c byte) bool { return c >= '0' && c <= '9' }\n");
const DECIMAL: &str = "package a\n\nfunc isDecimal(b byte) bool { return b >= '0' && b <= '9' }\n";

#[test]
fn the_same_code_in_two_functions_is_found_once_at_its_widest() {
    let repo = Repo::new("shared", &SHARED);
    assert_eq!(repo.found(&[]), ["same code in two functions first a.go:4 | b.go:4"]);
}

#[test]
fn the_score_limit_holds_for_every_kind() {
    let repo = Repo::new("score", &SHARED);
    repo.write("a.py", "GOODS = [\"apple\", \"pear\", \"plum\"]\n");
    repo.write("b.py", "FRUIT = [\"apple\", \"pear\", \"plum\"]\n");
    assert_eq!(repo.found(&[]).len(), 2);
    assert_eq!(repo.found(&["--score", "1000"]), Vec::<String>::new());
}

#[test]
fn the_weight_limit_leaves_out_small_functions() {
    let repo = Repo::new("weight", &[DIGIT, ("b.go", DECIMAL)]);
    assert_eq!(repo.found(&["--weight", "5"]).len(), 1);
    assert_eq!(repo.found(&["--weight", "6"]), Vec::<String>::new());
}

#[test]
fn only_compares_nothing_that_lies_outside() {
    let repo = Repo::new("only", &[DIGIT, ("b.go", DECIMAL)]);
    assert_eq!(repo.found(&["--only", ".go"]).len(), 1);
    assert_eq!(repo.found(&["--only", "a.go"]), Vec::<String>::new());
}

#[test]
fn tests_are_read_when_asked_and_generated_code_never() {
    let repo = Repo::new(
        "tests",
        &[
            DIGIT,
            ("b_test.go", DECIMAL),
            ("c.gen.go", DECIMAL),
            ("d.go", &format!("// Code generated. DO NOT EDIT.\n{DECIMAL}")),
        ],
    );
    assert_eq!(repo.found(&[]), Vec::<String>::new());
    assert_eq!(repo.found(&["--tests"]), ["function written out again isDecimal, isDigit a.go:3 | b_test.go:3"]);
}

#[test]
fn a_file_read_in_part_or_not_at_all_is_named_and_a_deleted_one_is_not() {
    let repo = Repo::new("unread", &[DIGIT, ("gone.go", DECIMAL)]);
    repo.git(&["add", "."]);
    std::fs::remove_file(repo.0.join("gone.go")).unwrap();
    repo.write("torn.go", "package a\n\nfunc torn( {{{\n");
    std::fs::write(repo.0.join("big5.go"), b"package a // \xa4\xa4\n").unwrap();
    let done = repo.run(&[]);
    assert!(done.status.success());
    let told = String::from_utf8(done.stderr).unwrap();
    assert!(told.contains("not read: big5.go") && told.contains("not understood: torn.go"), "{told}");
    assert!(!told.contains("gone.go") && !told.contains("a.go"), "{told}");
}

#[test]
fn a_second_folder_and_an_unknown_option_are_refused() {
    let repo = Repo::new("refused", &[DIGIT]);
    assert!(!repo.run(&["elsewhere"]).status.success());
    assert!(!repo.run(&["--sinse", "HEAD"]).status.success());
}

#[test]
fn since_sees_a_change_in_a_file_with_a_space_in_its_name() {
    let repo = Repo::new("space", &[DIGIT, ("b c.go", "package a\n")]);
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "first"]);
    repo.write("b c.go", DECIMAL);
    assert_eq!(repo.found(&["--since", "HEAD"]).len(), 1);
}

#[test]
fn a_constant_in_many_places_is_not_hidden() {
    let repo = Repo::new("many", &[]);
    (0..9).for_each(|n| repo.write(&format!("{n}.py"), &format!("GOODS_{n} = [\"apple\", \"pear\", \"plum\"]\n")));
    assert_eq!(repo.found(&[]).len(), 1);
}
