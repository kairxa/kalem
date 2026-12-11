use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use ts_rs::TS;

use super::{Ink, nullable};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CodexKind {
    Character,
    Place,
    Item,
    Lore,
    Custom,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AliasCase {
    #[default]
    Auto,
    Sensitive,
    Insensitive,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Alias {
    pub text: String,
    pub case: AliasCase,
    pub disabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CodexEntry {
    pub id: String,
    pub kind: CodexKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub custom_kind: Option<String>,
    pub title: String,
    pub aliases: Vec<Alias>,
    pub summary: Option<String>,
    pub tint: Option<Ink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub portrait: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub portrait_focus: Option<[f32; 2]>,
    pub meta: BTreeMap<String, JsonValue>,
    pub path: String,
    pub link: bool,
    pub family: Vec<FamilyLink>,
    pub name: Option<EntryName>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, TS)]
#[ts(export)]
pub struct CodexPatch {
    #[serde(default)]
    #[ts(optional)]
    pub kind: Option<CodexKind>,
    #[serde(default)]
    #[ts(optional)]
    pub custom_kind: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub aliases: Option<Vec<Alias>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub summary: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub tint: Option<Option<Ink>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub portrait: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub portrait_focus: Option<Option<[f32; 2]>>,
    #[serde(default)]
    #[ts(optional)]
    pub link: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CodexCreated {
    pub id: String,
    pub entries: Vec<CodexEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CodexPattern {
    pub entry_id: String,
    pub text: String,
    pub case: AliasCase,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Mention {
    pub doc: String,
    pub title: String,
    pub path: String,
    pub count: u32,
    pub first_start: u32,
    pub first_end: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MentionsUpdated {
    pub entries: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TemplateFor {
    Scene,
    Character,
    Place,
    Item,
    Lore,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TemplateInfo {
    pub id: String,
    pub title: String,
    #[serde(rename = "for")]
    pub for_kind: TemplateFor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub custom_kind: Option<String>,
    pub builtin: bool,
    pub fields: Vec<String>,
    pub headings: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum NameGender {
    M,
    F,
    U,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum GenderFilter {
    #[default]
    Any,
    M,
    F,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Commonness {
    Common,
    #[default]
    Any,
    Rare,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum NameOrder {
    GivenFamily,
    FamilyGiven,
    Single,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum NamePartKind {
    Given,
    Family,
    Single,
    Patronym,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NamePart {
    pub kind: NamePartKind,
    pub text: String,
    pub native: Option<String>,
    pub culture: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GeneratedName {
    pub display: String,
    pub culture: String,
    pub order: NameOrder,
    pub gender: NameGender,
    pub parts: Vec<NamePart>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FixedParts {
    pub given: Option<NamePart>,
    pub family: Option<NamePart>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NameFilter {
    pub cultures: Vec<String>,
    pub gender: GenderFilter,
    pub commonness: Commonness,
    pub count: u32,
    pub mix: bool,
    pub seed: Option<u32>,
    pub fixed: Option<FixedParts>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CultureInfo {
    pub code: String,
    pub name: String,
    pub order: NameOrder,
    pub families: u32,
    pub given: u32,
    pub family: u32,
    pub single: u32,
    pub macrons: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NameSource {
    pub id: String,
    pub title: String,
    pub url: String,
    pub licence: String,
    pub cultures: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NamesInfo {
    pub version: u32,
    pub cultures: Vec<CultureInfo>,
    pub sources: Vec<NameSource>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, TS)]
#[ts(export)]
pub struct BookPatch {
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub logline: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    #[ts(optional)]
    pub synopsis: Option<Option<String>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EntryName {
    pub culture: String,
    pub given: Option<String>,
    pub family: Option<String>,
    pub single: Option<String>,
    pub patronym: Option<String>,
    pub native: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FamilyRelation {
    Father,
    Mother,
    Parent,
    Child,
    Sibling,
    Spouse,
    Grandparent,
    Grandchild,
    Cousin,
    Aunt,
    Uncle,
    Nibling,
}

impl FamilyRelation {
    pub fn inverses(self) -> &'static [FamilyRelation] {
        use FamilyRelation::*;
        match self {
            Father | Mother | Parent => &[Child],
            Child => &[Father, Mother, Parent],
            Sibling => &[Sibling],
            Spouse => &[Spouse],
            Grandparent => &[Grandchild],
            Grandchild => &[Grandparent],
            Cousin => &[Cousin],
            Aunt | Uncle => &[Nibling],
            Nibling => &[Aunt, Uncle],
        }
    }

    pub fn is_symmetric(self) -> bool {
        matches!(
            self,
            FamilyRelation::Sibling | FamilyRelation::Spouse | FamilyRelation::Cousin
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FamilyLink {
    pub relation: FamilyRelation,
    pub of: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FamilyRole {
    Father,
    Mother,
    Sibling,
    Spouse,
    Child,
    Grandparent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FamilySide {
    Paternal,
    Maternal,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum GenerationRule {
    #[default]
    Off,
    First,
    Second,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum NasabStyle {
    #[default]
    Off,
    Plain,
    Bin,
    Ibn,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum LineRule {
    #[default]
    None,
    Clan,
    Patronym,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FamilyRules {
    pub keep_surname: bool,
    pub generation: GenerationRule,
    pub reading: bool,
    pub birth_order: bool,
    pub nasab: NasabStyle,
    pub line: LineRule,
    pub child_culture: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FamilyMember {
    pub role: FamilyRole,
    pub side: Option<FamilySide>,
    pub name: GeneratedName,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FamilyRequest {
    pub person: GeneratedName,
    pub members: Vec<FamilyMember>,
    pub role: FamilyRole,
    pub side: Option<FamilySide>,
    pub culture: String,
    pub gender: GenderFilter,
    pub rules: FamilyRules,
    pub count: u32,
    pub seed: Option<u32>,
    pub fixed: Option<FixedParts>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FamilyNote {
    NoGenerationMatch,
    NoReadingMatch,
    NoBirthOrderName,
    NoFather,
    NoMother,
    NoFamilyName,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FamilySuggestion {
    pub names: Vec<GeneratedName>,
    pub derived: Vec<NamePartKind>,
    pub notes: Vec<FamilyNote>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FamilyPerson {
    pub name: GeneratedName,
    pub entry: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FamilyPlan {
    pub person: FamilyPerson,
    pub members: Vec<FamilyMember>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FamilyCreated {
    pub ids: Vec<String>,
    pub entries: Vec<CodexEntry>,
}
