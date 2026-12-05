use serde::{Deserialize, Serialize};

/// Contact (e-mail and name) responsible for a workflow
pub mod contact;
/// Container runtimes a workflow is restricted to
pub mod container_runtimes;
/// Enum for workflow engines, e.g. Nextflow, Snakemake, CWL, Container
pub mod engine;
/// Allowlist of the engine parameters a workflow may set, with value rules
pub mod engine_parameters;
/// Export and import of a workflow as a JSON file
pub mod exchange;
/// Images built from the workflow's own build files
pub mod images;
/// Workflow parameters types
pub mod parameters;
/// Rendering of a configuration into engine command line arguments
pub mod render;
/// Generation of parameters from a workflow's `nextflow_schema.json`
pub mod schema_import;
/// Source of the workflows, e.g. local folder or remote repository
pub mod source;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "database", derive(sea_orm::FromJsonQueryResult))]
pub struct WorkflowConfiguration {
    /// Workflow engine
    engine: engine::Engine,
    /// Workflow engine paramters
    engine_parameters: Vec<engine::EngineParameter>,
    /// Workflow source
    source: source::Source,
    /// Parameters adjustable by the users
    dynamic_parameters: Vec<parameters::Parameter>,
    fixed_parameters: Vec<parameters::Parameter>,
    /// Delete the engine's work files (Nextflow `work/`, CWL `.toil/`) after a run succeeded.
    /// Failed and cancelled runs keep them so they can be resumed. Absent in configurations
    /// stored before this field existed, which means `false`.
    #[serde(default)]
    cleanup_on_success: bool,
    /// Version of the workflow engine to run, the tag of its engine image (for example
    /// `25.04.6` for `macworp-nextflow:25.04.6`). `None` runs the worker's default image.
    /// Absent in configurations stored before this field existed. Ignored by `Container`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    engine_version: Option<String>,
    /// Images built from build files of the workflow before the engine starts, see
    /// [`images`]. Absent in configurations stored before this field existed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    images: Vec<images::ImageBuild>,
    /// Use container images that already exist on the worker: nothing is built, pre-pulled or
    /// seeded for the workflow, the maintainer answers for the image on every worker. Excludes
    /// `images`. Absent in configurations stored before this field existed, which means `false`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    no_image_pull: bool,
    /// Images the workflow expects on the worker while `no_image_pull` is on (names or
    /// `name@sha256:...` digests, see [`images::validate_host_image`]). Engines that cannot use
    /// the runtime's local images (Snakemake with Apptainer) get them copied into their own
    /// cache.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    host_images: Vec<String>,
    /// E-mail address of the person or institute to ask about the workflow, see [`contact`].
    /// Shown with a `mailto:` link, never used to send mail. Absent in configurations stored
    /// before this field existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    contact_email: Option<String>,
    /// Name of the person or institute behind [`Self::contact_email`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    contact_name: Option<String>,
    /// Container runtimes the workflow works with, see [`container_runtimes`]. Empty means
    /// everything the engine supports. Absent in configurations stored before this field
    /// existed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    container_runtimes: Vec<container_runtimes::ContainerRuntimeName>,
}

/// Longest accepted engine version (container image tags are limited to 128 characters).
pub const ENGINE_VERSION_MAX_LENGTH: usize = 128;

/// Checks that `version` is usable as an image tag: 1 to [`ENGINE_VERSION_MAX_LENGTH`] ASCII
/// letters, digits, `_`, `.` or `-`, not starting with `.` or `-` (it must not look like an
/// option or a path when handed to the container runtime).
///
/// # Arguments
/// * `version` - the engine version as entered by the workflow author
pub fn validate_engine_version(version: &str) -> Result<(), String> {
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-');
    if version.is_empty() || version.len() > ENGINE_VERSION_MAX_LENGTH {
        return Err(format!(
            "Engine version must have 1 to {ENGINE_VERSION_MAX_LENGTH} characters"
        ));
    }
    if version.starts_with(['.', '-']) || !version.chars().all(allowed) {
        return Err(
            "Engine version may only contain letters, digits, `_`, `.` and `-` and must not start with `.` or `-`"
                .into(),
        );
    }
    Ok(())
}

impl WorkflowConfiguration {
    /// Whether the engine's work files are deleted after a successful run.
    pub fn cleanup_on_success(&self) -> bool {
        self.cleanup_on_success
    }

    /// The pinned engine version, `None` for the worker's default, see [`validate_engine_version`].
    pub fn engine_version(&self) -> Option<&str> {
        self.engine_version.as_deref()
    }

    /// Mutable access to the pinned engine version, see [`Self::engine_version`].
    pub fn engine_version_mut(&mut self) -> &mut Option<String> {
        &mut self.engine_version
    }

    /// Checks the pinned engine version, if any: it must be a valid tag
    /// ([`validate_engine_version`]) and one of the versions with a prebuilt image
    /// ([`engine::Engine::catalog`]). `Container` workflows cannot pin a version.
    pub fn validate_engine_version(&self) -> Result<(), String> {
        let Some(version) = self.engine_version.as_deref() else {
            return Ok(());
        };
        validate_engine_version(version)?;
        match self.engine.catalog() {
            Some(catalog) if catalog.versions.iter().any(|known| known == version) => Ok(()),
            Some(catalog) => Err(format!(
                "Engine version `{version}` is not available, choose one of: {}",
                catalog.versions.join(", ")
            )),
            None => Err(format!("The {} engine has no versions to pin", self.engine)),
        }
    }

    /// Checks every engine parameter against the engine's allowlist
    /// ([`engine::Engine::check_parameter`]) and rejects duplicates. Run on the stored
    /// configuration, before the backend adds the engine's resume parameter for a retry.
    pub fn validate_engine_parameters(&self) -> Result<(), engine_parameters::Error> {
        let mut seen = std::collections::HashSet::new();
        for parameter in &self.engine_parameters {
            self.engine
                .check_parameter(parameter.name(), parameter.value())?;
            if !seen.insert(parameter.name()) {
                return Err(engine_parameters::Error::Duplicate(
                    parameter.name().to_string(),
                ));
            }
        }
        Ok(())
    }

    /// Turns engine switches on or off as a user asked when starting the workflow. Only the
    /// switches users may change ([`engine_parameters::ParameterSpec::user_switchable`]: trace,
    /// report, timeline, task graph, printed commands) are accepted; everything that changes
    /// behaviour stays as the workflow's editors set it. Switching on what is already on, or off
    /// what is not set, changes nothing.
    ///
    /// # Arguments
    /// * `switches` - `(name, enabled)` pairs of the user, each name at most once
    pub fn apply_engine_switches(
        &mut self,
        switches: &[(String, bool)],
    ) -> Result<(), engine_parameters::Error> {
        let mut seen = std::collections::HashSet::new();
        for (name, enabled) in switches {
            if !seen.insert(name.as_str()) {
                return Err(engine_parameters::Error::Duplicate(name.clone()));
            }
            if !self.engine.user_switches().any(|spec| spec.name == name) {
                return Err(engine_parameters::Error::NotUserSwitchable(name.clone()));
            }
            self.engine_parameters
                .retain(|parameter| parameter.name() != name);
            if *enabled {
                self.engine_parameters
                    .push(engine::EngineParameter::new(name.clone(), String::new()));
            }
        }
        Ok(())
    }

    /// The images to build from the workflow's build files.
    pub fn images(&self) -> &[images::ImageBuild] {
        &self.images
    }

    /// Mutable access to the image builds, see [`Self::images`].
    pub fn images_mut(&mut self) -> &mut Vec<images::ImageBuild> {
        &mut self.images
    }

    /// Checks the image builds: names ([`images::validate_image_name`]), build file paths and
    /// duplicates. Builds run the workflow author's `Dockerfile` on the worker, so they are
    /// only accepted for local workflows (uploaded or picked by a user allowed to create them);
    /// any other source with builds is rejected ([`images::Error::LocalOnly`]).
    pub fn validate_images(&self) -> Result<(), images::Error> {
        if !self.images.is_empty() && !self.source.is_local() {
            return Err(images::Error::LocalOnly);
        }
        images::validate_no_image_pull(self.no_image_pull, &self.host_images, &self.images)?;
        images::validate_images(&self.images)
    }

    /// Whether the workflow uses images that already exist on the worker, see
    /// [`images::validate_no_image_pull`].
    pub fn no_image_pull(&self) -> bool {
        self.no_image_pull
    }

    /// Mutable access to the "no image pull" switch, see [`Self::no_image_pull`].
    pub fn no_image_pull_mut(&mut self) -> &mut bool {
        &mut self.no_image_pull
    }

    /// The image references expected on the worker, see [`Self::no_image_pull`].
    pub fn host_images(&self) -> &[String] {
        &self.host_images
    }

    /// Mutable access to the host images, see [`Self::host_images`].
    pub fn host_images_mut(&mut self) -> &mut Vec<String> {
        &mut self.host_images
    }

    /// The contact address, see [`contact::validate_email`].
    pub fn contact_email(&self) -> Option<&str> {
        self.contact_email.as_deref()
    }

    /// Mutable access to the contact address, see [`Self::contact_email`].
    pub fn contact_email_mut(&mut self) -> &mut Option<String> {
        &mut self.contact_email
    }

    /// The name of the contact, see [`contact::validate_name`].
    pub fn contact_name(&self) -> Option<&str> {
        self.contact_name.as_deref()
    }

    /// Mutable access to the contact name, see [`Self::contact_name`].
    pub fn contact_name_mut(&mut self) -> &mut Option<String> {
        &mut self.contact_name
    }

    /// Checks the contact: a valid address if one is set ([`contact::validate_email`]) and a
    /// name without control characters ([`contact::validate_name`]). A name without an address
    /// is allowed.
    pub fn validate_contact(&self) -> Result<(), String> {
        if let Some(email) = &self.contact_email {
            contact::validate_email(email)?;
        }
        if let Some(name) = &self.contact_name {
            contact::validate_name(name)?;
        }
        Ok(())
    }

    /// Trims the contact address and name; one that is blank afterwards is removed. The editor
    /// keeps what is typed (spaces included) and the backend calls this before it validates and
    /// stores a configuration.
    pub fn normalize_contact(&mut self) {
        for field in [&mut self.contact_email, &mut self.contact_name] {
            *field = field
                .as_deref()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_string);
        }
    }

    /// The runtimes the workflow is restricted to, empty for "all the engine supports".
    pub fn container_runtimes(&self) -> &[container_runtimes::ContainerRuntimeName] {
        &self.container_runtimes
    }

    /// Mutable access to the runtime list, see [`Self::container_runtimes`].
    pub fn container_runtimes_mut(&mut self) -> &mut Vec<container_runtimes::ContainerRuntimeName> {
        &mut self.container_runtimes
    }

    /// Checks the runtime list against the engine, see [`container_runtimes::validate`].
    pub fn validate_container_runtimes(&self) -> Result<(), String> {
        container_runtimes::validate(&self.container_runtimes, &self.engine)
    }

    /// Mutable access to the cleanup switch, see [`Self::cleanup_on_success`].
    pub fn cleanup_on_success_mut(&mut self) -> &mut bool {
        &mut self.cleanup_on_success
    }

    pub fn engine(&self) -> &engine::Engine {
        &self.engine
    }

    pub fn engine_mut(&mut self) -> &mut engine::Engine {
        &mut self.engine
    }

    pub fn engine_parameters(&self) -> &[engine::EngineParameter] {
        &self.engine_parameters
    }

    pub fn engine_parameters_mut(&mut self) -> &mut Vec<engine::EngineParameter> {
        &mut self.engine_parameters
    }

    /// Adds the engine's resume parameter ([`engine::Engine::resume_parameter`]) unless the
    /// workflow already sets it. Does nothing for engines without one.
    pub fn enable_resume(&mut self) {
        let Some(name) = self.engine.resume_parameter() else {
            return;
        };
        if self
            .engine_parameters
            .iter()
            .any(|parameter| parameter.name() == name)
        {
            return;
        }
        self.engine_parameters
            .push(engine::EngineParameter::new(name.into(), String::new()));
    }

    pub fn source(&self) -> &source::Source {
        &self.source
    }

    pub fn source_mut(&mut self) -> &mut source::Source {
        &mut self.source
    }

    pub fn dynamic_parameters(&self) -> &[parameters::Parameter] {
        &self.dynamic_parameters
    }

    pub fn dynamic_parameters_mut(&mut self) -> &mut Vec<parameters::Parameter> {
        &mut self.dynamic_parameters
    }

    pub fn fixed_parameters(&self) -> &[parameters::Parameter] {
        &self.fixed_parameters
    }

    pub fn fixed_parameters_mut(&mut self) -> &mut Vec<parameters::Parameter> {
        &mut self.fixed_parameters
    }

    /// Checks the names of all parameters (fixed, dynamic and engine): they end up in command
    /// line flags, so they must not form another flag (see `render`). Run on save and import,
    /// not only when a run is rendered.
    pub fn validate_parameter_names(&self) -> Result<(), String> {
        let names = self
            .fixed_parameters
            .iter()
            .chain(&self.dynamic_parameters)
            .filter(|p| !matches!(p, parameters::Parameter::Group(_)))
            .map(|p| p.name())
            .chain(self.engine_parameters.iter().map(|p| p.name()));
        for name in names {
            render::validate_parameter_name(name)
                .map_err(|_| format!("Invalid parameter name `{name}`"))?;
        }
        Ok(())
    }

    /// Checks that the script of a local or remote source is a relative path inside the
    /// workflow folder (no `..`, no absolute path).
    pub fn validate_script_path(&self) -> Result<(), String> {
        let script = match &self.source {
            source::Source::Local(local) => Some(local.script().as_path()),
            source::Source::Remote(remote) => remote.script().map(|p| p.as_path()),
            _ => None,
        };
        match script {
            Some(path) if path.has_root() || !crate::paths::is_confined(path) => Err(format!(
                "Script path `{}` must stay inside the workflow",
                path.display()
            )),
            _ => Ok(()),
        }
    }

    /// Checks the file/folder patterns of every `Path` parameter (fixed and dynamic).
    ///
    /// Returns a message naming the first parameter with a rejected pattern.
    pub fn validate_path_patterns(&self) -> Result<(), String> {
        for parameter in self.fixed_parameters.iter().chain(&self.dynamic_parameters) {
            if let parameters::Parameter::Path(path) = parameter {
                use parameters::parameter::IsParameter;
                path.validate_patterns()
                    .map_err(|e| format!("Parameter `{}`: {e}", path.name()))?;
            }
        }
        Ok(())
    }
}

impl Default for WorkflowConfiguration {
    fn default() -> Self {
        Self {
            engine: engine::Engine::Nextflow,
            engine_parameters: Vec::new(),
            source: source::Source::Local(source::LocalSource::default()),
            dynamic_parameters: Vec::new(),
            fixed_parameters: Vec::new(),
            cleanup_on_success: false,
            engine_version: None,
            images: Vec::new(),
            no_image_pull: false,
            host_images: Vec::new(),
            contact_email: None,
            contact_name: None,
            container_runtimes: Vec::new(),
        }
    }
}

#[cfg(test)]
/// Tests of the image builds on the configuration.
mod image_tests {
    use super::*;

    /// Builds are accepted for a local source and rejected for any other source.
    #[test]
    fn builds_need_a_local_source() {
        let mut configuration = WorkflowConfiguration::default();
        configuration
            .images_mut()
            .push(images::ImageBuild::new("Dockerfile".into(), "a/b:1".into()));
        assert_eq!(configuration.validate_images(), Ok(()));
        *configuration.source_mut() = source::Source::NfCore(source::NfCoreSource::default());
        assert_eq!(
            configuration.validate_images(),
            Err(images::Error::LocalOnly)
        );
        configuration.images_mut().clear();
        assert_eq!(configuration.validate_images(), Ok(()));
    }
}

#[cfg(test)]
mod cleanup_tests {
    use super::*;

    /// Configurations stored before the switch existed still load, with cleanup off.
    #[test]
    fn missing_cleanup_switch_means_off() {
        let mut value = serde_json::to_value(WorkflowConfiguration::default()).unwrap();
        value.as_object_mut().unwrap().remove("cleanup_on_success");
        let configuration: WorkflowConfiguration = serde_json::from_value(value).unwrap();
        assert!(!configuration.cleanup_on_success());
    }

    /// The switch survives a serialization round trip.
    #[test]
    fn cleanup_switch_round_trips() {
        let mut configuration = WorkflowConfiguration::default();
        *configuration.cleanup_on_success_mut() = true;
        let json = serde_json::to_string(&configuration).unwrap();
        let loaded: WorkflowConfiguration = serde_json::from_str(&json).unwrap();
        assert!(loaded.cleanup_on_success());
    }
}

#[cfg(test)]
/// Tests of the "no image pull" fields on the configuration.
mod no_image_pull_tests {
    use super::*;

    /// Old configurations load with the switch off, and the fields round trip.
    #[test]
    fn switch_defaults_off_and_round_trips() {
        let value = serde_json::to_value(WorkflowConfiguration::default()).unwrap();
        assert!(value.get("no_image_pull").is_none());
        let loaded: WorkflowConfiguration = serde_json::from_value(value).unwrap();
        assert!(!loaded.no_image_pull());
        let mut configuration = WorkflowConfiguration::default();
        *configuration.no_image_pull_mut() = true;
        configuration.host_images_mut().push("tool:1".into());
        let json = serde_json::to_string(&configuration).unwrap();
        let loaded: WorkflowConfiguration = serde_json::from_str(&json).unwrap();
        assert!(loaded.no_image_pull());
        assert_eq!(loaded.host_images(), ["tool:1"]);
        assert_eq!(loaded.validate_images(), Ok(()));
    }

    /// The switch together with a build mapping is rejected through the configuration.
    #[test]
    fn switch_excludes_builds() {
        let mut configuration = WorkflowConfiguration::default();
        *configuration.no_image_pull_mut() = true;
        configuration
            .images_mut()
            .push(images::ImageBuild::new("Dockerfile".into(), "a/b:1".into()));
        assert_eq!(
            configuration.validate_images(),
            Err(images::Error::NoPullWithBuilds)
        );
    }
}

#[cfg(test)]
mod resume_tests {
    use super::*;

    /// Nextflow gets its resume parameter once, CWL (step cache), Snakemake and Container none.
    #[test]
    fn enable_resume_adds_the_engine_parameter_once() {
        for (engine, expected) in [
            (engine::Engine::Nextflow, vec!["resume"]),
            (engine::Engine::Cwl, vec![]),
            (engine::Engine::Snakemake, vec![]),
            (engine::Engine::Container, vec![]),
        ] {
            let mut configuration = WorkflowConfiguration::default();
            *configuration.engine_mut() = engine;
            configuration.enable_resume();
            configuration.enable_resume();
            let names: Vec<&str> = configuration
                .engine_parameters()
                .iter()
                .map(|parameter| parameter.name())
                .collect();
            assert_eq!(names, expected);
        }
    }

    /// A workflow that already sets the parameter (possibly with a value) keeps it unchanged.
    #[test]
    fn enable_resume_keeps_an_existing_parameter() {
        let mut configuration = WorkflowConfiguration::default();
        configuration
            .engine_parameters_mut()
            .push(engine::EngineParameter::new("resume".into(), "abc".into()));
        configuration.enable_resume();
        assert_eq!(configuration.engine_parameters().len(), 1);
        assert_eq!(configuration.engine_parameters()[0].value(), "abc");
    }
}

#[cfg(test)]
/// Tests of the pinned engine version.
mod engine_version_tests {
    use super::*;

    /// Plain version strings are valid tags.
    #[test]
    fn accepts_image_tags() {
        for version in ["25.04.6", "9.11.4", "latest", "v1_2-rc.1"] {
            assert!(validate_engine_version(version).is_ok(), "{version}");
        }
    }

    /// Options, paths, separators and over-long values are not.
    #[test]
    fn rejects_anything_else() {
        for version in ["", "-v", ".x", "a b", "a:b", "a/b", "--privileged", "é"] {
            assert!(validate_engine_version(version).is_err(), "{version}");
        }
        assert!(validate_engine_version(&"a".repeat(ENGINE_VERSION_MAX_LENGTH + 1)).is_err());
    }

    /// Only versions with an image can be pinned, and not on engines without images.
    #[test]
    fn pinned_version_must_be_in_the_catalog() {
        let mut configuration = WorkflowConfiguration::default();
        let known = configuration.engine().catalog().unwrap().default.clone();
        *configuration.engine_version_mut() = Some(known);
        assert!(configuration.validate_engine_version().is_ok());
        *configuration.engine_version_mut() = Some("0.0.1".into());
        assert!(configuration.validate_engine_version().is_err());
        *configuration.engine_mut() = engine::Engine::Container;
        *configuration.engine_version_mut() = Some("25.04.6".into());
        assert!(configuration.validate_engine_version().is_err());
    }

    /// Configurations stored before the field existed still load, unpinned.
    #[test]
    fn missing_version_means_default() {
        let value = serde_json::to_value(WorkflowConfiguration::default()).unwrap();
        assert!(value.get("engine_version").is_none());
        let configuration: WorkflowConfiguration = serde_json::from_value(value).unwrap();
        assert_eq!(configuration.engine_version(), None);
    }
}
