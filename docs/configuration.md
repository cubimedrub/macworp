# Configuration reference

This page will list every backend and worker setting with its environment variable, command line flag, default and effect. Until then:

* `macworp_backend config` prints a new configuration file with all backend settings and their defaults.
* `macworp_backend hash-password` reads a password from standard input and prints its argon2 hash, the format of `worker.password` in the backend configuration.
* The backend serves every API route below `/api`. Addresses you give (worker `--backend-url`, `MACWORP_BASE_URL` of a web build) are the plain address, e.g. `http://127.0.0.1:3001`; the clients add `/api` themselves.
* `macworp_backend --help` and `macworp_worker --help` list the command line flags.
* `macworp_worker doctor` checks the container runtime and explains what it finds.

The files MAcWorP reads and writes are listed in [File formats](file-formats.md).
