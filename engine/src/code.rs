use crate::lang::{self, Lang};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::RangeInclusive;
use tree_sitter::{Node, Parser};

const LONGEST_SHOWN: usize = 160;

pub struct Part {
    pub kind: &'static str,
    pub field: &'static str,
    pub text: String,
    pub line: usize,
    pub span: (usize, usize),
    pub parent: Option<usize>,
    pub kids: Vec<usize>,
    pub weight: u32,
}

pub struct File {
    pub path: String,
    pub lang: Lang,
    pub source: String,
    pub parts: Vec<Part>,
    pub functions: Vec<Function>,
    pub is_whole: bool,
}

pub struct Function {
    pub at: usize,
    pub name: String,
    pub parameters: HashSet<String>,
    pub names: HashSet<String>,
    pub body: Option<usize>,
}

impl File {
    pub fn read(path: &str, lang: Lang, source: String) -> Option<File> {
        let mut parser = Parser::new();
        parser.set_language(&lang.grammar()).ok()?;
        let tree = parser.parse(&source, None)?;
        let (parts, functions, is_whole) = (Vec::new(), Vec::new(), !tree.root_node().has_error());
        let mut file = File { path: path.to_string(), lang: lang.family(), source, parts, functions, is_whole };
        file.add(tree.root_node(), "", None)?;
        file.functions = (0..file.parts.len()).filter_map(|i| file.function(i)).collect();
        Some(file)
    }

    fn add(&mut self, node: Node, field: &'static str, parent: Option<usize>) -> Option<usize> {
        if lang::is_left_out(node.kind(), node.is_named()) {
            return None;
        }
        let id = self.parts.len();
        let whole = node.child_count() == 0 || (node.kind().contains("string") && !holds_code(node));
        let text = if whole { self.source[node.byte_range()].to_string() } else { String::new() };
        let (kind, line) = (lasting(node.kind()), node.start_position().row + 1);
        let span = (node.start_byte(), node.end_byte());
        self.parts.push(Part { kind, field, text, line, span, parent, kids: Vec::new(), weight: 0 });
        if !whole {
            self.add_kids(node, id);
        }
        if lang::is_transparent(kind)
            && let [kid] = self.parts[id].kids[..]
        {
            return Some(self.put_in_place_of(id, kid));
        }
        self.parts[id].weight = self.weight(id);
        Some(id)
    }

    fn add_kids(&mut self, node: Node, id: usize) {
        let mut cursor = node.walk();
        let mut more = cursor.goto_first_child();
        while more {
            let field = lasting(cursor.field_name().unwrap_or(""));
            let kid = self.add(cursor.node(), field, Some(id));
            self.parts[id].kids.extend(kid);
            more = cursor.goto_next_sibling();
        }
    }

    fn put_in_place_of(&mut self, id: usize, kid: usize) -> usize {
        self.parts[id].kids.clear();
        self.parts[kid].parent = self.parts[id].parent;
        self.parts[kid].field = self.parts[id].field;
        kid
    }

    fn weight(&self, id: usize) -> u32 {
        let part = &self.parts[id];
        let reads = lang::is_member(part.kind) && part.field != "function";
        let states = part.kids.is_empty() && lang::is_value(part.kind);
        let kids: u32 = part.kids.iter().map(|&k| self.parts[k].weight).sum();
        kids + u32::from(lang::is_act(part.kind) || reads || states)
    }

    fn kid_of(&self, id: usize, wanted: impl Fn(&Part) -> bool) -> Option<usize> {
        self.parts[id].kids.iter().copied().find(|&k| wanted(&self.parts[k]))
    }

    fn function(&self, at: usize) -> Option<Function> {
        let words = self.lang.words();
        let kind = self.parts[at].kind;
        if !words.functions.contains(&kind) {
            return None;
        }
        let name = self.kid_of(at, |k| k.field == "name").map(|n| self.parts[n].text.clone()).unwrap_or_default();
        let is_named_value = words.constants.contains(&kind);
        let holder = if is_named_value { self.kid_of(at, |k| words.function_values.contains(&k.kind))? } else { at };
        let body = self.kid_of(holder, |k| ["body", "value"].contains(&k.field) || lang::is_wrapper(k.kind));
        let mut names = HashSet::new();
        self.bound(holder, &mut names);
        Some(Function { at, name, parameters: self.parameters(holder), names, body })
    }

    fn parameters(&self, holder: usize) -> HashSet<String> {
        let words = self.lang.words();
        let mut parameters: HashSet<String> = words.always_given.iter().map(ToString::to_string).collect();
        for &kid in &self.parts[holder].kids {
            let Part { kind, field, .. } = self.parts[kid];
            if words.parameters.contains(&kind) && field != "result" || field == "parameter" {
                self.bound(kid, &mut parameters);
            }
        }
        parameters
    }

    fn bound(&self, id: usize, names: &mut HashSet<String>) {
        let part = &self.parts[id];
        for &kid in &part.kids {
            if self.lang.binds(part.kind, self.parts[kid].field) {
                self.identifiers(kid, names);
            }
            self.bound(kid, names);
        }
        if part.kids.is_empty() && self.lang.binds(part.kind, "*") {
            names.insert(part.text.clone());
        }
    }

    fn identifiers(&self, id: usize, names: &mut HashSet<String>) {
        let part = &self.parts[id];
        if part.field == "type" || lang::is_member(part.kind) || lang::is_element(part.kind) {
            return;
        }
        if lang::is_name(part.kind) {
            names.insert(part.text.clone());
        }
        if !lang::is_declared_with_more(part.kind) {
            part.kids.iter().for_each(|&kid| self.identifiers(kid, names));
        }
    }

    pub fn single(&self, body: usize) -> Option<usize> {
        match self.parts[body].kids[..] {
            _ if !lang::is_wrapper(self.parts[body].kind) => Some(body),
            [one] => self.single(one),
            _ => None,
        }
    }

    pub fn within(&self, id: usize, outer: usize) -> bool {
        let (a, b) = (self.parts[id].span, self.parts[outer].span);
        a.0 >= b.0 && a.1 <= b.1
    }

    pub fn above(&self, id: usize) -> impl Iterator<Item = usize> {
        std::iter::successors(self.parts[id].parent, |&p| self.parts[p].parent)
    }

    pub fn outermost_functions(&self) -> Vec<Option<usize>> {
        let starts: HashMap<usize, usize> = self.functions.iter().enumerate().map(|(n, f)| (f.at, n)).collect();
        let mut owners: Vec<Option<usize>> = Vec::with_capacity(self.parts.len());
        for (id, part) in self.parts.iter().enumerate() {
            let above = part.parent.and_then(|p| owners[p]);
            owners.push(above.or_else(|| starts.get(&id).copied()));
        }
        owners
    }

    pub fn lines(&self, id: usize) -> RangeInclusive<usize> {
        let Part { line, span: (from, to), .. } = self.parts[id];
        line..=line + self.source[from..to].matches('\n').count()
    }

    pub fn shown(&self, id: usize) -> String {
        let (from, to) = self.parts[id].span;
        let words: Vec<&str> = self.source[from..to].split_whitespace().collect();
        words.join(" ").chars().take(LONGEST_SHOWN).collect()
    }
}

fn holds_code(node: Node) -> bool {
    let mut cursor = node.walk();
    node.children(&mut cursor).any(|c| lang::is_code_in_text(c.kind()))
}

thread_local! {
    static WORDS: RefCell<HashSet<&'static str>> = RefCell::default();
}

fn lasting(word: &str) -> &'static str {
    WORDS.with_borrow_mut(|words| {
        words.get(word).copied().unwrap_or_else(|| {
            let kept: &'static str = word.to_string().leak();
            words.insert(kept);
            kept
        })
    })
}
