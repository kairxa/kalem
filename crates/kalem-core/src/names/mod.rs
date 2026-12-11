pub mod family;

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::model::{
    Commonness, CultureInfo, GenderFilter, GeneratedName, NameFilter, NameGender, NameOrder,
    NamePart, NamePartKind, NameSource, NamesInfo,
};
use crate::{Error, Result};

pub fn data() -> &'static NamesData {
    static DATA: OnceLock<NamesData> = OnceLock::new();
    DATA.get_or_init(|| {
        parse(include_bytes!(
            "../../../../src-tauri/resources/names.v1.json"
        ))
        .expect("names.v1.json parses")
    })
}

pub fn parse(bytes: &[u8]) -> std::result::Result<NamesData, String> {
    serde_json::from_slice(bytes).map_err(|e| e.to_string())
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct NamesData {
    pub v: u32,
    pub sources: Vec<NameSource>,
    pub cultures: BTreeMap<String, Culture>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Culture {
    pub name: String,
    pub order: NameOrder,
    pub families: u32,
    pub macrons: bool,
    #[serde(default)]
    pub given: Vec<Name>,
    #[serde(default)]
    pub family: Vec<Name>,
    #[serde(default)]
    pub single: Vec<Name>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Name {
    pub t: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub n: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub g: Option<NameGender>,
    #[serde(default = "one")]
    pub w: u32,
}

fn one() -> u32 {
    1
}

impl Culture {
    fn list(&self, kind: NamePartKind) -> &[Name] {
        match kind {
            NamePartKind::Given => &self.given,
            NamePartKind::Family => &self.family,
            NamePartKind::Single => &self.single,
            NamePartKind::Patronym => &self.given,
        }
    }

    fn mixable(&self) -> bool {
        !self.given.is_empty() && !self.family.is_empty()
    }
}

pub fn info(data: &NamesData) -> NamesInfo {
    NamesInfo {
        version: data.v,
        cultures: data
            .cultures
            .iter()
            .map(|(code, c)| CultureInfo {
                code: code.clone(),
                name: c.name.clone(),
                order: c.order,
                families: c.families,
                given: c.given.len() as u32,
                family: c.family.len() as u32,
                single: c.single.len() as u32,
                macrons: c.macrons,
            })
            .collect(),
        sources: data.sources.clone(),
    }
}

pub struct SplitMix64(u64);

impl SplitMix64 {
    pub fn new(seed: u64) -> Self {
        SplitMix64(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, n: usize) -> usize {
        ((u128::from(self.next_u64()) * n as u128) >> 64) as usize
    }
}

fn pool<'a>(list: &[&'a Name], commonness: Commonness) -> Vec<(&'a Name, u64)> {
    let mut ranked: Vec<&Name> = list.to_vec();
    ranked.sort_by_key(|n| std::cmp::Reverse(n.w));
    let n = ranked.len();
    match commonness {
        Commonness::Common => ranked
            .into_iter()
            .take(n.div_ceil(4).max(1))
            .map(|x| (x, u64::from(x.w.max(1))))
            .collect(),
        Commonness::Any => ranked
            .into_iter()
            .map(|x| (x, u64::from(x.w.max(1))))
            .collect(),
        Commonness::Rare => {
            let k = n.div_ceil(2).max(1).min(n);
            ranked.into_iter().skip(n - k).map(|x| (x, 1)).collect()
        }
    }
}

fn pick<'a>(rng: &mut SplitMix64, pool: &[(&'a Name, u64)]) -> Option<&'a Name> {
    let total: u64 = pool.iter().map(|(_, w)| w).sum();
    if total == 0 {
        return None;
    }
    let mut r = ((u128::from(rng.next_u64()) * u128::from(total)) >> 64) as u64;
    for (name, w) in pool {
        if r < *w {
            return Some(name);
        }
        r -= w;
    }
    None
}

fn gender_ok(g: Option<NameGender>, filter: GenderFilter) -> bool {
    let g = g.unwrap_or(NameGender::U);
    match filter {
        GenderFilter::Any => true,
        GenderFilter::M => matches!(g, NameGender::M | NameGender::U),
        GenderFilter::F => matches!(g, NameGender::F | NameGender::U),
    }
}

fn draw(
    rng: &mut SplitMix64,
    data: &NamesData,
    code: &str,
    kind: NamePartKind,
    filter: &NameFilter,
    taken: &[&str],
) -> Option<NamePart> {
    let culture = &data.cultures[code];
    let list: Vec<&Name> = culture
        .list(kind)
        .iter()
        .filter(|n| kind == NamePartKind::Family || gender_ok(n.g, filter.gender))
        .filter(|n| !taken.contains(&n.t.as_str()))
        .collect();
    let name = pick(rng, &pool(&list, filter.commonness))?;
    Some(NamePart {
        kind,
        text: name.t.clone(),
        native: name.n.clone(),
        culture: code.to_string(),
    })
}

fn gender_of(data: &NamesData, part: &NamePart) -> NameGender {
    data.cultures
        .get(&part.culture)
        .and_then(|c| c.list(part.kind).iter().find(|n| n.t == part.text))
        .and_then(|n| n.g)
        .unwrap_or(NameGender::U)
}

fn one_name(
    rng: &mut SplitMix64,
    data: &NamesData,
    cultures: &[&str],
    mixable: &[&str],
    filter: &NameFilter,
) -> Option<GeneratedName> {
    let fixed = filter.fixed.clone().unwrap_or_default();
    let mix = filter.mix && mixable.len() >= 2;
    let (gc, fc): (String, String) = if mix {
        let gc = match &fixed.given {
            Some(p) => p.culture.clone(),
            None => {
                let pool: Vec<&str> = match &fixed.family {
                    Some(f) => mixable
                        .iter()
                        .copied()
                        .filter(|c| *c != f.culture)
                        .collect(),
                    None => mixable.to_vec(),
                };
                pool.get(rng.below(pool.len().max(1)))?.to_string()
            }
        };
        let fc = match &fixed.family {
            Some(p) => p.culture.clone(),
            None => {
                let pool: Vec<&str> = mixable.iter().copied().filter(|c| *c != gc).collect();
                pool.get(rng.below(pool.len().max(1)))?.to_string()
            }
        };
        (gc, fc)
    } else {
        let needs = |c: &&str| {
            let c = &data.cultures[*c];
            (fixed.given.is_none() || !c.given.is_empty())
                && (fixed.family.is_none() || !c.family.is_empty())
        };
        let fitting: Vec<&str> = cultures.iter().copied().filter(needs).collect();
        let pool = if fitting.is_empty() {
            cultures.to_vec()
        } else {
            fitting
        };
        let c = pool[rng.below(pool.len())].to_string();
        (c.clone(), c)
    };
    let order = match data.cultures.get(&fc).map(|c| c.order) {
        Some(NameOrder::FamilyGiven) => NameOrder::FamilyGiven,
        Some(NameOrder::Single) if !mix && fixed.given.is_none() && fixed.family.is_none() => {
            NameOrder::Single
        }
        _ => NameOrder::GivenFamily,
    };
    let (g, parts) = if order == NameOrder::Single {
        let s = draw(rng, data, &gc, NamePartKind::Single, filter, &[])?;
        (s.clone(), vec![s])
    } else {
        let g = match fixed.given {
            Some(p) => p,
            None => draw(rng, data, &gc, NamePartKind::Given, filter, &[])?,
        };
        let families = data.cultures.get(&fc).map_or(1, |c| c.families.max(1)) as usize;
        let mut fam: Vec<NamePart> = fixed.family.into_iter().collect();
        while fam.len() < families {
            let taken: Vec<&str> = fam.iter().map(|p| p.text.as_str()).collect();
            match draw(rng, data, &fc, NamePartKind::Family, filter, &taken) {
                Some(p) => fam.push(p),
                None if !fam.is_empty() => break,
                None => return None,
            }
        }
        let parts = if order == NameOrder::FamilyGiven {
            fam.into_iter().chain([g.clone()]).collect()
        } else {
            [g.clone()].into_iter().chain(fam).collect()
        };
        (g, parts)
    };
    let first = &parts[0].culture;
    let culture = if parts.iter().all(|p| &p.culture == first) {
        first.clone()
    } else {
        let fam = parts
            .iter()
            .find(|p| p.kind == NamePartKind::Family)
            .map_or(fc.as_str(), |p| p.culture.as_str());
        format!("{}+{fam}", g.culture)
    };
    Some(GeneratedName {
        display: parts
            .iter()
            .map(|p| p.text.as_str())
            .collect::<Vec<_>>()
            .join(" "),
        culture,
        order,
        gender: gender_of(data, &g),
        parts,
    })
}

pub fn generate(data: &NamesData, filter: &NameFilter, seed: u64) -> Result<Vec<GeneratedName>> {
    if !(1..=100).contains(&filter.count) {
        return Err(Error::Invalid(format!(
            "count {} is not 1–100",
            filter.count
        )));
    }
    if let Some(bad) = filter
        .cultures
        .iter()
        .find(|c| !data.cultures.contains_key(*c))
    {
        return Err(Error::Invalid(format!("unknown culture {bad}")));
    }
    let cultures: Vec<&str> = if filter.cultures.is_empty() {
        data.cultures.keys().map(String::as_str).collect()
    } else {
        let mut c: Vec<&str> = filter.cultures.iter().map(String::as_str).collect();
        c.sort_unstable();
        c.dedup();
        c
    };
    let mixable: Vec<&str> = cultures
        .iter()
        .copied()
        .filter(|c| data.cultures[*c].mixable())
        .collect();
    let mix = filter.mix && mixable.len() >= 2;
    let pool: &[&str] = if mix { &mixable } else { &cultures };
    let mut rng = SplitMix64::new(filter.seed.map_or(seed, u64::from));
    let count = filter.count as usize;
    let mut out: Vec<GeneratedName> = Vec::new();
    for _ in 0..50 * count {
        if out.len() == count {
            break;
        }
        if let Some(name) = one_name(&mut rng, data, pool, &mixable, filter)
            && !out.iter().any(|n| n.display == name.display)
        {
            out.push(name);
        }
    }
    Ok(out)
}

pub fn clock_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64)
}
