//! Search, engine and tag filter of the hub catalog. Pure functions on the already loaded index,
//! so the page stays free of filter logic and the rules are unit-tested.

use dioxus::prelude::{GlobalSignal, Signal};
use macworp_core::{hub::HubIndexEntry, workflow_configuration::engine::Engine};

/// Filter state the hub page keeps for the whole session, so coming back to the page shows the
/// catalog the user last narrowed down. Reset by reloading the app.
pub static HUB_FILTER: GlobalSignal<HubFilter> = Signal::global(HubFilter::default);

/// What the user typed and which engines and tags they switched on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HubFilter {
    /// Text searched for in title, summary and tags, case-insensitive; blank matches everything
    pub query: String,
    /// Engines to show; none selected means all engines
    pub engines: Vec<Engine>,
    /// Tags an entry must all carry; none selected means all entries
    pub tags: Vec<String>,
}

impl HubFilter {
    /// Whether any narrowing is set (a non-blank query, a selected engine or tag).
    pub fn is_active(&self) -> bool {
        !self.query.trim().is_empty() || !self.engines.is_empty() || !self.tags.is_empty()
    }

    /// Switches `engine` on when it is off and off when it is on.
    ///
    /// # Arguments
    /// * `engine` - the engine whose chip was clicked
    pub fn toggle_engine(&mut self, engine: &Engine) {
        match self.engines.iter().position(|selected| selected == engine) {
            Some(index) => {
                self.engines.remove(index);
            }
            None => self.engines.push(engine.clone()),
        }
    }

    /// Whether `engine` is switched on in this filter.
    ///
    /// # Arguments
    /// * `engine` - the engine to look up
    pub fn has_engine(&self, engine: &Engine) -> bool {
        self.engines.contains(engine)
    }

    /// Switches `tag` on when it is off and off when it is on.
    ///
    /// # Arguments
    /// * `tag` - the tag whose chip was clicked
    pub fn toggle_tag(&mut self, tag: &str) {
        match self.tags.iter().position(|selected| selected == tag) {
            Some(index) => {
                self.tags.remove(index);
            }
            None => self.tags.push(tag.to_string()),
        }
    }

    /// Whether `tag` is switched on in this filter.
    ///
    /// # Arguments
    /// * `tag` - the tag to look up
    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags.iter().any(|selected| selected == tag)
    }

    /// Removes the query and every selected engine and tag.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Whether `entry` passes the filter: its engine is selected (or none is), it carries every
    /// selected tag and the query occurs in its title, summary or one of its tags, ignoring
    /// case.
    ///
    /// # Arguments
    /// * `entry` - a line of the hub index
    pub fn matches(&self, entry: &HubIndexEntry) -> bool {
        if !self.engines.is_empty() && !self.engines.contains(&entry.engine) {
            return false;
        }
        if !self.tags.iter().all(|tag| entry.tags.contains(tag)) {
            return false;
        }
        let query = self.query.trim().to_lowercase();
        query.is_empty()
            || entry.title.to_lowercase().contains(&query)
            || entry.summary.to_lowercase().contains(&query)
            || entry.tags.iter().any(|tag| tag.contains(&query))
    }
}

/// The entries that pass `filter`, in list order.
///
/// # Arguments
/// * `entries` - the loaded catalog
/// * `filter` - query, engines and tags
pub fn filter_entries<'a>(
    entries: &'a [HubIndexEntry],
    filter: &HubFilter,
) -> Vec<&'a HubIndexEntry> {
    entries
        .iter()
        .filter(|entry| filter.matches(entry))
        .collect()
}

/// The engines that occur in `entries`, in declaration order, for the filter chips.
///
/// # Arguments
/// * `entries` - the loaded catalog
pub fn engines_present(entries: &[HubIndexEntry]) -> Vec<Engine> {
    Engine::all()
        .into_iter()
        .filter(|engine| entries.iter().any(|entry| entry.engine == *engine))
        .collect()
}

/// The tags that occur in `entries`, sorted and without duplicates, for the filter chips.
///
/// # Arguments
/// * `entries` - the loaded catalog
pub fn tags_present(entries: &[HubIndexEntry]) -> Vec<String> {
    let mut tags: Vec<String> = entries
        .iter()
        .flat_map(|entry| entry.tags.iter().cloned())
        .collect();
    tags.sort();
    tags.dedup();
    tags
}

#[cfg(test)]
/// Tests of the catalog filter.
mod tests {
    use macworp_core::hub::HubSourceKind;

    use super::*;

    /// An index line with the given fields.
    ///
    /// # Arguments
    /// * `title` - name in the catalog
    /// * `summary` - short description
    /// * `engine` - engine of the workflow
    /// * `tags` - keywords
    fn entry(title: &str, summary: &str, engine: Engine, tags: &[&str]) -> HubIndexEntry {
        HubIndexEntry {
            id: title.to_lowercase().replace(' ', "-"),
            title: title.into(),
            summary: summary.into(),
            tags: tags.iter().map(|tag| tag.to_string()).collect(),
            license: "MIT".into(),
            engine,
            source_kind: HubSourceKind::Remote,
            source: "https://github.com/lab/tool".into(),
            version: "v1.0.0".into(),
            contact_email: "a@uni-bochum.de".into(),
            sha256: "a".repeat(64),
        }
    }

    /// Three entries of two engines.
    fn catalog() -> Vec<HubIndexEntry> {
        vec![
            entry("RNA Seq", "Counts reads", Engine::Nextflow, &["rna", "qc"]),
            entry(
                "Variant Calling",
                "Finds variants",
                Engine::Snakemake,
                &["dna"],
            ),
            entry("Proteomics QC", "Quality of spectra", Engine::Cwl, &["qc"]),
        ]
    }

    /// Titles that pass `filter`.
    fn titles(entries: &[HubIndexEntry], filter: &HubFilter) -> Vec<String> {
        filter_entries(entries, filter)
            .into_iter()
            .map(|entry| entry.title.clone())
            .collect()
    }

    /// An empty filter keeps everything and is not active.
    #[test]
    fn empty_filter_keeps_all() {
        let filter = HubFilter::default();
        assert!(!filter.is_active());
        assert_eq!(titles(&catalog(), &filter).len(), 3);
    }

    /// The query searches title, summary and tags, ignoring case and surrounding blanks.
    #[test]
    fn query_matches_title_summary_and_tags() {
        let catalog = catalog();
        let query = |text: &str| HubFilter {
            query: text.into(),
            ..HubFilter::default()
        };
        assert_eq!(titles(&catalog, &query("  rna ")), ["RNA Seq"]);
        assert_eq!(titles(&catalog, &query("VARIANTS")), ["Variant Calling"]);
        assert_eq!(titles(&catalog, &query("dna")), ["Variant Calling"]);
        assert_eq!(titles(&catalog, &query("qc")), ["RNA Seq", "Proteomics QC"]);
        assert!(titles(&catalog, &query("nothing")).is_empty());
    }

    /// Selected engines narrow the list; several engines widen it again.
    #[test]
    fn engines_narrow_the_list() {
        let catalog = catalog();
        let mut filter = HubFilter::default();
        filter.toggle_engine(&Engine::Cwl);
        assert!(filter.has_engine(&Engine::Cwl));
        assert_eq!(titles(&catalog, &filter), ["Proteomics QC"]);
        filter.toggle_engine(&Engine::Nextflow);
        assert_eq!(titles(&catalog, &filter), ["RNA Seq", "Proteomics QC"]);
        filter.toggle_engine(&Engine::Cwl);
        filter.toggle_engine(&Engine::Nextflow);
        assert_eq!(titles(&catalog, &filter).len(), 3);
    }

    /// An entry must carry every selected tag.
    #[test]
    fn tags_all_have_to_match() {
        let catalog = catalog();
        let mut filter = HubFilter::default();
        filter.toggle_tag("qc");
        assert!(filter.has_tag("qc"));
        assert_eq!(titles(&catalog, &filter), ["RNA Seq", "Proteomics QC"]);
        filter.toggle_tag("rna");
        assert_eq!(titles(&catalog, &filter), ["RNA Seq"]);
        filter.toggle_tag("dna");
        assert!(titles(&catalog, &filter).is_empty());
    }

    /// Query, engine and tag combine; clear resets all three.
    #[test]
    fn filters_combine_and_clear() {
        let catalog = catalog();
        let mut filter = HubFilter {
            query: "quality".into(),
            ..HubFilter::default()
        };
        filter.toggle_engine(&Engine::Cwl);
        filter.toggle_tag("qc");
        assert!(filter.is_active());
        assert_eq!(titles(&catalog, &filter), ["Proteomics QC"]);
        filter.toggle_engine(&Engine::Nextflow);
        filter.toggle_engine(&Engine::Cwl);
        assert!(titles(&catalog, &filter).is_empty());
        filter.clear();
        assert!(!filter.is_active());
        assert_eq!(titles(&catalog, &filter).len(), 3);
    }

    /// Chips only offer what occurs: engines in declaration order, tags sorted and unique.
    #[test]
    fn chips_list_what_occurs() {
        let catalog = catalog();
        assert_eq!(
            engines_present(&catalog),
            [Engine::Nextflow, Engine::Snakemake, Engine::Cwl]
        );
        assert_eq!(engines_present(&catalog[..1]), [Engine::Nextflow]);
        assert_eq!(tags_present(&catalog), ["dna", "qc", "rna"]);
        assert!(tags_present(&[]).is_empty());
    }
}
