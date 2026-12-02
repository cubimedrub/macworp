/// Filesystem errors
pub mod errors;

/// File operations confined to a base directory
pub mod directory_files;

/// In-memory storage for HTML documents in a sandboxed frame
pub mod storage_shim;

/// Metadata sidecar files (`.mmdata`) of result files
pub mod file_metadata;

/// Tables of delimited text files as pages of typed cells
pub mod table;

/// Streamed download of files and zipped folders
pub mod download;

/// Definition of a filesystem
pub mod is_filesystem;

#[cfg(feature = "integration")]
pub mod local_filesystem;

/// Access to remote filesystem is done via
#[cfg(feature = "standalone")]
pub mod remote_filesystem;

/// Project content
pub mod project_content;
