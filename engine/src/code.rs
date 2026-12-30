use crate::lang::Lang;
use std::collections::{HashMap, HashSet};
use std::ops::RangeInclusive;
use tree_sitter::{Node, Parser};

pub struct Part {
    pub kind: &'static str,
    pub field: &'static str,
    pub text: String,
    pub line: usize,
    pub span: (usize, usize),
    pub parent: usize,
    pub kids: Vec<usize>,
    pub weight: u32,
}

pub struct File {
    pub path: String,
    pub lang: Lang,
    pub source: String,
    pub parts: Vec<Part>,
    pub functions: Vec<Function>,
}

pub struct Function {
    pub at: usize,
    pub name: String,
    pub parameters: HashSet<String>,
    pub names: HashSet<String>,
    pub body: Option<usize>,
}

const TRANSPARENT: [&str; 7] = ["parenthesized_expression", "expression_list", "argument", "arrow_expression_clause", "expression_statement", "equals_value_clause", "non_null_expression"];
const WRAPPERS: [&str; 5] = ["block", "statement_block", "statement_list", "return_statement", "arrow_expression_clause"];
const DROPPED: [&str; 13] = ["(", ")", "{", "}", "[", "]", ",", ";", "return", "\n", "=>", ":", ""];

impl File {
    pub fn read(path: String, lang: Lang, source: String) -> Option<File> {
        let mut parser = Parser::new();
        parser.set_language(&lang.grammar()).ok()?;
        let tree = parser.parse(&source, None)?;
        let mut file = File { path, lang, source, parts: Vec::new(), functions: Vec::new() };
        file.add(tree.root_node(), "", usize::MAX)?;
        file.functions = (0..file.parts.len()).filter(|&i| lang.words().functions.contains(&file.parts[i].kind)).filter_map(|i| file.function(i)).collect();
        Some(file)
    }

    fn add(&mut self, node: Node, field: &'static str, parent: usize) -> Option<usize> {
        if node.kind().contains("comment") || (!node.is_named() && DROPPED.contains(&node.kind().trim())) { return None; }
        let id = self.parts.len();
        let text = &self.source[node.byte_range()];
        let whole = node.child_count() == 0 || (node.kind().contains("string") && !holds_code(node));
        let kind = lasting(node.kind());
        self.parts.push(Part { kind, field, text: if whole { text.to_string() } else { String::new() }, line: node.start_position().row + 1, span: (node.start_byte(), node.end_byte()), parent, kids: vec![], weight: 0 });
        if !whole {
            let mut cursor = node.walk();
            let mut more = cursor.goto_first_child();
            while more {
                let name = lasting(cursor.field_name().unwrap_or(""));
                if let Some(kid) = self.add(cursor.node(), name, id) { self.parts[id].kids.push(kid); }
                more = cursor.goto_next_sibling();
            }
        }
        if TRANSPARENT.contains(&self.parts[id].kind) && self.parts[id].kids.len() == 1 {
            let kid = self.parts[id].kids[0];
            self.parts[kid].parent = parent;
            self.parts[kid].field = field;
            self.parts[id].kids.clear();
            return Some(kid);
        }
        self.parts[id].weight = self.own_weight(id) + self.parts[id].kids.iter().map(|&k| self.parts[k].weight).sum::<u32>();
        Some(id)
    }

    fn own_weight(&self, id: usize) -> u32 {
        let part = &self.parts[id];
        let counts = ["call", "invocation", "binary", "boolean_operator", "comparison", "conditional_expression", "ternary", "element_access", "subscript", "index_expression", "creation", "new_expression", "composite_literal", "is_pattern", "comprehension", "generator_expression"];
        let reads = is_member(part.kind) && part.field != "function";
        let states = part.kids.is_empty() && (part.kind.contains("literal") || part.kind.contains("string") || ["integer", "float", "number", "true", "false", "none", "nil", "null"].contains(&part.kind));
        u32::from(counts.iter().any(|c| part.kind.contains(c)) || reads || states)
    }

    fn function(&self, at: usize) -> Option<Function> {
        let part = &self.parts[at];
        let named = part.kids.iter().find(|&&k| self.parts[k].field == "name").copied();
        let mut holder = at;
        if part.kind == "variable_declarator" {
            holder = *part.kids.iter().find(|&&k| ["arrow_function", "function_expression"].contains(&self.parts[k].kind))?;
        }
        let words = self.lang.words();
        let kids = &self.parts[holder].kids;
        let mut parameters = HashSet::new();
        for &kid in kids {
            let field = self.parts[kid].field;
            if words.parameters.contains(&self.parts[kid].kind) && field != "result" || field == "parameter" { self.bound(kid, &mut parameters); }
        }
        if self.lang.family() == Lang::TypeScript { parameters.insert("this".into()); }
        let body = kids.iter().find(|&&k| ["body", "value"].contains(&self.parts[k].field) || WRAPPERS.contains(&self.parts[k].kind)).copied();
        let mut names = HashSet::new();
        self.bound(holder, &mut names);
        Some(Function { at, name: named.map(|n| self.parts[n].text.clone()).unwrap_or_default(), parameters, names, body })
    }

    fn bound(&self, id: usize, names: &mut HashSet<String>) {
        let part = &self.parts[id];
        for &kid in &part.kids {
            let field = self.parts[kid].field;
            if self.lang.words().bindings.iter().any(|&(kind, wanted)| kind == part.kind && (wanted == "*" || wanted == field)) { self.identifiers(kid, names); }
            self.bound(kid, names);
        }
        if part.kids.is_empty() && self.lang.words().bindings.contains(&(part.kind, "*")) { names.insert(part.text.clone()); }
    }

    fn identifiers(&self, id: usize, names: &mut HashSet<String>) {
        let part = &self.parts[id];
        if is_member(part.kind) || part.field == "type" || part.kind.contains("subscript") || part.kind == "index_expression" { return; }
        if is_name(part.kind) { names.insert(part.text.clone()); }
        if part.kind.contains("default") || part.kind.contains("typed") { return; }
        for &kid in &part.kids { self.identifiers(kid, names); }
    }

    pub fn single(&self, body: usize) -> Option<usize> {
        let part = &self.parts[body];
        if !WRAPPERS.contains(&part.kind) { return Some(body); }
        match part.kids[..] {
            [one] => self.single(one),
            _ => None,
        }
    }

    pub fn within(&self, id: usize, outer: usize) -> bool {
        let (a, b) = (self.parts[id].span, self.parts[outer].span);
        a.0 >= b.0 && a.1 <= b.1
    }

    pub fn outermost(&self) -> Vec<Option<usize>> {
        let mut owner = vec![None; self.parts.len()];
        let starts: HashMap<usize, usize> = self.functions.iter().enumerate().map(|(n, f)| (f.at, n)).collect();
        for i in 0..self.parts.len() {
            let above = self.parts[i].parent;
            owner[i] = if above == usize::MAX { None } else { owner[above] };
            if owner[i].is_none() { owner[i] = starts.get(&i).copied(); }
        }
        owner
    }

    pub fn touched(&self, id: usize, changes: Option<&Vec<RangeInclusive<usize>>>) -> bool {
        let (from, to) = (self.parts[id].line, self.parts[id].line + self.source[self.parts[id].span.0..self.parts[id].span.1].matches('\n').count());
        changes.into_iter().flatten().any(|lines| *lines.start() <= to && *lines.end() >= from)
    }

    pub fn shown(&self, id: usize) -> String {
        let (from, to) = self.parts[id].span;
        self.source[from..to].split_whitespace().collect::<Vec<_>>().join(" ").chars().take(160).collect()
    }
}

fn holds_code(node: Node) -> bool {
    let mut cursor = node.walk();
    node.children(&mut cursor).any(|c| c.kind() == "interpolation" || c.kind() == "template_substitution")
}

pub fn is_member(kind: &str) -> bool {
    ["member_access_expression", "selector_expression", "member_expression", "attribute"].contains(&kind)
}

pub fn is_name(kind: &str) -> bool {
    kind == "identifier" || kind == "shorthand_property_identifier_pattern" || kind == "implicit_parameter" || kind == "this"
}

thread_local! {
    static WORDS: std::cell::RefCell<HashSet<&'static str>> = std::cell::RefCell::default();
}

fn lasting(word: &str) -> &'static str {
    WORDS.with_borrow_mut(|words| words.get(word).copied().unwrap_or_else(|| {
        let kept: &'static str = word.to_string().leak();
        words.insert(kept);
        kept
    }))
}
