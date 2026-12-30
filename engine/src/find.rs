use crate::code::{File, Function, is_member, is_name};
use crate::lang::Lang;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Place {
    pub file: usize,
    pub part: usize,
}

pub struct Finding {
    pub kind: &'static str,
    pub score: f64,
    pub name: String,
    pub places: Vec<Place>,
}

pub struct Limits {
    pub score: f64,
    pub weight: u32,
}

pub struct Search<'a> {
    files: &'a [File],
    owners: Vec<Vec<Option<usize>>>,
    seen_in: HashMap<(Lang, &'a str), f64>,
    functions: HashMap<Lang, f64>,
}

const LONG_VALUE: usize = 20;
const SMALL_REPO: f64 = 1000.0;

type Key<'a> = (Lang, &'static str, &'a str);

impl<'a> Search<'a> {
    pub fn new(files: &'a [File]) -> Self {
        let mut seen_in = HashMap::new();
        let mut functions = HashMap::new();
        for file in files {
            for function in &file.functions {
                let mut names = HashSet::new();
                fixed(file, function.at, function, &mut names);
                for name in names { *seen_in.entry((file.lang.family(), name)).or_insert(0.0) += 1.0; }
                *functions.entry(file.lang.family()).or_insert(0.0) += 1.0;
            }
        }
        Search { files, owners: files.iter().map(File::outermost).collect(), seen_in, functions }
    }

    fn rarity(&self, file: &'a File, part: usize, function: &Function) -> f64 {
        let mut names = HashSet::new();
        fixed(file, part, function, &mut names);
        let all = self.functions.get(&file.lang.family()).copied().unwrap_or(1.0).max(SMALL_REPO);
        names.iter().map(|n| (all / self.seen_in.get(&(file.lang.family(), n)).copied().unwrap_or(1.0)).ln()).sum()
    }

    pub fn all(&self, limits: &Limits) -> Vec<Finding> {
        let again = self.written_again(limits);
        let known: Vec<HashSet<Place>> = again.iter().map(|f| f.places.iter().map(|p| self.body_of(*p)).collect()).collect();
        let repeated = self.repeated(limits).into_iter().filter(|f| !known.iter().any(|k| f.places.iter().all(|p| k.contains(&self.body_of(*p)))));
        again.into_iter().chain(repeated).chain(self.constants()).collect()
    }

    fn body_of(&self, place: Place) -> Place {
        let file = &self.files[place.file];
        let body = file.functions.iter().find(|f| f.at == place.part || f.body == Some(place.part)).and_then(|f| f.body).and_then(|b| file.single(b));
        Place { part: body.unwrap_or(place.part), ..place }
    }

    fn written_again(&self, limits: &Limits) -> Vec<Finding> {
        let mut index: HashMap<Key, Vec<Place>> = HashMap::new();
        for (f, file) in self.files.iter().enumerate() {
            for part in (0..file.parts.len()).filter(|&p| file.parts[p].weight >= limits.weight) {
                if let Some(key) = key(file, part, None) { index.entry(key).or_default().push(Place { file: f, part }); }
            }
        }
        let mut groups: Vec<Group> = Vec::new();
        for (own, file) in self.files.iter().enumerate() {
            for function in &file.functions {
                let Some(body) = function.body.and_then(|b| file.single(b)) else { continue };
                let Some(key) = key(file, body, Some(function)) else { continue };
                let score = self.rarity(file, body, function);
                if file.parts[body].weight < limits.weight || function.name.is_empty() || score < limits.score { continue; }
                let elsewhere = |p: &&Place| p.file != own || !file.within(p.part, function.at);
                let matches: Vec<Place> = index.get(&key).into_iter().flatten().filter(elsewhere).filter(|p| Match::new(file, function, &self.files[p.file]).same(body, p.part)).copied().collect();
                if !matches.is_empty() { groups.push(Group { score, names: vec![&function.name], body: Place { file: own, part: body }, matches }); }
            }
        }
        joined(groups)
    }

    fn repeated(&self, limits: &Limits) -> Vec<Finding> {
        let mut groups: HashMap<(Lang, u64), Vec<Place>> = HashMap::new();
        for (f, file) in self.files.iter().enumerate() {
            for part in 0..file.parts.len() {
                let (Some(owner), weight) = (self.owners[f][part], file.parts[part].weight) else { continue };
                if weight < limits.weight.max(4) || weight > 400 || !is_code(file, part) { continue; }
                let names = &file.functions[owner].names;
                groups.entry((file.lang.family(), without_names(file, part, names))).or_default().push(Place { file: f, part });
            }
        }
        let twice: Vec<Vec<Place>> = groups.into_values().filter(|g| g.iter().map(|p| (p.file, self.owners[p.file][p.part])).collect::<HashSet<_>>().len() > 1).collect();
        let inside: HashSet<Place> = twice.iter().flatten().copied().collect();
        let covered = |p: &Place| {
            let mut above = self.files[p.file].parts[p.part].parent;
            while above != usize::MAX {
                if inside.contains(&Place { file: p.file, part: above }) { return true; }
                above = self.files[p.file].parts[above].parent;
            }
            false
        };
        twice.iter().filter(|g| !g.iter().all(covered)).filter_map(|group| {
            let first = group[0];
            let file = &self.files[first.file];
            let owner = &file.functions[self.owners[first.file][first.part]?];
            let score = self.rarity(file, first.part, owner);
            let mut places = group.clone();
            places.sort();
            (score >= limits.score).then(|| Finding { kind: "same code in two functions", score, name: owner.name.clone(), places })
        }).collect()
    }

    fn constants(&self) -> Vec<Finding> {
        let mut groups: HashMap<(Lang, String), Vec<(String, Place)>> = HashMap::new();
        for (f, file) in self.files.iter().enumerate() {
            for part in (0..file.parts.len()).filter(|&p| self.owners[f][p].is_none_or(|o| file.functions[o].at == p) && file.lang.words().constants.contains(&file.parts[p].kind)) {
                let Some((name, value)) = constant(file, part) else { continue };
                groups.entry((file.lang.family(), value)).or_default().push((name, Place { file: f, part }));
            }
        }
        groups.into_iter().filter(|((_, value), g)| g.len() > 1 && value.len() >= LONG_VALUE).map(|((_, value), group)| Finding {
            kind: "same constant under two names", score: value.len() as f64 / group.len() as f64, name: group.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", "), places: group.iter().map(|(_, p)| *p).collect(),
        }).collect()
    }
}

fn is_code(file: &File, part: usize) -> bool {
    let kind = file.parts[part].kind;
    !(kind.ends_with("list") && kind != "statement_list") && !["parameters", "arguments", "function", "attribute"].contains(&kind) && !kind.contains("clause")
}

fn constant(file: &File, part: usize) -> Option<(String, String)> {
    let mut at = part;
    let mut value = None;
    let mut name = None;
    loop {
        for &kid in &file.parts[at].kids {
            let k = &file.parts[kid];
            if ["name", "left"].contains(&k.field) && is_name(k.kind) { name = Some(k.text.clone()); }
            if ["value", "right"].contains(&k.field) || name.is_some() && k.field.is_empty() && k.weight > 0 { value = Some(kid); }
        }
        if let (Some(name), Some(value)) = (&name, value) {
            let shown = file.shown(value);
            let plain = file.parts[value].weight >= 1 && file.parts[value].kids.len() < 6 && !shown.contains("=>") && !shown.contains("func") && shown.len() > 2 && shown != "\"\"";
            return plain.then(|| (name.clone(), shown));
        }
        at = *file.parts[at].kids.iter().find(|&&k| file.parts[k].kind.contains("variable_declarat"))?;
    }
}

fn fixed<'a>(file: &'a File, id: usize, function: &Function, names: &mut HashSet<&'a str>) {
    let part = &file.parts[id];
    if part.kids.is_empty() && !function.names.contains(&part.text) && part.text.chars().any(char::is_alphanumeric) { names.insert(&part.text); }
    for &kid in &part.kids { fixed(file, kid, function, names); }
}

fn last_name(file: &File, id: usize) -> Option<usize> {
    let part = &file.parts[id];
    if is_member(part.kind) || part.kind == "generic_name" { return part.kids.iter().rev().chain(part.kids.first()).copied().find(|&k| part.kind != "generic_name" && file.parts[k].kind != "type_argument_list").and_then(|k| last_name(file, k)).or(part.kids.first().copied()); }
    part.kids.is_empty().then_some(id)
}

fn key<'a>(file: &'a File, id: usize, function: Option<&Function>) -> Option<Key<'a>> {
    let part = &file.parts[id];
    if part.kids.is_empty() || part.kind.ends_with("list") { return None; }
    let head = if part.kind.contains("call") || part.kind.contains("invocation") { last_name(file, part.kids[0]) } else if is_member(part.kind) { last_name(file, id) } else { part.kids.iter().copied().find(|&k| file.parts[k].field == "operator") };
    let word = head.map_or("", |h| file.parts[h].text.as_str());
    if function.is_some_and(|f| f.names.contains(word)) { return None; }
    Some((file.lang.family(), part.kind, word))
}

fn without_names(file: &File, id: usize, names: &HashSet<String>) -> u64 {
    fn go<'a>(file: &'a File, id: usize, names: &HashSet<String>, numbers: &mut HashMap<&'a str, usize>, hash: &mut DefaultHasher) {
        let part = &file.parts[id];
        if part.kids.is_empty() && is_name(part.kind) && names.contains(&part.text) {
            let next = numbers.len();
            numbers.entry(&part.text).or_insert(next).hash(hash);
        } else {
            (part.kind, &part.text, part.kids.len()).hash(hash);
            for &kid in &part.kids { go(file, kid, names, numbers, hash); }
        }
    }
    let mut hash = DefaultHasher::new();
    go(file, id, names, &mut HashMap::new(), &mut hash);
    hash.finish()
}

struct Group<'a> {
    score: f64,
    names: Vec<&'a str>,
    body: Place,
    matches: Vec<Place>,
}

fn joined(mut groups: Vec<Group>) -> Vec<Finding> {
    groups.sort_by(|a, b| b.matches.len().cmp(&a.matches.len()).then(a.body.cmp(&b.body)));
    let mut kept: Vec<Group> = Vec::new();
    for group in groups {
        match kept.iter_mut().find(|k| k.matches.contains(&group.body) && (group.matches.contains(&k.body) || group.matches.iter().all(|m| k.matches.contains(m)))) {
            Some(same) => same.names.extend(group.names),
            None => kept.push(group),
        }
    }
    kept.into_iter().map(|mut group| {
        group.names.sort_unstable();
        group.names.dedup();
        Finding { kind: "function written out again", score: group.score, name: group.names.join(", "), places: [vec![group.body], group.matches].concat() }
    }).collect()
}

struct Match<'a> {
    file: &'a File,
    function: &'a Function,
    other: &'a File,
    given: HashMap<&'a str, String>,
    paired: HashMap<&'a str, &'a str>,
}

impl<'a> Match<'a> {
    fn new(file: &'a File, function: &'a Function, other: &'a File) -> Self {
        Match { file, function, other, given: HashMap::new(), paired: HashMap::new() }
    }

    fn gives(&mut self, to: &'a str, id: usize) -> bool {
        let text = self.other.shown(id);
        self.given.entry(to).or_insert_with(|| text.clone()) == &text
    }

    fn same(&mut self, body: usize, written: usize) -> bool {
        let (p, w) = (&self.file.parts[body], &self.other.parts[written]);
        if p.kids.is_empty() && is_name(p.kind) {
            if self.function.parameters.contains(&p.text) { return !w.kind.ends_with("list") && !w.kind.contains("block") && self.gives(&p.text, written); }
            if self.function.names.contains(&p.text) { return w.kids.is_empty() && is_name(w.kind) && *self.paired.entry(&p.text).or_insert(&w.text) == w.text; }
            if self.file.lang == Lang::CSharp && is_member(w.kind) && w.kids.len() >= 2 {
                let name = w.kids[w.kids.len() - 1];
                return self.other.parts[name].text == p.text && self.gives("this", w.kids[0]);
            }
        }
        if self.file.lang == Lang::CSharp && is_member(p.kind) && w.kids.is_empty() && is_name(w.kind) && p.kids.len() >= 2 {
            let owner = &self.file.parts[p.kids[0]];
            return owner.kids.is_empty() && owner.text.starts_with(char::is_uppercase) && self.file.parts[p.kids[p.kids.len() - 1]].text == w.text;
        }
        if p.kind != w.kind || p.text != w.text || p.kids.len() != w.kids.len() { return false; }
        (0..p.kids.len()).all(|i| self.same(self.file.parts[body].kids[i], self.other.parts[written].kids[i]))
    }
}
