use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use zip::ZipArchive;

use crate::core::{Error, Result};

pub const PACK_ENTRY_NAME: &str = "thesaurus.json";
const MAX_JSON_BYTES: u64 = 32 * 1024 * 1024;
const MAX_QUERY_CHARS: usize = 128;
const MAX_SENSES_RETURNED: usize = 24;
const MAX_RELATED_PER_SENSE: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ThesaurusSense {
    pub pos: String,
    pub gloss: String,
    pub synonyms: Vec<String>,
    pub antonyms: Vec<String>,
    pub related: Vec<String>,
    #[serde(default)]
    pub register: Option<String>,
    #[serde(default)]
    pub nuance: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ThesaurusResult {
    pub query: String,
    pub lemma: Option<String>,
    pub installed: bool,
    #[serde(default)]
    pub lang: Option<String>,
    pub senses: Vec<ThesaurusSense>,
}

#[derive(Debug, Deserialize)]
struct RawPack {
    v: u32,
    s: Vec<RawSynset>,
    i: HashMap<String, Vec<u32>>,
}

#[derive(Debug, Deserialize)]
struct RawSynset(
    String,
    Vec<String>,
    String,
    #[serde(default)] Vec<String>,
    #[serde(default)] Vec<u32>,
    #[serde(default)] Option<String>,
    #[serde(default)] Option<String>,
);

#[derive(Debug)]
struct Synset {
    pos: u8,
    members: Vec<Box<str>>,
    gloss: Box<str>,
    antonyms: Vec<Box<str>>,
    similar: Vec<u32>,
    register: u8,
    nuance: Option<Box<str>>,
}

#[derive(Debug)]
pub struct ThesaurusIndex {
    synsets: Vec<Synset>,
    index: HashMap<Box<str>, Vec<u32>>,
}

fn encode_pos(pos: &str) -> u8 {
    match pos {
        "n" => 0,
        "v" => 1,
        "a" | "s" => 2,
        "r" => 3,
        _ => 4,
    }
}

fn decode_pos(code: u8) -> &'static str {
    match code {
        0 => "n",
        1 => "v",
        2 => "a",
        3 => "r",
        _ => "x",
    }
}

fn encode_register(raw: Option<&str>) -> Result<u8> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(0),
        Some("baku") => Ok(1),
        Some("sastra") => Ok(2),
        Some("percakapan") => Ok(3),
        Some(_) => Err(Error::Invalid("unknown thesaurus register".into())),
    }
}

fn decode_register(code: u8) -> Option<String> {
    match code {
        1 => Some("baku".to_string()),
        2 => Some("sastra".to_string()),
        3 => Some("percakapan".to_string()),
        _ => None,
    }
}

pub fn extract_json_from_zip(zip_bytes: &[u8]) -> Result<Vec<u8>> {
    let mut archive = ZipArchive::new(Cursor::new(zip_bytes))
        .map_err(|_| Error::Invalid("invalid thesaurus pack archive".into()))?;
    let entry = archive
        .by_name(PACK_ENTRY_NAME)
        .map_err(|_| Error::Invalid("thesaurus pack is missing thesaurus.json".into()))?;
    if entry.size() > MAX_JSON_BYTES {
        return Err(Error::Invalid("thesaurus pack exceeds size limit".into()));
    }
    let mut out = Vec::with_capacity(entry.size().min(MAX_JSON_BYTES) as usize);
    entry
        .take(MAX_JSON_BYTES + 1)
        .read_to_end(&mut out)
        .map_err(|_| Error::Invalid("could not read thesaurus data".into()))?;
    if out.len() as u64 > MAX_JSON_BYTES {
        return Err(Error::Invalid("thesaurus pack exceeds size limit".into()));
    }
    Ok(out)
}

impl ThesaurusIndex {
    pub fn from_zip_bytes(zip_bytes: &[u8]) -> Result<Self> {
        let json_bytes = extract_json_from_zip(zip_bytes)?;
        Self::from_json_bytes(&json_bytes)
    }

    pub fn from_json_bytes(json_bytes: &[u8]) -> Result<Self> {
        let raw: RawPack = serde_json::from_slice(json_bytes)
            .map_err(|_| Error::Invalid("thesaurus pack JSON could not be parsed".into()))?;
        if (raw.v != 1 && raw.v != 2) || raw.s.is_empty() || raw.i.is_empty() {
            return Err(Error::Invalid(
                "unsupported or empty thesaurus pack format".into(),
            ));
        }
        let synset_count = raw.s.len();
        let mut synsets = Vec::with_capacity(synset_count);
        for item in raw.s {
            let register = encode_register(item.5.as_deref())?;
            let nuance = item
                .6
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .map(String::into_boxed_str);
            synsets.push(Synset {
                pos: encode_pos(&item.0),
                members: item.1.into_iter().map(String::into_boxed_str).collect(),
                gloss: item.2.into_boxed_str(),
                antonyms: item.3.into_iter().map(String::into_boxed_str).collect(),
                similar: item
                    .4
                    .into_iter()
                    .filter(|&idx| (idx as usize) < synset_count)
                    .collect(),
                register,
                nuance,
            });
        }
        let mut index = HashMap::with_capacity(raw.i.len());
        for (lemma, ids) in raw.i {
            let valid: Vec<u32> = ids
                .into_iter()
                .filter(|&idx| (idx as usize) < synset_count)
                .collect();
            if !valid.is_empty() {
                index.insert(lemma.to_lowercase().into_boxed_str(), valid);
            }
        }
        if index.is_empty() {
            return Err(Error::Invalid("thesaurus pack has no indexed words".into()));
        }
        Ok(Self { synsets, index })
    }

    pub fn synset_count(&self) -> usize {
        self.synsets.len()
    }

    pub fn lemma_count(&self) -> usize {
        self.index.len()
    }

    pub fn lookup(&self, query: &str) -> ThesaurusResult {
        self.lookup_with_lang(query, "en")
    }

    pub fn lookup_with_lang(&self, query: &str, lang: &str) -> ThesaurusResult {
        let trimmed = query.trim();
        let lang_opt = Some(lang.to_string());
        if trimmed.is_empty() || trimmed.chars().count() > MAX_QUERY_CHARS {
            return ThesaurusResult {
                query: trimmed.chars().take(MAX_QUERY_CHARS).collect(),
                lemma: None,
                installed: true,
                lang: lang_opt,
                senses: Vec::new(),
            };
        }
        let lowered = trimmed.to_lowercase();
        let resolved = self.resolve_lemma(&lowered, lang);
        let Some((lemma, ids)) = resolved else {
            return ThesaurusResult {
                query: trimmed.to_string(),
                lemma: None,
                installed: true,
                lang: lang_opt,
                senses: Vec::new(),
            };
        };

        let mut scored: Vec<(u8, usize, ThesaurusSense)> = Vec::with_capacity(ids.len());
        let mut seen_gloss = HashSet::new();
        let mut seen_empty_key: HashSet<(u8, Vec<String>)> = HashSet::new();
        for (order, &id) in ids.iter().enumerate() {
            let Some(syn) = self.synsets.get(id as usize) else {
                continue;
            };
            if !syn.gloss.is_empty() {
                let gloss_key = (syn.pos, syn.register, syn.gloss.as_ref());
                if !seen_gloss.insert(gloss_key) {
                    continue;
                }
            }
            let mut synonyms = Vec::new();
            let mut seen_words = HashSet::new();
            seen_words.insert(lemma.clone());
            for member in &syn.members {
                let lc = member.to_lowercase();
                if seen_words.insert(lc) {
                    synonyms.push(member.to_string());
                }
            }
            if syn.gloss.is_empty() {
                if synonyms.is_empty() && syn.antonyms.is_empty() && syn.similar.is_empty() {
                    continue;
                }
                let mut key_words: Vec<String> =
                    synonyms.iter().map(|s| s.to_lowercase()).collect();
                key_words.sort();
                if !seen_empty_key.insert((syn.pos, key_words)) {
                    continue;
                }
            }
            let mut antonyms = Vec::new();
            let mut seen_ants = HashSet::new();
            for ant in &syn.antonyms {
                let lc = ant.to_lowercase();
                if lc != lemma && seen_ants.insert(lc) {
                    antonyms.push(ant.to_string());
                }
            }
            let mut related = Vec::new();
            for &sim_id in &syn.similar {
                if let Some(sim) = self.synsets.get(sim_id as usize) {
                    for member in &sim.members {
                        let lc = member.to_lowercase();
                        if seen_words.insert(lc) {
                            related.push(member.to_string());
                            if related.len() >= MAX_RELATED_PER_SENSE {
                                break;
                            }
                        }
                    }
                }
                if related.len() >= MAX_RELATED_PER_SENSE {
                    break;
                }
            }
            let curated = syn.register != 0 || syn.nuance.is_some();
            let rank = if curated && !synonyms.is_empty() {
                0
            } else if !synonyms.is_empty() {
                1
            } else if !related.is_empty() || !antonyms.is_empty() {
                2
            } else {
                3
            };
            scored.push((
                rank,
                order,
                ThesaurusSense {
                    pos: decode_pos(syn.pos).to_string(),
                    gloss: syn.gloss.to_string(),
                    synonyms,
                    antonyms,
                    related,
                    register: decode_register(syn.register),
                    nuance: syn.nuance.as_deref().map(str::to_string),
                },
            ));
        }

        scored.sort_by_key(|(rank, order, _)| (*rank, *order));
        let senses = scored
            .into_iter()
            .take(MAX_SENSES_RETURNED)
            .map(|(_, _, sense)| sense)
            .collect();

        ThesaurusResult {
            query: trimmed.to_string(),
            lemma: Some(lemma),
            installed: true,
            lang: lang_opt,
            senses,
        }
    }

    fn resolve_lemma<'a>(&'a self, lowered: &str, lang: &str) -> Option<(String, &'a [u32])> {
        if let Some(ids) = self.index.get(lowered) {
            return Some((lowered.to_string(), ids));
        }
        let candidates = if lang == "id" {
            id_lemma_candidates(lowered)
        } else {
            lemma_candidates(lowered)
        };
        for candidate in candidates {
            if let Some(ids) = self.index.get(candidate.as_str()) {
                return Some((candidate, ids));
            }
        }
        None
    }
}

fn id_lemma_candidates(word: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut push = |s: String| {
        if s.chars().count() >= 3 && s != word && !out.contains(&s) {
            out.push(s);
        }
    };

    let mut bases = vec![word.to_string()];
    let mut cur = word;
    for suf in ["lah", "kah", "pun", "tah"] {
        if let Some(stem) = cur.strip_suffix(suf)
            && stem.chars().count() >= 3
        {
            push(stem.to_string());
            bases.push(stem.to_string());
            cur = stem;
            break;
        }
    }
    for suf in ["nya", "ku", "mu"] {
        if let Some(stem) = cur.strip_suffix(suf)
            && stem.chars().count() >= 3
        {
            push(stem.to_string());
            bases.push(stem.to_string());
            break;
        }
    }

    let snapshot = bases.clone();
    for b in &snapshot {
        if let Some((left, right)) = b.split_once('-')
            && !left.is_empty()
            && !right.is_empty()
        {
            if left == right {
                push(left.to_string());
                bases.push(left.to_string());
            } else if left.ends_with(right) && right.chars().count() >= 3 {
                push(left.to_string());
                push(right.to_string());
                bases.push(left.to_string());
                bases.push(right.to_string());
            }
        }
    }

    let mut expanded = bases.clone();
    for b in &bases {
        for suf in ["kan", "an", "i"] {
            if let Some(stem) = b.strip_suffix(suf)
                && stem.chars().count() >= 3
            {
                push(stem.to_string());
                expanded.push(stem.to_string());
            }
        }
    }

    for b in &expanded {
        if let Some(rest) = b.strip_prefix("meny")
            && rest.chars().count() >= 2
        {
            push(format!("s{rest}"));
        }
        if let Some(rest) = b.strip_prefix("meng")
            && rest.chars().count() >= 2
        {
            push(rest.to_string());
            push(format!("k{rest}"));
        }
        if let Some(rest) = b.strip_prefix("mem")
            && rest.chars().count() >= 2
        {
            push(rest.to_string());
            push(format!("p{rest}"));
        }
        if let Some(rest) = b.strip_prefix("men")
            && rest.chars().count() >= 2
        {
            push(rest.to_string());
            push(format!("t{rest}"));
        }
        if let Some(rest) = b.strip_prefix("me")
            && rest.chars().count() >= 3
        {
            push(rest.to_string());
        }
        if let Some(rest) = b.strip_prefix("peny")
            && rest.chars().count() >= 2
        {
            push(format!("s{rest}"));
        }
        if let Some(rest) = b.strip_prefix("peng")
            && rest.chars().count() >= 2
        {
            push(rest.to_string());
            push(format!("k{rest}"));
        }
        if let Some(rest) = b.strip_prefix("pem")
            && rest.chars().count() >= 2
        {
            push(rest.to_string());
            push(format!("p{rest}"));
        }
        if let Some(rest) = b.strip_prefix("pen")
            && rest.chars().count() >= 2
        {
            push(rest.to_string());
            push(format!("t{rest}"));
        }
        for pre in [
            "memper", "diper", "ber", "ter", "per", "di", "ke", "pe", "se",
        ] {
            if let Some(rest) = b.strip_prefix(pre)
                && rest.chars().count() >= 3
            {
                push(rest.to_string());
            }
        }
    }

    out
}

fn lemma_candidates(word: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut push = |s: String| {
        if !s.is_empty() && s != word && !out.contains(&s) {
            out.push(s);
        }
    };

    if let Some(base) = irregular_base(word) {
        push(base.to_string());
    }

    if let Some(stem) = word.strip_suffix("ies")
        && stem.len() >= 2
    {
        push(format!("{stem}y"));
    }
    if let Some(stem) = word.strip_suffix("ves")
        && stem.len() >= 2
    {
        push(format!("{stem}f"));
        push(format!("{stem}fe"));
    }
    if let Some(stem) = word.strip_suffix("es")
        && stem.len() >= 2
    {
        push(stem.to_string());
    }
    if let Some(stem) = word.strip_suffix('s')
        && !word.ends_with("ss")
        && stem.len() >= 2
    {
        push(stem.to_string());
    }
    if let Some(stem) = word.strip_suffix("ing")
        && stem.len() >= 2
    {
        push(stem.to_string());
        push(format!("{stem}e"));
        if let Some(undoubled) = strip_doubled_consonant(stem) {
            push(undoubled.to_string());
        }
    }
    if let Some(stem) = word.strip_suffix("ied")
        && stem.len() >= 2
    {
        push(format!("{stem}y"));
    }
    if let Some(stem) = word.strip_suffix("ed")
        && stem.len() >= 2
    {
        push(stem.to_string());
        push(format!("{stem}e"));
        if let Some(undoubled) = strip_doubled_consonant(stem) {
            push(undoubled.to_string());
        }
    }
    if let Some(stem) = word.strip_suffix("iest")
        && stem.len() >= 2
    {
        push(format!("{stem}y"));
    }
    if let Some(stem) = word.strip_suffix("est")
        && stem.len() >= 2
    {
        push(stem.to_string());
        push(format!("{stem}e"));
        if let Some(undoubled) = strip_doubled_consonant(stem) {
            push(undoubled.to_string());
        }
    }
    if let Some(stem) = word.strip_suffix("ier")
        && stem.len() >= 2
    {
        push(format!("{stem}y"));
    }
    if let Some(stem) = word.strip_suffix("er")
        && stem.len() >= 2
    {
        push(stem.to_string());
        push(format!("{stem}e"));
        if let Some(undoubled) = strip_doubled_consonant(stem) {
            push(undoubled.to_string());
        }
    }
    if let Some(stem) = word.strip_suffix("ily")
        && stem.len() >= 2
    {
        push(format!("{stem}y"));
    }
    if let Some(stem) = word.strip_suffix("ly")
        && stem.len() >= 3
    {
        push(stem.to_string());
        push(format!("{stem}e"));
    }
    if let Some(stem) = word.strip_suffix("n't")
        && stem.len() >= 2
    {
        push(stem.to_string());
    }
    if let Some(stem) = word.strip_suffix("'s").or_else(|| word.strip_suffix("’s"))
        && stem.len() >= 2
    {
        push(stem.to_string());
    }
    out
}

fn strip_doubled_consonant(stem: &str) -> Option<&str> {
    let bytes = stem.as_bytes();
    if bytes.len() >= 3 && bytes[bytes.len() - 1] == bytes[bytes.len() - 2] {
        let ch = bytes[bytes.len() - 1];
        if ch.is_ascii_alphabetic() && !matches!(ch, b'a' | b'e' | b'i' | b'o' | b'u') {
            return Some(&stem[..stem.len() - 1]);
        }
    }
    None
}

fn irregular_base(word: &str) -> Option<&'static str> {
    match word {
        "ate" | "eaten" => Some("eat"),
        "became" => Some("become"),
        "began" | "begun" => Some("begin"),
        "bent" => Some("bend"),
        "best" | "better" => Some("good"),
        "bit" | "bitten" => Some("bite"),
        "bled" => Some("bleed"),
        "blew" | "blown" => Some("blow"),
        "bound" => Some("bind"),
        "bought" => Some("buy"),
        "bred" => Some("breed"),
        "broke" | "broken" => Some("break"),
        "brought" => Some("bring"),
        "built" => Some("build"),
        "came" => Some("come"),
        "caught" => Some("catch"),
        "children" => Some("child"),
        "chose" | "chosen" => Some("choose"),
        "clung" => Some("cling"),
        "crept" => Some("creep"),
        "dealt" => Some("deal"),
        "did" | "done" => Some("do"),
        "drank" | "drunk" => Some("drink"),
        "drew" | "drawn" => Some("draw"),
        "drove" | "driven" => Some("drive"),
        "dug" => Some("dig"),
        "elder" | "eldest" => Some("old"),
        "farther" | "further" => Some("far"),
        "fed" => Some("feed"),
        "feet" => Some("foot"),
        "fell" | "fallen" => Some("fall"),
        "felt" => Some("feel"),
        "fled" => Some("flee"),
        "flew" | "flown" => Some("fly"),
        "flung" => Some("fling"),
        "forgave" | "forgiven" => Some("forgive"),
        "forgot" | "forgotten" => Some("forget"),
        "fought" => Some("fight"),
        "found" => Some("find"),
        "froze" | "frozen" => Some("freeze"),
        "gave" | "given" => Some("give"),
        "geese" => Some("goose"),
        "got" | "gotten" => Some("get"),
        "grew" | "grown" => Some("grow"),
        "ground" => Some("grind"),
        "had" => Some("have"),
        "heard" => Some("hear"),
        "held" => Some("hold"),
        "hid" | "hidden" => Some("hide"),
        "hung" => Some("hang"),
        "kept" => Some("keep"),
        "knew" | "known" => Some("know"),
        "laid" => Some("lay"),
        "lain" => Some("lie"),
        "leapt" => Some("leap"),
        "led" => Some("lead"),
        "least" | "less" => Some("little"),
        "left" => Some("leave"),
        "lent" => Some("lend"),
        "lit" => Some("light"),
        "lost" => Some("lose"),
        "made" => Some("make"),
        "meant" => Some("mean"),
        "men" => Some("man"),
        "met" => Some("meet"),
        "mice" => Some("mouse"),
        "more" | "most" => Some("much"),
        "paid" => Some("pay"),
        "people" => Some("person"),
        "ran" => Some("run"),
        "rang" | "rung" => Some("ring"),
        "rode" | "ridden" => Some("ride"),
        "rose" | "risen" => Some("rise"),
        "said" => Some("say"),
        "sang" | "sung" => Some("sing"),
        "sank" | "sunk" => Some("sink"),
        "sat" => Some("sit"),
        "saw" | "seen" => Some("see"),
        "sent" => Some("send"),
        "shook" | "shaken" => Some("shake"),
        "shone" => Some("shine"),
        "shot" => Some("shoot"),
        "shrank" | "shrunk" => Some("shrink"),
        "slept" => Some("sleep"),
        "slid" => Some("slide"),
        "sold" => Some("sell"),
        "sought" => Some("seek"),
        "spent" => Some("spend"),
        "spoke" | "spoken" => Some("speak"),
        "sprang" | "sprung" => Some("spring"),
        "spun" => Some("spin"),
        "stank" | "stunk" => Some("stink"),
        "stole" | "stolen" => Some("steal"),
        "stood" => Some("stand"),
        "strode" => Some("stride"),
        "struck" => Some("strike"),
        "stuck" => Some("stick"),
        "stung" => Some("sting"),
        "swam" | "swum" => Some("swim"),
        "swept" => Some("sweep"),
        "swung" => Some("swing"),
        "taught" => Some("teach"),
        "teeth" => Some("tooth"),
        "thought" => Some("think"),
        "threw" | "thrown" => Some("throw"),
        "told" => Some("tell"),
        "took" | "taken" => Some("take"),
        "tore" | "torn" => Some("tear"),
        "understood" => Some("understand"),
        "went" | "gone" => Some("go"),
        "wept" => Some("weep"),
        "woke" | "woken" => Some("wake"),
        "women" => Some("woman"),
        "won" => Some("win"),
        "wore" | "worn" => Some("wear"),
        "worse" | "worst" => Some("bad"),
        "wound" => Some("wind"),
        "wove" | "woven" => Some("weave"),
        "wrote" | "written" => Some("write"),
        "wrung" => Some("wring"),
        _ => None,
    }
}

#[cfg(test)]
pub(crate) fn build_fixture_zip(json: &str) -> Vec<u8> {
    use std::io::Write;
    let mut buf = Vec::new();
    {
        let mut writer = zip::ZipWriter::new(Cursor::new(&mut buf));
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        writer.start_file(PACK_ENTRY_NAME, opts).unwrap();
        writer.write_all(json.as_bytes()).unwrap();
        writer.finish().unwrap();
    }
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_JSON: &str = r#"{
        "v": 1,
        "s": [
            ["a", ["quiet"], "characterized by an absence of noise", ["loud"], [1]],
            ["s", ["hushed", "muted", "subdued", "still", "quiet"], "in a softened tone"],
            ["n", ["petrichor"], "the earthy scent produced when rain falls on dry soil"],
            ["v", ["walk", "stroll", "stride"], "use one's feet to advance"],
            ["v", ["stop", "halt", "cease"], "come to a halt"],
            ["v", ["run", "sprint", "dash"], "move fast by using one's feet"]
        ],
        "i": {
            "quiet": [0, 1],
            "hushed": [1],
            "petrichor": [2],
            "walk": [3],
            "stop": [4],
            "run": [5]
        }
    }"#;

    #[test]
    fn loads_zip_and_sorts_synonym_rich_senses_first() {
        let zip = build_fixture_zip(SAMPLE_JSON);
        let idx = ThesaurusIndex::from_zip_bytes(&zip).unwrap();
        assert_eq!(idx.synset_count(), 6);
        assert_eq!(idx.lemma_count(), 6);

        let res = idx.lookup("Quiet");
        assert!(res.installed);
        assert_eq!(res.query, "Quiet");
        assert_eq!(res.lemma.as_deref(), Some("quiet"));
        assert_eq!(res.senses.len(), 2);
        assert_eq!(res.senses[0].pos, "a");
        assert!(res.senses[0].synonyms.contains(&"hushed".to_string()));
        assert_eq!(res.senses[1].antonyms, vec!["loud".to_string()]);
        assert!(res.senses[1].related.contains(&"hushed".to_string()));
    }

    #[test]
    fn dictionary_only_word_still_returns_definition() {
        let idx = ThesaurusIndex::from_json_bytes(SAMPLE_JSON.as_bytes()).unwrap();
        let res = idx.lookup("petrichor");
        assert_eq!(res.senses.len(), 1);
        assert!(res.senses[0].synonyms.is_empty());
        assert!(res.senses[0].gloss.contains("earthy scent"));
    }

    #[test]
    fn lemmatizes_inflections_and_irregulars() {
        let idx = ThesaurusIndex::from_json_bytes(SAMPLE_JSON.as_bytes()).unwrap();
        assert_eq!(idx.lookup("walking").lemma.as_deref(), Some("walk"));
        assert_eq!(idx.lookup("stopped").lemma.as_deref(), Some("stop"));
        assert_eq!(idx.lookup("quietly").lemma.as_deref(), Some("quiet"));
        assert_eq!(idx.lookup("ran").lemma.as_deref(), Some("run"));
        assert!(idx.lookup("nonexistentword").senses.is_empty());
    }

    #[test]
    fn rejects_invalid_archives() {
        assert!(ThesaurusIndex::from_zip_bytes(b"not a zip").is_err());
        assert!(ThesaurusIndex::from_json_bytes(br#"{"v":2,"s":[],"i":{}}"#).is_err());
        assert!(
            ThesaurusIndex::from_json_bytes(br#"{"v":3,"s":[["n",["a"],"b"]],"i":{"a":[0]}}"#)
                .is_err()
        );
        assert!(
            ThesaurusIndex::from_json_bytes(
                br#"{"v":2,"s":[["n",["a"],"b",[],[],"invalid_reg","note"]],"i":{"a":[0]}}"#
            )
            .is_err()
        );
    }

    #[test]
    fn indonesian_v2_parses_register_nuance_and_stems_affixes() {
        let json = r#"{
            "v": 2,
            "s": [
                ["v", ["menatap", "memandang", "mengamati"], "melihat dengan penuh perhatian", ["melengos"], [], "baku", "lekat dan sadar"],
                ["v", ["sunyi", "hening", "senyap"], "tidak ada bunyi", ["ramai"], [], "sastra", "sunyi yang dalam"],
                ["v", ["sapu", "bersih"], "membersihkan dengan sapu"],
                ["v", ["tulis", "catat"], ""],
                ["v", ["tulis", "karang"], ""]
            ],
            "i": {
                "menatap": [0],
                "sunyi": [1],
                "sapu": [2],
                "tulis": [3, 4]
            }
        }"#;
        let idx = ThesaurusIndex::from_json_bytes(json.as_bytes()).unwrap();
        let exact = idx.lookup_with_lang("Menatap", "id");
        assert_eq!(exact.lang.as_deref(), Some("id"));
        assert_eq!(exact.lemma.as_deref(), Some("menatap"));
        assert_eq!(exact.senses[0].register.as_deref(), Some("baku"));
        assert_eq!(exact.senses[0].nuance.as_deref(), Some("lekat dan sadar"));

        assert_eq!(
            idx.lookup_with_lang("menatapnya", "id").lemma.as_deref(),
            Some("menatap")
        );
        assert_eq!(
            idx.lookup_with_lang("kesunyian", "id").lemma.as_deref(),
            Some("sunyi")
        );
        assert_eq!(
            idx.lookup_with_lang("menyapu", "id").lemma.as_deref(),
            Some("sapu")
        );
        assert_eq!(
            idx.lookup_with_lang("menuliskannya", "id").lemma.as_deref(),
            Some("tulis")
        );
        let tulis = idx.lookup_with_lang("tulis", "id");
        assert_eq!(tulis.senses.len(), 2);
    }
}
