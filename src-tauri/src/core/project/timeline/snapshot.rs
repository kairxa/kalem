use std::collections::{BTreeSet, HashMap};

use serde_json::Value as JsonValue;

use super::super::Inner;
use super::super::codex::manuscript_docs;
use super::yaml::{Calendars, Cast, MAX_MONTH_YEARS, MAX_YEAR_MARKS, clean_list, list_of, text_of};
use crate::core::calendar::{
    Calendar, DateInput, StoryInstant, canonical, legacy_instant, sort_key,
};
use crate::core::model::CodexKind;
use crate::core::store::NodeData;
use crate::core::timeline::{
    ContinuityIssue, Life, Lifespan, ManuscriptPlace, ParsedWhen, TimelineCounts, TimelineItem,
    TimelineMark, TimelineSnapshot, TimelineSource, UnscheduledScene, check_cast,
};
use crate::core::{Error, Result};

impl Inner {
    fn cast_index(&self) -> Cast {
        let mut by_name = HashMap::new();
        let mut names = HashMap::new();
        for e in self
            .codex
            .entries
            .iter()
            .filter(|e| e.kind == CodexKind::Character)
        {
            names.insert(e.id.clone(), e.title.clone());
            by_name
                .entry(e.title.trim().to_lowercase())
                .or_insert_with(|| e.id.clone());
            for a in e.aliases.iter().filter(|a| !a.disabled) {
                by_name
                    .entry(a.text.trim().to_lowercase())
                    .or_insert_with(|| e.id.clone());
            }
        }
        Cast { by_name, names }
    }

    pub(in crate::core::project) fn timeline_snapshot(&self) -> Result<TimelineSnapshot> {
        let cals = self.calendars();
        let mut warnings = cals.warnings.clone();
        let cal = &cals.primary;
        let sec = cals.secondary.as_ref();
        let cast = self.cast_index();
        let mut items: Vec<TimelineItem> = Vec::new();
        let mut unscheduled = Vec::new();
        let mut chapters: HashMap<String, u32> = HashMap::new();
        let mut in_chapter: HashMap<String, u32> = HashMap::new();
        let mut counts = TimelineCounts::default();

        let make = |id: String,
                    source: TimelineSource,
                    title: String,
                    start: StoryInstant,
                    end: Option<StoryInstant>| {
            TimelineItem {
                id,
                source,
                title,
                when: canonical(&start),
                when_end: end.as_ref().map(canonical),
                parts: cal.parts(start.day),
                end_parts: end.as_ref().and_then(|e| cal.parts(e.day)),
                display: cal.format(&start),
                display_short: cal.format_short(&start),
                display_long: cal.format_long(&start),
                display_end: end.as_ref().map(|e| cal.format(e)),
                year_label: cal.year_label(start.day),
                secondary: sec.map(|s| s.format(&start)),
                secondary_end: sec.and_then(|s| end.as_ref().map(|e| s.format(e))),
                start,
                end,
                derived: false,
                plotlines: Vec::new(),
                pov: None,
                cast: Vec::new(),
                location: None,
                notes: None,
                status: None,
                label: None,
                entry: None,
                codex_field: None,
                is_memory: false,
                manuscript: None,
            }
        };

        for (order, id) in manuscript_docs(&self.store).into_iter().enumerate() {
            let node = &self.store.nodes[id];
            if !matches!(node.data, NodeData::Doc(_)) {
                continue;
            }
            let front = node.front();
            let parent = node.parent.clone().unwrap_or_default();
            let next = chapters.len() as u32 + 1;
            let chapter = *chapters.entry(parent.clone()).or_insert(next);
            let scene = {
                let n = in_chapter.entry(parent).or_insert(0);
                *n += 1;
                *n
            };
            let place = ManuscriptPlace {
                order: order as u32 + 1,
                chapter,
                scene,
            };
            let meta = &front.meta;
            let plotlines = list_of(meta, "plotlines");
            let pov = text_of(meta, "pov");
            let (start, derived) = match text_of(meta, "when") {
                Some(t) => match Self::read_when(cal, &t) {
                    Some(at) => (Some(at), false),
                    None => {
                        warnings.push(format!("{}: `when` could not be read", node.path));
                        (None, false)
                    }
                },
                None => (
                    legacy_instant(
                        text_of(meta, "story_sort").as_deref(),
                        text_of(meta, "story_date").as_deref(),
                    ),
                    true,
                ),
            };
            let Some(start) = start else {
                counts.unscheduled += 1;
                unscheduled.push(UnscheduledScene {
                    id: id.to_string(),
                    title: node.title(),
                    status: front.status.clone(),
                    plotlines,
                    pov,
                    synopsis: front.synopsis.clone(),
                    manuscript: Some(place),
                });
                continue;
            };
            let end = text_of(meta, "when_end")
                .and_then(|t| Self::read_when(cal, &t))
                .filter(|e| e.order() >= start.order());
            counts.scenes += 1;
            let mut item = make(
                id.to_string(),
                TimelineSource::Scene,
                node.title(),
                start,
                end,
            );
            item.derived = derived;
            item.plotlines = plotlines;
            let mut people: Vec<String> = pov.iter().cloned().collect();
            people.extend(list_of(meta, "participants"));
            item.cast = cast.resolve_all(&people);
            item.pov = pov;
            item.location = text_of(meta, "location");
            item.notes = front.synopsis.clone();
            item.status = front.status.clone();
            item.label = front.label.clone();
            item.is_memory = matches!(meta.get("is_memory"), Some(JsonValue::Bool(true)));
            item.manuscript = Some(place);
            items.push(item);
        }

        match self.read_timeline_file()? {
            Ok(file) => {
                for ev in file.events {
                    let Some(mut start) = Self::read_when(cal, &ev.when) else {
                        warnings.push(format!(
                            "timeline.yaml: `{}` has no readable date",
                            ev.title
                        ));
                        continue;
                    };
                    start.circa |= ev.circa;
                    let end = ev
                        .when_end
                        .as_deref()
                        .and_then(|t| Self::read_when(cal, t))
                        .filter(|e| e.order() >= start.order());
                    counts.events += 1;
                    let mut item = make(
                        ev.id.clone(),
                        TimelineSource::Event,
                        ev.title.clone(),
                        start,
                        end,
                    );
                    item.plotlines = clean_list(&ev.plotlines);
                    item.cast = cast.resolve_all(&ev.participants);
                    item.location = ev.location.clone();
                    item.notes = ev.notes.clone();
                    item.is_memory = ev.is_memory;
                    items.push(item);
                }
            }
            Err(e) => warnings.push(format!("timeline.yaml could not be read ({e})")),
        }

        let mut lives = Vec::new();
        for e in &self.codex.entries {
            let read = |k: &str| text_of(&e.meta, k).and_then(|t| Self::read_when(cal, &t));
            let born = read("born");
            let died = read("died");
            let date = read("date");
            let date_end =
                read("date_end").filter(|d| date.is_some_and(|s| d.order() >= s.order()));
            if e.kind == CodexKind::Character && (born.is_some() || died.is_some()) {
                lives.push(Lifespan {
                    entry: e.id.clone(),
                    name: e.title.clone(),
                    tint: e.tint,
                    born,
                    died,
                    born_when: born.as_ref().map(canonical),
                    died_when: died.as_ref().map(canonical),
                    born_display: born.as_ref().map(|b| cal.format(b)),
                    died_display: died.as_ref().map(|d| cal.format(d)),
                    born_year: born.as_ref().map(|b| cal.year_label(b.day)),
                    died_year: died.as_ref().map(|d| cal.year_label(d.day)),
                });
            }
            for (field, at, end) in [
                ("born", born, None),
                ("died", died, None),
                ("date", date, date_end),
            ] {
                let Some(at) = at else { continue };
                counts.codex += 1;
                let mut item = make(
                    format!("{}:{field}", e.id),
                    TimelineSource::Codex,
                    e.title.clone(),
                    at,
                    end,
                );
                item.entry = Some(e.id.clone());
                item.codex_field = Some(field.to_string());
                item.label = Some(crate::core::codex::entry_kind_label(e).to_string());
                items.push(item);
            }
        }

        let mut issues = Vec::new();
        let life_of: HashMap<&str, &Lifespan> =
            lives.iter().map(|l| (l.entry.as_str(), l)).collect();
        for item in items
            .iter_mut()
            .filter(|i| i.source != TimelineSource::Codex)
        {
            for c in item.cast.iter_mut() {
                let Some(l) = c.entry.as_deref().and_then(|e| life_of.get(e)) else {
                    continue;
                };
                let life = Life {
                    entry: &l.entry,
                    name: &l.name,
                    born: l.born,
                    died: l.died,
                };
                let (age, issue) =
                    check_cast(cal, &item.start, item.end.as_ref(), item.is_memory, &life);
                c.age = age;
                if let Some((kind, days)) = issue {
                    c.issue = Some(kind);
                    issues.push(ContinuityIssue {
                        item: item.id.clone(),
                        entry: l.entry.clone(),
                        name: l.name.clone(),
                        kind,
                        days,
                    });
                }
            }
        }

        items.sort_by(|a, b| {
            a.start
                .order()
                .cmp(&b.start.order())
                .then_with(|| a.id.cmp(&b.id))
        });
        let mut lo = i64::MAX;
        let mut hi = i64::MIN;
        for i in &items {
            lo = lo.min(i.start.day);
            hi = hi.max(i.end.map_or(i.start.day, |e| e.day));
        }
        for l in &lives {
            for d in [l.born, l.died].into_iter().flatten() {
                lo = lo.min(d.day);
                hi = hi.max(d.day);
            }
        }
        let marks = |c: &Calendar| -> Vec<TimelineMark> {
            if lo > hi {
                return Vec::new();
            }
            c.year_marks(lo, hi, MAX_YEAR_MARKS)
                .into_iter()
                .map(|m| TimelineMark {
                    day: m.day,
                    label: m.label,
                })
                .collect()
        };
        let years = marks(cal);
        let second_years = sec.map(marks).unwrap_or_default();
        let mut month_years: BTreeSet<i64> = BTreeSet::new();
        for i in items
            .iter()
            .filter(|i| i.start.precision >= crate::core::calendar::DatePrecision::Month)
        {
            if let Some(d) = cal.year_start(cal.fields(i.start.day).year) {
                month_years.insert(d);
            }
            if month_years.len() >= MAX_MONTH_YEARS {
                break;
            }
        }
        let months = month_years
            .into_iter()
            .flat_map(|d| cal.month_marks(d))
            .map(|m| TimelineMark {
                day: m.day,
                label: m.label,
            })
            .collect();

        Ok(TimelineSnapshot {
            calendar: cals.primary_config,
            secondary: cals.secondary_config,
            hours_per_day: cal.hours_per_day(),
            avg_year_days: cal.avg_year_days(),
            items,
            unscheduled,
            lives,
            issues,
            counts,
            years,
            second_years,
            months,
            month_names: cal.month_labels(),
            era_names: cal.era_labels(),
            warnings,
        })
    }

    pub(in crate::core::project) fn timeline_parse(&self, text: &str) -> Result<ParsedWhen> {
        let cals = self.calendars();
        let start = self.parse_when(&cals.primary, text)?;
        Ok(Self::parsed(&cals, start))
    }

    pub(in crate::core::project) fn timeline_compose(
        &self,
        input: &DateInput,
    ) -> Result<ParsedWhen> {
        let cals = self.calendars();
        let start = cals
            .primary
            .compose(input)
            .map_err(|e| Error::Invalid(format!("date: {e}")))?;
        Ok(Self::parsed(&cals, start))
    }

    fn parsed(cals: &Calendars, start: StoryInstant) -> ParsedWhen {
        ParsedWhen {
            when: canonical(&start),
            display: cals.primary.format(&start),
            display_long: cals.primary.format_long(&start),
            secondary: cals.secondary.as_ref().map(|s| s.format(&start)),
            sort_key: sort_key(&start),
            start,
        }
    }
}
