# What is MAcWorP?

MAcWorP (Massive aCcessible Workflow Platform) gives workflow developers a simple way to make a workflow usable by everyone through a graphical interface, without a command line.

## What it does for you

Both deployments share the same interface and features:

* A graphical interface for data upload and download, parameter input and the rendered results (interactive plots, PDFs, images, tables and more).
* Runs the workflow engines **Nextflow**, **Snakemake**, **CWL** and single container images. Every engine runs inside a container, so a container runtime (Podman or Docker) is required.

They differ in who uses them and where the work happens.

### Desktop app

For one person on their own computer.

* **Strengths:** easy to install (one installer per system, no server to set up). Everything stays local: your data never leaves the machine. Projects are plain folders you pick with the file browser of your system. No account or login, and the worker is built in.
* **Weaknesses:** limited to the hardware of that computer. One user, so no sharing of projects or workflows with others. Runs only while the app is open.

### Web deployment

For a team, lab or institute.

* **Strengths:** many users with login (local accounts; OpenID Connect is coming), groups, and projects and workflows shared with the roles Viewer, Editor and Owner. Execution is distributed: separate worker machines run the workflows, so the work can use a server or cluster, and users need only a browser.
* **Weaknesses:** more complex to install and operate: backend, database, web frontend and workers have to be set up and kept running by an administrator. Data lives in the server's storage, so uploads and downloads go through the network.

## What it does not do

Scaling stays the job of the workflow engine. A Nextflow workflow can use Kubernetes or SLURM when started by a MAcWorP worker, but an administrator has to set that up.

## At a glance

| | Desktop app | Web deployment |
| --- | --- | --- |
| For | one person on their own computer | a team, lab or institute |
| Installation | easy: one installer | difficult: administrator sets up several components |
| Users | a single local user who owns everything | many users, groups and sharing |
| Data | local folders, chosen with the file browser | storage of the server |
| Workers | built into the app, limited to the computer's hardware | separate worker machines, distributed execution |

Start with the [Quickstart](quickstart.md). Workflow authors continue with [Integrating workflows](workflow_integration.md).
