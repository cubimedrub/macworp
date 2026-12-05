/// Puts the images a workflow built into Snakemake's Apptainer image cache
pub mod apptainer_seed;
/// Executor for `Container` workflows: runs the workflow's image directly
pub mod container;
/// Builds and runs the `<runtime> run ...` command shared by all executors
mod containerized_execution;
/// Executor for CWL workflows, runs Toil inside an engine image
pub mod cwl;
/// The `Executor` trait implemented per workflow engine, and its error
mod executor;
/// Types describing a claimed run and how it ended
mod job;
/// Memory limit for the tasks of a run, derived from the runtime's VM
mod memory_limit;
/// Executor for Nextflow, runs the engine inside an engine image
pub mod nextflow;
/// The workflow parameters of a job as a file for the engine
mod parameter_file;
/// Starts a process, forwards its output and stops it on cancel
mod process;
/// Executor for Snakemake, runs the engine inside an engine image
pub mod snakemake;
/// Executors of all engines a container runtime supports
mod standard;

pub use containerized_execution::{
    containerized_spec, default_engine_image, engine_image, non_root_user_args, run_spec,
    selinux_args, selinux_enforcing, worker_user, worker_user_args,
};
pub use executor::{Error as ExecutorError, Executor};
pub use job::{Job, LogLine, Outcome};
pub use memory_limit::MemoryLimit;
pub use parameter_file::ParameterFile;
pub use process::{LaunchSpec, run_process};
pub use standard::{capabilities, standard_executors};
