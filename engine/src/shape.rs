use crate::code::{File, Function};
use crate::lang::{self, Lang};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

pub type Key<'a> = (Lang, &'static str, &'a str);

pub fn key<'a>(file: &'a File, id: usize, function: Option<&Function>) -> Option<Key<'a>> {
    let part = &file.parts[id];
    if part.kids.is_empty() || lang::is_list(part.kind) {
        return None;
    }
    let head = match part.kind {
        call if lang::is_call(call) => last_name(file, part.kids[0]),
        member if lang::is_member(member) => last_name(file, id),
        _ => part.kids.iter().copied().find(|&k| file.parts[k].field == "operator"),
    };
    let word = head.map_or("", |h| file.parts[h].text.as_str());
    let is_own = function.is_some_and(|f| f.names.contains(word));
    (!is_own).then_some((file.lang, part.kind, word))
}

fn last_name(file: &File, id: usize) -> Option<usize> {
    let part = &file.parts[id];
    let first = part.kids.first().copied();
    if part.kind == "generic_name" {
        return first;
    }
    if !lang::is_member(part.kind) {
        return part.kids.is_empty().then_some(id);
    }
    let last = part.kids.iter().rev().copied().find(|&k| file.parts[k].kind != "type_argument_list");
    last.and_then(|k| last_name(file, k)).or(first)
}

pub fn fixed_words<'a>(file: &'a File, id: usize, function: &Function) -> BTreeSet<&'a str> {
    let mut words = BTreeSet::new();
    add_fixed(file, id, function, &mut words);
    words
}

fn add_fixed<'a>(file: &'a File, id: usize, function: &Function, words: &mut BTreeSet<&'a str>) {
    let part = &file.parts[id];
    if part.kids.is_empty() && !function.names.contains(&part.text) && part.text.chars().any(char::is_alphanumeric) {
        words.insert(&part.text);
    }
    part.kids.iter().for_each(|&kid| add_fixed(file, kid, function, words));
}

pub fn without_names(file: &File, id: usize, names: &HashSet<String>) -> u64 {
    let mut shape = Shape { file, names, numbers: HashMap::new(), hash: DefaultHasher::new() };
    shape.add(id);
    shape.hash.finish()
}

struct Shape<'a> {
    file: &'a File,
    names: &'a HashSet<String>,
    numbers: HashMap<&'a str, usize>,
    hash: DefaultHasher,
}

impl Shape<'_> {
    fn add(&mut self, id: usize) {
        let part = &self.file.parts[id];
        if part.kids.is_empty() && lang::is_name(part.kind) && self.names.contains(&part.text) {
            let next = self.numbers.len();
            self.numbers.entry(&part.text).or_insert(next).hash(&mut self.hash);
        } else {
            (part.kind, &part.text, part.kids.len()).hash(&mut self.hash);
            part.kids.iter().for_each(|&kid| self.add(kid));
        }
    }
}

pub struct Match<'a> {
    file: &'a File,
    function: &'a Function,
    other: &'a File,
    given: HashMap<&'a str, String>,
    paired: HashMap<&'a str, &'a str>,
}

impl<'a> Match<'a> {
    pub fn new(file: &'a File, function: &'a Function, other: &'a File) -> Self {
        Match { file, function, other, given: HashMap::new(), paired: HashMap::new() }
    }

    pub fn same(&mut self, body: usize, written: usize) -> bool {
        self.same_name(body, written)
            .or_else(|| self.same_without_owner(body, written))
            .unwrap_or_else(|| self.same_parts(body, written))
    }

    fn same_name(&mut self, body: usize, written: usize) -> Option<bool> {
        let (p, w) = (&self.file.parts[body], &self.other.parts[written]);
        if !p.kids.is_empty() || !lang::is_name(p.kind) {
            return None;
        }
        if self.function.parameters.contains(&p.text) {
            let is_value = !lang::is_list(w.kind) && !w.kind.contains("block");
            return Some(is_value && self.gives(&p.text, written));
        }
        let is_name = w.kids.is_empty() && lang::is_name(w.kind);
        let is_own = self.function.names.contains(&p.text);
        is_own.then(|| is_name && *self.paired.entry(&p.text).or_insert(&w.text) == w.text)
    }

    fn same_without_owner(&mut self, body: usize, written: usize) -> Option<bool> {
        let (p, w) = (&self.file.parts[body], &self.other.parts[written]);
        if !self.file.lang.words().members_need_no_owner {
            return None;
        }
        if p.kids.is_empty() && lang::is_name(p.kind) {
            let (owner, member) = owner_and_member(self.other, written)?;
            return Some(self.other.parts[member].text == p.text && self.gives("this", owner));
        }
        if !w.kids.is_empty() || !lang::is_name(w.kind) {
            return None;
        }
        let (owner, member) = owner_and_member(self.file, body)?;
        let owner = &self.file.parts[owner];
        let is_type = owner.kids.is_empty() && owner.text.starts_with(char::is_uppercase);
        Some(is_type && self.file.parts[member].text == w.text)
    }

    fn same_parts(&mut self, body: usize, written: usize) -> bool {
        let (p, w) = (&self.file.parts[body], &self.other.parts[written]);
        let alike = p.kind == w.kind && p.text == w.text && p.kids.len() == w.kids.len();
        alike && p.kids.iter().zip(&w.kids).all(|(&a, &b)| self.same(a, b))
    }

    fn gives(&mut self, to: &'a str, id: usize) -> bool {
        let text = self.other.shown(id);
        *self.given.entry(to).or_insert_with(|| text.clone()) == text
    }
}

fn owner_and_member(file: &File, id: usize) -> Option<(usize, usize)> {
    match file.parts[id].kids[..] {
        [owner, .., member] if lang::is_member(file.parts[id].kind) => Some((owner, member)),
        _ => None,
    }
}
