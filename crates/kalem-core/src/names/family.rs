use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::Deserialize;

use super::{Name, NamesData, SplitMix64, gender_ok, pick, pool};
use crate::model::{
    Commonness, FamilyLink, FamilyMember, FamilyNote, FamilyPlan, FamilyRelation, FamilyRequest,
    FamilyRole, FamilySide, FamilySuggestion, GenderFilter, GeneratedName, GenerationRule,
    LineRule, NameGender, NameOrder, NamePart, NamePartKind, NasabStyle,
};
use crate::{Error, Result};

#[derive(Debug, Clone, Deserialize)]
pub struct RulesData {
    pub v: u32,
    pub cultures: BTreeMap<String, CultureRules>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Surname {
    Shared,
    Paternal,
    Double,
    #[default]
    None,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpouseRule {
    #[default]
    Takes,
    Keeps,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CultureRules {
    #[serde(default)]
    pub surname: Surname,
    #[serde(default)]
    pub spouse: SpouseRule,
    #[serde(default)]
    pub reading: bool,
    #[serde(default)]
    pub birth_order: Vec<Vec<String>>,
    #[serde(default)]
    pub generation: bool,
    #[serde(default)]
    pub nasab: Option<Nasab>,
    #[serde(default)]
    pub lines: Vec<LineRule>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Nasab {
    pub bin: [String; 2],
    pub ibn: [String; 2],
}

impl Nasab {
    fn particles(&self) -> [&str; 4] {
        [&self.bin[0], &self.bin[1], &self.ibn[0], &self.ibn[1]]
    }
}

pub fn parse_rules(bytes: &[u8]) -> std::result::Result<RulesData, String> {
    serde_json::from_slice(bytes).map_err(|e| e.to_string())
}

pub fn rules() -> &'static RulesData {
    static RULES: OnceLock<RulesData> = OnceLock::new();
    RULES.get_or_init(|| {
        parse_rules(include_bytes!(
            "../../../../src-tauri/resources/family.v1.json"
        ))
        .expect("family.v1.json parses")
    })
}

pub fn given_part(n: &GeneratedName) -> Option<&NamePart> {
    n.parts
        .iter()
        .find(|p| matches!(p.kind, NamePartKind::Given | NamePartKind::Single))
}

pub fn family_parts(n: &GeneratedName) -> Vec<&NamePart> {
    n.parts
        .iter()
        .filter(|p| p.kind == NamePartKind::Family)
        .collect()
}

fn patronym_part(n: &GeneratedName) -> Option<&NamePart> {
    n.parts.iter().find(|p| p.kind == NamePartKind::Patronym)
}

fn culture_of(n: &GeneratedName) -> String {
    n.parts
        .iter()
        .find(|p| p.kind == NamePartKind::Family)
        .or_else(|| given_part(n))
        .map_or_else(|| n.culture.clone(), |p| p.culture.clone())
}

fn list_of<'a>(data: &'a NamesData, culture: &str, kind: NamePartKind) -> Vec<&'a Name> {
    data.cultures
        .get(culture)
        .map(|c| match kind {
            NamePartKind::Family => &c.family,
            NamePartKind::Single => &c.single,
            NamePartKind::Given | NamePartKind::Patronym => &c.given,
        })
        .into_iter()
        .flatten()
        .collect()
}

fn native_of(data: &NamesData, p: &NamePart) -> Option<String> {
    p.native.clone().or_else(|| {
        list_of(data, &p.culture, p.kind)
            .into_iter()
            .find(|n| n.t == p.text)
            .and_then(|n| n.n.clone())
    })
}

fn gender_of(data: &NamesData, p: &NamePart) -> NameGender {
    list_of(data, &p.culture, p.kind)
        .into_iter()
        .find(|n| n.t == p.text)
        .and_then(|n| n.g)
        .unwrap_or(NameGender::U)
}

const SMALL_KANA: &[char] = &['ゃ', 'ゅ', 'ょ', 'ぁ', 'ぃ', 'ぅ', 'ぇ', 'ぉ'];

pub fn reading_prefix(reading: &str) -> Option<String> {
    let mut units: Vec<String> = Vec::new();
    for c in reading.chars() {
        match units.last_mut() {
            Some(u) if SMALL_KANA.contains(&c) => u.push(c),
            _ => {
                if units.len() == 2 {
                    break;
                }
                units.push(c.to_string());
            }
        }
    }
    (units.len() == 2).then(|| units.concat())
}

#[derive(Debug, Clone)]
enum Slot {
    Derived(NamePart),
    Fixed(NamePart),
    Draw,
}

#[derive(Debug, Clone)]
struct Patronym {
    name: String,
    native: Option<String>,
    culture: String,
    particles: Option<[String; 2]>,
}

impl Patronym {
    fn part(&self, gender: NameGender) -> NamePart {
        let (text, native) = match &self.particles {
            None => (self.name.clone(), self.native.clone()),
            Some(p) => {
                let particle = if gender == NameGender::F {
                    &p[1]
                } else {
                    &p[0]
                };
                (format!("{particle} {}", self.name), None)
            }
        };
        NamePart {
            kind: NamePartKind::Patronym,
            text,
            native,
            culture: self.culture.clone(),
        }
    }
}

enum Given<'a> {
    Derived(NamePart),
    Fixed(NamePart),
    Draw {
        kind: NamePartKind,
        culture: String,
        pool: Vec<(&'a Name, u64)>,
    },
}

struct Shape<'a> {
    given: Given<'a>,
    family: Vec<Slot>,
    exclude: Vec<String>,
    family_pool: Vec<(&'a Name, u64)>,
    family_culture: String,
    patronym: Option<Patronym>,
    rule_order: NameOrder,
    notes: Vec<FamilyNote>,
    taken_display: Vec<String>,
    taken_given: Vec<String>,
}

fn invalid<T>(m: impl Into<String>) -> Result<T> {
    Err(Error::Invalid(m.into()))
}

pub fn suggest(
    data: &NamesData,
    rules: &RulesData,
    req: &FamilyRequest,
    clock_seed: u64,
) -> Result<FamilySuggestion> {
    if !(1..=20).contains(&req.count) {
        return invalid(format!("count {} is not 1–20", req.count));
    }
    let shape = shape(data, rules, req)?;
    let mut rng = SplitMix64::new(req.seed.map_or(clock_seed, u64::from));
    let count = req.count as usize;
    let mut out: Vec<GeneratedName> = Vec::new();
    for _ in 0..50 * count {
        if out.len() == count {
            break;
        }
        if let Some(n) = shape.draw(&mut rng, data)
            && !out.iter().any(|o| o.display == n.display)
        {
            out.push(n);
        }
    }
    let mut derived: Vec<NamePartKind> = Vec::new();
    if let Given::Derived(p) = &shape.given {
        derived.push(p.kind);
    }
    if shape.family.iter().any(|s| matches!(s, Slot::Derived(_))) {
        derived.push(NamePartKind::Family);
    }
    if shape.patronym.is_some() {
        derived.push(NamePartKind::Patronym);
    }
    let mut notes = shape.notes.clone();
    notes.sort_by_key(|n| note_rank(*n));
    notes.dedup();
    Ok(FamilySuggestion {
        names: out,
        derived,
        notes,
    })
}

fn note_rank(n: FamilyNote) -> u8 {
    match n {
        FamilyNote::NoGenerationMatch => 0,
        FamilyNote::NoReadingMatch => 1,
        FamilyNote::NoBirthOrderName => 2,
        FamilyNote::NoFather => 3,
        FamilyNote::NoMother => 4,
        FamilyNote::NoFamilyName => 5,
    }
}

fn check(data: &NamesData, req: &FamilyRequest) -> Result<()> {
    let known = |c: &str| data.cultures.contains_key(c);
    if !req.culture.is_empty() && !known(&req.culture) {
        return invalid(format!("unknown culture {}", req.culture));
    }
    if let Some(c) = &req.rules.child_culture
        && !known(c)
    {
        return invalid(format!("unknown culture {c}"));
    }
    let names = std::iter::once(&req.person).chain(req.members.iter().map(|m| &m.name));
    for n in names {
        if let Some(p) = n.parts.iter().find(|p| !known(&p.culture)) {
            return invalid(format!("unknown culture {}", p.culture));
        }
    }
    if given_part(&req.person).is_none() && family_parts(&req.person).is_empty() {
        return invalid("the person has no name parts");
    }
    match (req.role, req.side) {
        (FamilyRole::Grandparent, None) => invalid("a grandparent needs a side"),
        (FamilyRole::Grandparent, Some(_)) | (_, None) => Ok(()),
        (_, Some(_)) => invalid("only a grandparent has a side"),
    }
}

fn shape<'a>(data: &'a NamesData, rules: &RulesData, req: &FamilyRequest) -> Result<Shape<'a>> {
    check(data, req)?;
    let p = &req.person;
    let member = |role: FamilyRole| req.members.iter().find(|m| m.role == role);
    let of_role = |role: FamilyRole| -> Vec<&FamilyMember> {
        req.members.iter().filter(|m| m.role == role).collect()
    };
    let (father, mother, spouse) = (
        member(FamilyRole::Father),
        member(FamilyRole::Mother),
        member(FamilyRole::Spouse),
    );
    let siblings = of_role(FamilyRole::Sibling);
    let children = of_role(FamilyRole::Child);
    let p_culture = culture_of(p);
    let p_given = given_part(p);
    let p_family: Vec<NamePart> = family_parts(p).into_iter().cloned().collect();

    let p_is_father = p.gender != NameGender::F;
    let spouse_name = spouse.map(|m| &m.name);
    let (child_father, child_mother): (Option<&GeneratedName>, Option<&GeneratedName>) =
        if p_is_father {
            (Some(p), spouse_name)
        } else {
            (spouse_name, Some(p))
        };

    let role = req.role;
    let rule_culture = match role {
        FamilyRole::Child => req
            .rules
            .child_culture
            .clone()
            .unwrap_or_else(|| child_father.map_or(p_culture.clone(), culture_of)),
        _ => p_culture.clone(),
    };
    let own = if req.culture.is_empty() {
        p_given.map_or(p_culture.clone(), |g| g.culture.clone())
    } else {
        req.culture.clone()
    };
    for c in [&rule_culture, &own] {
        if !data.cultures.contains_key(c) {
            return invalid(format!("unknown culture {c}"));
        }
    }
    let block = rules
        .cultures
        .get(&rule_culture)
        .cloned()
        .unwrap_or_default();
    let own_data = &data.cultures[&own];
    let rule_order = data.cultures[&rule_culture].order;

    let r = &req.rules;
    let keep_surname = r.keep_surname && block.surname == Surname::Shared;
    let generation = if block.generation {
        r.generation
    } else {
        GenerationRule::Off
    };
    let reading = block.reading && r.reading;
    let birth_order = r.birth_order && !block.birth_order.is_empty();
    let nasab = match (&block.nasab, r.nasab) {
        (Some(n), NasabStyle::Bin) => Some(Some(n.bin.clone())),
        (Some(n), NasabStyle::Ibn) => Some(Some(n.ibn.clone())),
        (Some(_), NasabStyle::Plain) => Some(None),
        _ => None,
    };
    let line = if block.surname == Surname::None && block.lines.contains(&r.line) {
        r.line
    } else {
        LineRule::None
    };
    let patronym_on = nasab.is_some() || line == LineRule::Patronym;
    let kin = matches!(role, FamilyRole::Sibling | FamilyRole::Child);
    let mut notes: Vec<FamilyNote> = Vec::new();

    let mode = match (block.surname, line) {
        (Surname::None, LineRule::Clan) => Surname::Paternal,
        (s, _) => s,
    };
    let g = req.gender;
    let derive_all = |from: &[NamePart], notes: &mut Vec<FamilyNote>| -> Vec<Slot> {
        if from.is_empty() {
            notes.push(FamilyNote::NoFamilyName);
            vec![Slot::Draw]
        } else {
            from.iter().cloned().map(Slot::Derived).collect()
        }
    };
    let fam_of = |m: Option<&FamilyMember>| -> Option<Vec<NamePart>> {
        m.map(|m| family_parts(&m.name).into_iter().cloned().collect())
    };
    let nth = |v: &[NamePart], i: usize| v.get(i).cloned().map_or(Slot::Draw, Slot::Derived);
    let side = req.side;
    let mut exclude: Vec<String> = Vec::new();
    let mut family: Vec<Slot> = match mode {
        Surname::Shared => match role {
            FamilyRole::Father | FamilyRole::Sibling | FamilyRole::Child => {
                derive_all(&p_family, &mut notes)
            }
            FamilyRole::Grandparent if side == Some(FamilySide::Paternal) => {
                derive_all(&p_family, &mut notes)
            }
            FamilyRole::Mother | FamilyRole::Spouse if !keep_surname => {
                derive_all(&p_family, &mut notes)
            }
            FamilyRole::Grandparent => match fam_of(mother) {
                Some(f) if keep_surname && !f.is_empty() => {
                    f.into_iter().map(Slot::Derived).collect()
                }
                _ => vec![Slot::Draw],
            },
            _ => vec![Slot::Draw],
        },
        Surname::Paternal => match role {
            FamilyRole::Father | FamilyRole::Sibling => derive_all(&p_family, &mut notes),
            FamilyRole::Grandparent if g == GenderFilter::M => match side {
                Some(FamilySide::Paternal) => derive_all(&p_family, &mut notes),
                _ => match fam_of(mother) {
                    Some(f) if !f.is_empty() => f.into_iter().map(Slot::Derived).collect(),
                    _ => vec![Slot::Draw],
                },
            },
            FamilyRole::Child => match child_father {
                Some(f) => {
                    let parts: Vec<NamePart> = family_parts(f).into_iter().cloned().collect();
                    derive_all(&parts, &mut notes)
                }
                None => {
                    notes.push(FamilyNote::NoFather);
                    vec![Slot::Draw]
                }
            },
            _ => {
                exclude = p_family.iter().map(|x| x.text.clone()).collect();
                vec![Slot::Draw]
            }
        },
        Surname::Double => {
            let pf = &p_family;
            match role {
                FamilyRole::Father => vec![nth(pf, 0), Slot::Draw],
                FamilyRole::Mother => vec![nth(pf, 1), Slot::Draw],
                FamilyRole::Sibling => vec![nth(pf, 0), nth(pf, 1)],
                FamilyRole::Spouse => vec![Slot::Draw, Slot::Draw],
                FamilyRole::Child => {
                    let first =
                        |n: Option<&GeneratedName>, note: FamilyNote, notes: &mut Vec<_>| match n {
                            Some(n) => family_parts(n)
                                .first()
                                .map_or(Slot::Draw, |x| Slot::Derived((*x).clone())),
                            None => {
                                notes.push(note);
                                Slot::Draw
                            }
                        };
                    vec![
                        first(child_father, FamilyNote::NoFather, &mut notes),
                        first(child_mother, FamilyNote::NoMother, &mut notes),
                    ]
                }
                FamilyRole::Grandparent => {
                    let (from_p, parent) = match side {
                        Some(FamilySide::Paternal) => (0, father),
                        _ => (1, mother),
                    };
                    match g {
                        GenderFilter::M => vec![nth(pf, from_p), Slot::Draw],
                        GenderFilter::F => {
                            let second = fam_of(parent).map_or(Slot::Draw, |f| nth(&f, 1));
                            vec![second, Slot::Draw]
                        }
                        GenderFilter::Any => vec![Slot::Draw, Slot::Draw],
                    }
                }
            }
        }
        Surname::None => {
            let n = if line == LineRule::Patronym && kin {
                0
            } else {
                own_data.families as usize
            };
            vec![Slot::Draw; n]
        }
    };
    if let Some(f) = req.fixed.as_ref().and_then(|x| x.family.clone())
        && let Some(s) = family.iter_mut().find(|s| matches!(s, Slot::Draw))
    {
        *s = Slot::Fixed(f);
    }
    if own_data.family.is_empty() {
        family.retain(|s| !matches!(s, Slot::Draw));
    }

    let strip = |text: &str| -> String {
        let particles = block.nasab.as_ref().map(|n| n.particles());
        match text.split_once(' ') {
            Some((first, rest)) if particles.is_some_and(|ps| ps.contains(&first)) => {
                rest.to_string()
            }
            _ => text.to_string(),
        }
    };
    let p_patronym_name = patronym_part(p).map(|x| NamePart {
        kind: NamePartKind::Given,
        text: strip(&x.text),
        native: None,
        culture: x.culture.clone(),
    });
    let source = |n: &NamePart| Patronym {
        name: n.text.clone(),
        native: native_of(data, n),
        culture: n.culture.clone(),
        particles: nasab.clone().flatten(),
    };
    let patronym = if patronym_on && kin {
        let from: Option<NamePart> = match role {
            FamilyRole::Sibling => father
                .and_then(|f| given_part(&f.name).cloned())
                .or_else(|| p_patronym_name.clone()),
            _ => child_father.and_then(|f| given_part(f).cloned()),
        };
        if from.is_none() {
            notes.push(FamilyNote::NoFather);
        }
        from.as_ref().map(source)
    } else {
        None
    };

    let given_kind = if own_data.order == NameOrder::Single {
        NamePartKind::Single
    } else {
        NamePartKind::Given
    };
    let taken_given: Vec<&str> = std::iter::once(p)
        .chain(req.members.iter().map(|m| &m.name))
        .filter_map(|n| given_part(n).map(|g| g.text.as_str()))
        .collect();
    let given = match (role, &p_patronym_name) {
        (FamilyRole::Father, Some(name)) if patronym_on => {
            let mut part = name.clone();
            part.kind = given_kind;
            part.native = native_of(data, &part);
            Given::Derived(part)
        }
        _ => match req.fixed.as_ref().and_then(|x| x.given.clone()) {
            Some(fixed) => Given::Fixed(fixed),
            None => {
                let list: Vec<&Name> = list_of(data, &own, given_kind)
                    .into_iter()
                    .filter(|n| gender_ok(n.g, g))
                    .filter(|n| !taken_given.contains(&n.t.as_str()))
                    .collect();
                let mut chosen = list.clone();
                let mut ordered = false;
                if birth_order && kin {
                    let place = match role {
                        FamilyRole::Sibling => 2 + siblings.len(),
                        _ => 1 + children.len(),
                    };
                    let wanted = block.birth_order.get(place - 1);
                    let hits: Vec<&Name> = match (g, wanted) {
                        (GenderFilter::M, Some(w)) => list
                            .iter()
                            .copied()
                            .filter(|n| n.n.as_ref().is_some_and(|x| w.contains(x)))
                            .collect(),
                        _ => Vec::new(),
                    };
                    if hits.is_empty() {
                        notes.push(FamilyNote::NoBirthOrderName);
                    } else {
                        chosen = hits;
                        ordered = true;
                    }
                }
                let reference: Option<Option<String>> = match role {
                    FamilyRole::Sibling => Some(p_given.and_then(|x| native_of(data, x))),
                    FamilyRole::Child => children
                        .first()
                        .map(|c| given_part(&c.name).and_then(|x| native_of(data, x))),
                    _ => None,
                };
                if reading
                    && kin
                    && !ordered
                    && let Some(reference) = &reference
                {
                    match reference.as_deref().and_then(reading_prefix) {
                        Some(prefix) => {
                            let hits: Vec<&Name> = chosen
                                .iter()
                                .copied()
                                .filter(|n| n.n.as_ref().is_some_and(|x| x.starts_with(&prefix)))
                                .collect();
                            if hits.is_empty() {
                                notes.push(FamilyNote::NoReadingMatch);
                            } else {
                                chosen = hits;
                            }
                        }
                        None => notes.push(FamilyNote::NoReadingMatch),
                    }
                }
                if generation != GenerationRule::Off
                    && kin
                    && let Some(reference) = &reference
                {
                    let at = usize::from(generation == GenerationRule::Second);
                    let ch = reference
                        .as_deref()
                        .filter(|r| r.chars().count() == 2)
                        .and_then(|r| r.chars().nth(at));
                    let hits: Vec<&Name> = match ch {
                        Some(ch) => chosen
                            .iter()
                            .copied()
                            .filter(|n| {
                                n.n.as_ref().is_some_and(|x| {
                                    x.chars().count() == 2 && x.chars().nth(at) == Some(ch)
                                })
                            })
                            .collect(),
                        None => Vec::new(),
                    };
                    if hits.is_empty() {
                        notes.push(FamilyNote::NoGenerationMatch);
                    } else {
                        chosen = hits;
                    }
                }
                Given::Draw {
                    kind: given_kind,
                    culture: own.clone(),
                    pool: pool(&chosen, Commonness::Any),
                }
            }
        },
    };

    let family_pool = if family.iter().any(|s| matches!(s, Slot::Draw)) {
        pool(&list_of(data, &own, NamePartKind::Family), Commonness::Any)
    } else {
        Vec::new()
    };
    let taken_display = std::iter::once(p)
        .chain(req.members.iter().map(|m| &m.name))
        .map(|n| n.display.clone())
        .collect();
    let taken_given = taken_given.iter().map(|s| s.to_string()).collect();
    Ok(Shape {
        given,
        family,
        exclude,
        family_pool,
        family_culture: own,
        patronym,
        rule_order,
        notes,
        taken_display,
        taken_given,
    })
}

impl Shape<'_> {
    fn draw(&self, rng: &mut SplitMix64, data: &NamesData) -> Option<GeneratedName> {
        let given = match &self.given {
            Given::Derived(p) | Given::Fixed(p) => p.clone(),
            Given::Draw {
                kind,
                culture,
                pool,
            } => {
                let n = pick(rng, pool)?;
                NamePart {
                    kind: *kind,
                    text: n.t.clone(),
                    native: n.n.clone(),
                    culture: culture.clone(),
                }
            }
        };
        let mut family: Vec<NamePart> = Vec::new();
        for slot in &self.family {
            match slot {
                Slot::Derived(p) | Slot::Fixed(p) => family.push(p.clone()),
                Slot::Draw => {
                    let taken = |t: &str, so_far: &[NamePart]| {
                        self.exclude.iter().any(|x| x == t)
                            || so_far.iter().any(|p| p.text == t)
                            || self.family.iter().any(|s| match s {
                                Slot::Derived(p) | Slot::Fixed(p) => p.text == t,
                                Slot::Draw => false,
                            })
                    };
                    let mut n = pick(rng, &self.family_pool)?;
                    if taken(&n.t, &family) {
                        let rest: Vec<(&Name, u64)> = self
                            .family_pool
                            .iter()
                            .filter(|(x, _)| !taken(&x.t, &family))
                            .copied()
                            .collect();
                        n = pick(rng, &rest)?;
                    }
                    family.push(NamePart {
                        kind: NamePartKind::Family,
                        text: n.t.clone(),
                        native: n.n.clone(),
                        culture: self.family_culture.clone(),
                    });
                }
            }
        }
        let gender = gender_of(data, &given);
        let patronym = self.patronym.as_ref().map(|p| p.part(gender));
        let single = given.kind == NamePartKind::Single && family.is_empty() && patronym.is_none();
        let order = if single {
            NameOrder::Single
        } else if self.rule_order == NameOrder::FamilyGiven {
            NameOrder::FamilyGiven
        } else {
            NameOrder::GivenFamily
        };
        let head: Vec<NamePart> = std::iter::once(given.clone()).chain(patronym).collect();
        let culture = match family.first() {
            Some(f) if f.culture != given.culture => format!("{}+{}", given.culture, f.culture),
            _ => given.culture.clone(),
        };
        let parts: Vec<NamePart> = if order == NameOrder::FamilyGiven {
            family.into_iter().chain(head).collect()
        } else {
            head.into_iter().chain(family).collect()
        };
        let display = parts
            .iter()
            .map(|p| p.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        if self.taken_display.contains(&display) || self.taken_given.contains(&given.text) {
            return None;
        }
        Some(GeneratedName {
            display,
            culture,
            order,
            gender,
            parts,
        })
    }
}

fn parent(n: &GeneratedName) -> FamilyRelation {
    match n.gender {
        NameGender::M => FamilyRelation::Father,
        NameGender::F => FamilyRelation::Mother,
        NameGender::U => FamilyRelation::Parent,
    }
}

type Who = Option<(FamilyRole, Option<FamilySide>)>;

fn relation(x: Who, xn: &GeneratedName, y: Who) -> Option<FamilyRelation> {
    use FamilyRelation as R;
    use FamilyRole::*;
    match (x, y) {
        (None, Some((y, _))) => Some(match y {
            Father | Mother => R::Child,
            Sibling => R::Sibling,
            Spouse => R::Spouse,
            Child => parent(xn),
            Grandparent => R::Grandchild,
        }),
        (Some((x, xs)), y) => {
            let y_role = y.map(|(r, _)| r);
            let y_side = y.and_then(|(_, s)| s);
            match (x, y_role) {
                (Father, None) => Some(R::Father),
                (Father, Some(Mother)) => Some(R::Spouse),
                (Father, Some(Sibling)) => Some(R::Father),
                (Father, Some(Grandparent)) if y_side == Some(FamilySide::Paternal) => {
                    Some(R::Child)
                }
                (Mother, None) => Some(R::Mother),
                (Mother, Some(Father)) => Some(R::Spouse),
                (Mother, Some(Sibling)) => Some(R::Mother),
                (Mother, Some(Grandparent)) if y_side == Some(FamilySide::Maternal) => {
                    Some(R::Child)
                }
                (Sibling, None) => Some(R::Sibling),
                (Sibling, Some(Father | Mother)) => Some(R::Child),
                (Sibling, Some(Sibling)) => Some(R::Sibling),
                (Sibling, Some(Grandparent)) => Some(R::Grandchild),
                (Spouse, None) => Some(R::Spouse),
                (Spouse, Some(Child)) => Some(parent(xn)),
                (Child, None) => Some(R::Child),
                (Child, Some(Spouse)) => Some(R::Child),
                (Child, Some(Child)) => Some(R::Sibling),
                (Grandparent, None) => Some(R::Grandparent),
                (Grandparent, Some(Father)) if xs == Some(FamilySide::Paternal) => Some(parent(xn)),
                (Grandparent, Some(Mother)) if xs == Some(FamilySide::Maternal) => Some(parent(xn)),
                (Grandparent, Some(Sibling)) => Some(R::Grandparent),
                (Grandparent, Some(Grandparent)) if xs == y_side => Some(R::Spouse),
                _ => None,
            }
        }
        (None, None) => None,
    }
}

pub fn links(plan: &FamilyPlan, ids: &[String]) -> Vec<Vec<FamilyLink>> {
    let who: Vec<(Who, &GeneratedName)> = std::iter::once((None, &plan.person.name))
        .chain(
            plan.members
                .iter()
                .map(|m| (Some((m.role, m.side)), &m.name)),
        )
        .collect();
    who.iter()
        .enumerate()
        .map(|(i, (x, xn))| {
            who.iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .filter_map(|(j, (y, _))| {
                    relation(*x, xn, *y).map(|relation| FamilyLink {
                        relation,
                        of: ids[j].clone(),
                    })
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading_prefixes() {
        assert_eq!(reading_prefix("はると").as_deref(), Some("はる"));
        assert_eq!(reading_prefix("りょうた").as_deref(), Some("りょう"));
        assert_eq!(reading_prefix("きょうこ").as_deref(), Some("きょう"));
        assert_eq!(reading_prefix("しゅん").as_deref(), Some("しゅん"));
        assert_eq!(reading_prefix("ゆい").as_deref(), Some("ゆい"));
        assert_eq!(reading_prefix("ゆ"), None);
    }

    #[test]
    fn the_bundled_rules_parse() {
        let r = rules();
        assert_eq!(r.v, 1);
        assert_eq!(r.cultures["es"].surname, Surname::Double);
        assert_eq!(r.cultures["ja"].birth_order.len(), 5);
        assert!(r.cultures["ar"].nasab.is_some());
        assert_eq!(r.cultures["id"].lines, [LineRule::Clan, LineRule::Patronym]);
        for code in r.cultures.keys() {
            assert!(super::super::data().cultures.contains_key(code), "{code}");
        }
    }
}
