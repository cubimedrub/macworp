//! Search and engine filter of the workflow list in the start dialog. Pure functions on the
//! already loaded list, so the dialog stays free of filter logic and the rules are unit-tested.

use dioxus::prelude::{GlobalSignal, Signal};
use macworp_core::{
    responses::WorkflowIntegrationResponse, workflow_configuration::engine::Engine,
};

/// Filter state the start dialog keeps for the whole session, so reopening the dialog (also on
/// another project) shows the list the user last narrowed down. Reset by reloading the app.
pub static START_FILTER: GlobalSignal<WorkflowFilter> = Signal::global(WorkflowFilter::default);

/// What the user typed and which engines they switched on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkflowFilter {
    /// Text searched for in name and description, case-insensitive; blank matches everything
    pub query: String,
    /// Engines to show; none selected means all engines
    pub engines: Vec<Engine>,
}

impl WorkflowFilter {
    /// Whether any narrowing is set (a non-blank query or a selected engine).
    pub fn is_active(&self) -> bool {
        !self.query.trim().is_empty() || !self.engines.is_empty()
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

    /// Removes the query and every selected engine.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Whether `engine` is switched on in this filter.
    ///
    /// # Arguments
    /// * `engine` - the engine to look up
    pub fn has_engine(&self, engine: &Engine) -> bool {
        self.engines.contains(engine)
    }

    /// Whether `item` passes the filter: its engine is selected (or none is) and the query occurs
    /// in its name or description, ignoring case.
    ///
    /// # Arguments
    /// * `item` - a workflow of the list
    pub fn matches(&self, item: &WorkflowIntegrationResponse) -> bool {
        if !self.engines.is_empty() && !self.engines.contains(item.configuration().engine()) {
            return false;
        }
        let query = self.query.trim().to_lowercase();
        query.is_empty()
            || item.name.to_lowercase().contains(&query)
            || item.description.to_lowercase().contains(&query)
    }
}

/// The workflows that pass `filter`, in list order. Workflows whose engine cannot run here are
/// kept (the dialog shows them disabled with the reason), the filter only narrows by what the
/// user asked for.
///
/// # Arguments
/// * `items` - the loaded workflow list
/// * `filter` - query and engines
pub fn filter_workflows<'a>(
    items: &'a [WorkflowIntegrationResponse],
    filter: &WorkflowFilter,
) -> Vec<&'a WorkflowIntegrationResponse> {
    items.iter().filter(|item| filter.matches(item)).collect()
}

/// The engines that occur in `items`, in declaration order, for the filter chips.
///
/// # Arguments
/// * `items` - the loaded workflow list
pub fn engines_present(items: &[WorkflowIntegrationResponse]) -> Vec<Engine> {
    Engine::all()
        .into_iter()
        .filter(|engine| {
            items
                .iter()
                .any(|item| item.configuration().engine() == engine)
        })
        .collect()
}

#[cfg(test)]
/// Tests of the start dialog filter.
mod tests {
    use super::*;

    /// A workflow with the given name, description and engine.
    ///
    /// # Arguments
    /// * `name` - workflow name
    /// * `description` - Markdown description
    /// * `engine` - engine of the workflow
    fn item(name: &str, description: &str, engine: Engine) -> WorkflowIntegrationResponse {
        let mut item = WorkflowIntegrationResponse {
            id: 1,
            owner_username: String::new(),
            ownerless: false,
            name: name.into(),
            description: description.into(),
            description_html: String::new(),
            configuration: Default::default(),
            my_role: None,
        };
        *item.configuration_mut().engine_mut() = engine;
        item
    }

    /// Names of the filtered workflows.
    ///
    /// # Arguments
    /// * `items` - the loaded list
    /// * `filter` - the filter to apply
    fn names(items: &[WorkflowIntegrationResponse], filter: &WorkflowFilter) -> Vec<String> {
        filter_workflows(items, filter)
            .into_iter()
            .map(|item| item.name.clone())
            .collect()
    }

    /// A list with two engines and descriptions.
    fn list() -> Vec<WorkflowIntegrationResponse> {
        vec![
            item("nf-core/rnaseq", "RNA-seq analysis", Engine::Nextflow),
            item("nf-core/sarek", "Variant calling", Engine::Nextflow),
            item("Wrappers", "Snakemake wrappers", Engine::Snakemake),
        ]
    }

    /// No filter keeps everything in list order.
    #[test]
    fn empty_filter_keeps_all() {
        assert_eq!(names(&list(), &WorkflowFilter::default()).len(), 3);
        assert!(!WorkflowFilter::default().is_active());
    }

    /// The query matches name and description, whatever the case, and ignores surrounding blanks.
    #[test]
    fn query_matches_name_and_description_case_insensitively() {
        let filter = |query: &str| WorkflowFilter {
            query: query.into(),
            ..Default::default()
        };
        assert_eq!(names(&list(), &filter("SAREK")), ["nf-core/sarek"]);
        assert_eq!(names(&list(), &filter("  variant ")), ["nf-core/sarek"]);
        assert_eq!(names(&list(), &filter("wrappers")), ["Wrappers"]);
        assert_eq!(names(&list(), &filter("   ")).len(), 3);
    }

    /// Selected engines narrow the list, several engines widen it again.
    #[test]
    fn engines_narrow_the_list() {
        let mut filter = WorkflowFilter::default();
        filter.toggle_engine(&Engine::Snakemake);
        assert_eq!(names(&list(), &filter), ["Wrappers"]);
        filter.toggle_engine(&Engine::Nextflow);
        assert_eq!(names(&list(), &filter).len(), 3);
        filter.toggle_engine(&Engine::Snakemake);
        assert_eq!(names(&list(), &filter).len(), 2);
        assert!(filter.has_engine(&Engine::Nextflow));
    }

    /// Query and engine both have to match.
    #[test]
    fn query_and_engine_combine() {
        let filter = WorkflowFilter {
            query: "nf-core".into(),
            engines: vec![Engine::Snakemake],
        };
        assert!(names(&list(), &filter).is_empty());
        let filter = WorkflowFilter {
            query: "nf-core".into(),
            engines: vec![Engine::Nextflow],
        };
        assert_eq!(names(&list(), &filter).len(), 2);
    }

    /// Nothing matches: empty result, and clearing restores the list.
    #[test]
    fn no_match_and_clear() {
        let mut filter = WorkflowFilter {
            query: "zzz".into(),
            engines: vec![Engine::Cwl],
        };
        assert!(names(&list(), &filter).is_empty());
        assert!(filter.is_active());
        filter.clear();
        assert!(!filter.is_active());
        assert_eq!(names(&list(), &filter).len(), 3);
    }

    /// The filter has no notion of availability: a workflow of an engine that cannot run here
    /// stays in the result (the dialog disables it).
    #[test]
    fn unavailable_engines_stay_listed() {
        let items = vec![item("Only CWL", "", Engine::Cwl)];
        assert_eq!(names(&items, &WorkflowFilter::default()), ["Only CWL"]);
    }

    /// Chips list only engines that occur, in declaration order.
    #[test]
    fn engines_present_lists_used_engines_in_order() {
        let items = vec![
            item("a", "", Engine::Snakemake),
            item("b", "", Engine::Nextflow),
            item("c", "", Engine::Snakemake),
        ];
        assert_eq!(
            engines_present(&items),
            [Engine::Nextflow, Engine::Snakemake]
        );
        assert!(engines_present(&[]).is_empty());
    }
}
