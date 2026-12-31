use crate::code::{File, Function};
use crate::lang::{self, Lang};
use crate::shape::{Key, Match, fixed_words, key, without_names};
use std::collections::{HashMap, HashSet};

const LONG_VALUE: usize = 20;
const SMALL_REPO: f64 = 1000.0;
const SMALLEST_REPEATED: u32 = 4;
const LARGEST_REPEATED: u32 = 400;
const MOST_VALUE_PARTS: usize = 5;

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

type Index<'a> = HashMap<Key<'a>, Vec<Place>>;

impl<'a> Search<'a> {
    pub fn new(files: &'a [File]) -> Self {
        let mut seen_in = HashMap::new();
        let mut functions = HashMap::new();
        for (file, function) in files.iter().flat_map(|file| file.functions.iter().map(move |f| (file, f))) {
            *functions.entry(file.lang).or_insert(0.0) += 1.0;
            for word in fixed_words(file, function.at, function) {
                *seen_in.entry((file.lang, word)).or_insert(0.0) += 1.0;
            }
        }
        Search { files, owners: files.iter().map(File::outermost_functions).collect(), seen_in, functions }
    }

    pub fn all(&self, limits: &Limits) -> Vec<Finding> {
        let again = self.written_again(limits);
        let bodies = |f: &Finding| f.places.iter().map(|p| self.body_of(*p)).collect::<HashSet<Place>>();
        let known: Vec<HashSet<Place>> = again.iter().map(bodies).collect();
        let mut repeated = self.repeated(limits);
        repeated.retain(|f| !known.iter().any(|k| bodies(f).is_subset(k)));
        let mut constants = self.constants();
        constants.retain(|f| f.score >= limits.score);
        [again, repeated, constants].into_iter().flatten().collect()
    }

    fn rarity(&self, file: &'a File, part: usize, function: &Function) -> f64 {
        let all = self.functions.get(&file.lang).copied().unwrap_or(1.0).max(SMALL_REPO);
        let seen_in = |word| self.seen_in.get(&(file.lang, word)).copied().unwrap_or(1.0);
        fixed_words(file, part, function).into_iter().map(|word| (all / seen_in(word)).ln()).sum()
    }

    fn body_of(&self, place: Place) -> Place {
        let file = &self.files[place.file];
        let function = file.functions.iter().find(|f| f.at == place.part || f.body == Some(place.part));
        let body = function.and_then(|f| f.body).and_then(|b| file.single(b));
        Place { part: body.unwrap_or(place.part), ..place }
    }

    fn places(&self, wanted: impl Fn(Place) -> bool) -> impl Iterator<Item = Place> {
        let all = self.files.iter().enumerate().flat_map(|(f, file)| (0..file.parts.len()).map(move |p| (f, p)));
        all.map(|(file, part)| Place { file, part }).filter(move |&place| wanted(place))
    }

    fn weight(&self, place: Place) -> u32 {
        self.files[place.file].parts[place.part].weight
    }

    fn written_again(&self, limits: &Limits) -> Vec<Finding> {
        let mut index: Index = HashMap::new();
        for place in self.places(|p| self.weight(p) >= limits.weight) {
            if let Some(key) = key(&self.files[place.file], place.part, None) {
                index.entry(key).or_default().push(place);
            }
        }
        let functions = self.files.iter().enumerate().flat_map(|(own, f)| f.functions.iter().map(move |f| (own, f)));
        joined(functions.filter_map(|(own, function)| self.copies(own, function, &index, limits)).collect())
    }

    fn copies(&self, own: usize, function: &'a Function, index: &Index, limits: &Limits) -> Option<Copies<'a>> {
        let file = &self.files[own];
        let body = Place { file: own, part: file.single(function.body?)? };
        let alike = index.get(&key(file, body.part, Some(function))?)?;
        let score = self.rarity(file, body.part, function);
        if self.weight(body) < limits.weight || function.name.is_empty() || score < limits.score {
            return None;
        }
        let elsewhere = |p: &Place| p.file != own || !file.within(p.part, function.at);
        let same = |p: &Place| Match::new(file, function, &self.files[p.file]).same(body.part, p.part);
        let places: Vec<Place> = alike.iter().copied().filter(|p| elsewhere(p) && same(p)).collect();
        (!places.is_empty()).then(|| Copies { score, names: vec![&function.name], body, places })
    }

    fn owner(&self, place: Place) -> Option<usize> {
        self.owners[place.file][place.part]
    }

    fn repeated(&self, limits: &Limits) -> Vec<Finding> {
        let groups = self.same_shape(limits).into_values();
        let twice: Vec<Vec<Place>> = groups.filter(|g| self.in_two_functions(g)).collect();
        let inside: HashSet<Place> = twice.iter().flatten().copied().collect();
        let covered = |p: &Place| self.files[p.file].above(p.part).any(|part| inside.contains(&Place { part, ..*p }));
        let widest = twice.into_iter().filter(|g| !g.iter().all(covered));
        widest.filter_map(|places| self.shared(places)).filter(|f| f.score >= limits.score).collect()
    }

    fn same_shape(&self, limits: &Limits) -> HashMap<(Lang, u64), Vec<Place>> {
        let weights = limits.weight.max(SMALLEST_REPEATED)..=LARGEST_REPEATED;
        let mut groups: HashMap<_, Vec<Place>> = HashMap::new();
        for place in self.places(|p| weights.contains(&self.weight(p))) {
            let file = &self.files[place.file];
            if let Some(owner) = self.owner(place).filter(|_| lang::stands_alone(file.parts[place.part].kind)) {
                let shape = without_names(file, place.part, &file.functions[owner].names);
                groups.entry((file.lang, shape)).or_default().push(place);
            }
        }
        groups
    }

    fn in_two_functions(&self, group: &[Place]) -> bool {
        group.iter().any(|p| (p.file, self.owner(*p)) != (group[0].file, self.owner(group[0])))
    }

    fn shared(&self, places: Vec<Place>) -> Option<Finding> {
        let file = &self.files[places[0].file];
        let owner = &file.functions[self.owner(places[0])?];
        let score = self.rarity(file, places[0].part, owner);
        Some(Finding { kind: "same code in two functions", score, name: owner.name.clone(), places })
    }

    fn constants(&self) -> Vec<Finding> {
        let mut groups: HashMap<(Lang, String), Vec<(&str, Place)>> = HashMap::new();
        for place in self.places(|p| self.is_constant(p)) {
            let file = &self.files[place.file];
            if let Some((name, value)) = constant(file, place.part) {
                groups.entry((file.lang, value)).or_default().push((name, place));
            }
        }
        let twice = groups.into_iter().filter(|((_, value), group)| group.len() > 1 && value.len() >= LONG_VALUE);
        twice.map(|((_, value), group)| repeated_value(&value, &group)).collect()
    }

    fn is_constant(&self, place: Place) -> bool {
        let file = &self.files[place.file];
        let is_outside = self.owner(place).is_none_or(|o| file.functions[o].at == place.part);
        is_outside && file.lang.words().constants.contains(&file.parts[place.part].kind)
    }
}

fn repeated_value(value: &str, group: &[(&str, Place)]) -> Finding {
    let names: Vec<&str> = group.iter().map(|(name, _)| *name).collect();
    let score = value.len() as f64 / 2.0;
    let places = group.iter().map(|(_, place)| *place).collect();
    Finding { kind: "same constant under two names", score, name: names.join(", "), places }
}

fn constant(file: &File, part: usize) -> Option<(&str, String)> {
    let is_declarator = |&k: &usize| file.parts[k].kind.contains("variable_declarat");
    let mut levels = std::iter::successors(Some(part), |&p| file.parts[p].kids.iter().copied().find(is_declarator));
    let (name, value) = levels.find_map(|p| name_and_value(file, p))?;
    let shown = file.shown(value);
    let is_code = shown.contains("=>") || shown.contains("func");
    let is_plain = file.parts[value].weight >= 1 && file.parts[value].kids.len() <= MOST_VALUE_PARTS && !is_code;
    is_plain.then_some((&file.parts[name].text, shown))
}

fn name_and_value(file: &File, part: usize) -> Option<(usize, usize)> {
    let kids = &file.parts[part].kids;
    let field = |k: usize| file.parts[k].field;
    let name = kids.iter().position(|&k| ["name", "left"].contains(&field(k)) && lang::is_name(file.parts[k].kind))?;
    let follows = |k: usize| field(k).is_empty() && file.parts[k].weight > 0;
    let is_value = |(at, k): (usize, usize)| ["value", "right"].contains(&field(k)) || at > name && follows(k);
    let value = (0..kids.len()).rev().find(|&at| is_value((at, kids[at])))?;
    Some((kids[name], kids[value]))
}

struct Copies<'a> {
    score: f64,
    names: Vec<&'a str>,
    body: Place,
    places: Vec<Place>,
}

impl Copies<'_> {
    fn is_the_same_as(&self, kept: &Copies) -> bool {
        let is_among_them = kept.places.contains(&self.body);
        is_among_them && (self.places.contains(&kept.body) || self.places.iter().all(|p| kept.places.contains(p)))
    }

    fn finding(mut self) -> Finding {
        self.names.sort_unstable();
        self.names.dedup();
        let places = [vec![self.body], self.places].concat();
        Finding { kind: "function written out again", score: self.score, name: self.names.join(", "), places }
    }
}

fn joined(mut all: Vec<Copies>) -> Vec<Finding> {
    all.sort_by(|a, b| b.places.len().cmp(&a.places.len()).then(a.body.cmp(&b.body)));
    let mut kept: Vec<Copies> = Vec::new();
    for copies in all {
        match kept.iter_mut().find(|k| copies.is_the_same_as(k)) {
            Some(same) => same.names.extend(copies.names),
            None => kept.push(copies),
        }
    }
    kept.into_iter().map(Copies::finding).collect()
}
