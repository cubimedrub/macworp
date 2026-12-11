# Integrating workflows into MAcWorP

**Every workflow can be used in MAcWorP.** A Nextflow, Snakemake or CWL workflow, or a single container image, can be added as it is: MAcWorP runs the engine in a container, collects the parameters in a form, shows the log and progress, and keeps the result files in the project folder for download. No change to the workflow is needed.

For a **full integration** the workflow author can go further and make the workflow's inputs and outputs fit MAcWorP:

* **Inputs:** describe the parameters with a schema (`nextflow_schema.json`, a Snakemake config schema) so the form has typed fields, defaults, help texts and sample sheets instead of free text.
* **Outputs:** write results in file formats MAcWorP can render, so users see them in the browser or the app without downloading: interactive Plotly plots, images, SVG, HTML reports, PDFs and tables (see [Result files and previews](#result-files-and-previews)), with titles and descriptions from `.mmdata` sidecar files.
* **Presentation:** a Markdown description, a contact address, and publishing in the workflow hub.

This page covers both levels. The page grows with the features; sections marked *to be written* are placeholders for what is still missing.

## Contents

1. [Workflow description (Markdown)](#workflow-description-markdown)
2. [Engines and workflow sources](#engines-and-workflow-sources) (*to be written*)
3. [Parameters and input schemas](#parameters-and-input-schemas) (*to be written*)
4. [Result files and previews](#result-files-and-previews)
5. [Plotly result files](#plotly-result-files)
6. [Several plots in one folder](#several-plots-in-one-folder)
7. [Exporting and importing a workflow](#exporting-and-importing-a-workflow)
8. [Contact for questions](#contact-for-questions)
9. [Copying a workflow](#copying-a-workflow)
10. [Publishing in the workflow hub](#publishing-in-the-workflow-hub)
7. [Errors and logs](#errors-and-logs) (*to be written*)
8. [Images that already exist on the worker (no image pull)](#images-that-already-exist-on-the-worker-no-image-pull)
10. [Container runtimes](#container-runtimes)

## Workflow description (Markdown)

The description of a workflow integration is written in Markdown and shown to users in the start dialog (and as a one-line excerpt in the workflow list). The editor has an **Edit / Preview** switch; the preview is rendered by the backend with the same renderer and sanitizing as the saved text.

* Supported: headings, paragraphs, emphasis, lists, tables, strikethrough, code and code blocks, block quotes and links (`http`, `https`, `mailto`; links open in a new tab).
* Images: `![alt](https://host/image.png)` works for `https` URLs only. `http`, `data:` and relative paths (the description is stored text, not files of the workflow) are not loaded and show nothing. The viewer's browser contacts the image host, which learns their IP address and that they opened the workflow, so use hosts you trust.
* Removed, not shown: raw HTML, scripts, event handlers, styles and links with other schemes (`javascript:` and the like).
* Limit: 20 KiB; a longer text is refused when saving.

## Engines and workflow sources

*To be written:* supported engines (Nextflow, Snakemake, CWL, single container image), how the engine runs in a container, local vs. remote (git) sources, what the workflow definition contains.

## Parameters and input schemas

*To be written:* fixed vs. user-editable parameters, schema-driven inputs (`nextflow_schema.json`, Snakemake config schema), sample sheets.

## Result files and previews

Files a workflow writes into the project folder show up in the project's Preview section when their name says how to draw them (case-insensitive):

| File name | Shown as |
| :--- | :--- |
| `.png .jpg .jpeg .gif .webp .bmp` | image with zoom viewer |
| `.svg` | image; `name.interactive.svg` starts in the interactive (scripted, sandboxed) mode |
| `.html .htm` | sandboxed frame (for example MultiQC reports) |
| `.pdf` | PDF |
| `.txt` | monospace text |
| `.csv .tsv` | table, 50 rows per page, sortable |
| `.xlsx .xlsm .ods` | spreadsheet: sheet tabs and a table per sheet |
| `.plotly.json`, `.plotly2.json`, `.plotly3.json`, `.plotly4.json` | interactive Plotly chart, see below |
| folder with a sidecar `name.mmdata` containing `"viewer": "multi-plot"` | the plot files inside, one at a time from a drop-down, see [Several plots in one folder](#several-plots-in-one-folder) |

Other files only appear in the file browser. Editor leftovers (`~$book.xlsx`, `.~lock.book.ods#`, `._book.xlsx`) are never listed or previewed.

A sidecar `<file name>.mmdata` next to a result (`plot.png.mmdata` for `plot.png`) labels its card. It is JSON, `header` and `description` are both optional:

```json
{"header": "Coverage", "description": "Reads per base"}
```

Without a sidecar the card shows the file path. Sidecars are hidden from the file browser and deleted together with their file. A malformed or oversized (over 64 KiB) sidecar is ignored, the card then shows the path. A folder takes a sidecar too (`coverage.mmdata` for `coverage/`), which selects a folder viewer, see [Several plots in one folder](#several-plots-in-one-folder). Sidecars stay in zip downloads.

`demo_workflows/` in the repository is a worked example: one analysis in all four engines that writes a file for every row of this table.

Users choose in the Preview header how much is drawn automatically: nothing, everything, or files up to a size (default 1 MiB); a larger file shows a Show button. The setting only governs what is embedded in the page; opening a single file in a new tab is never limited.

### HTML and SVG: sandbox rules

HTML reports and interactive SVGs run in a sandboxed frame (scripts, popups and downloads allowed) with an opaque origin, also when opened in a new tab. Write them as self-contained files:

- Scripts cannot reach MAcWorP (no login, no cookies, no access to the parent page).
- `localStorage`, `sessionStorage` and `document.cookie` work but live in memory only; nothing is kept between page loads.
- Relative links to other files of the project do not resolve; inline CSS, scripts and images (for example as `data:` URLs, as MultiQC does).
- A plain `.svg` is drawn as a static image (scripts do not run); the viewer's Interactive switch, or the name `*.interactive.svg`, enables scripts.

### Limits

- `.xls` and `.xlsb` are not previewed; save spreadsheets as `.xlsx` or `.ods`.
- `.csv` and `.tsv` files over 50 MiB are refused; spreadsheets that unpack to more than 256 MiB are refused.
- The Linux desktop app has no built-in PDF viewer; the card says so and the file opens with "Open folder" in the system reader. The web and the macOS and Windows desktop apps show PDFs in the card.

Why the previews work this way: [ADR 0008](https://github.com/cubimedrub/macworp/blob/dev/docs/adr/0008-result-previews.md).

## Plotly result files

A workflow can show an interactive chart in the project's Preview section by writing a Plotly figure as JSON into its output folder. This section says how to name the file and how to find out which name your Plotly version needs.

### File format

A JSON object with the keys `data` (list of traces) and, optionally, `layout`:

```json
{"data": [{"x": [1, 2, 3], "y": [4, 1, 7], "type": "scatter"}], "layout": {"title": "Reads per sample"}}
```

Figures written by `plotly.py` (`fig.write_json(...)`) and by `plotly.R` (`plotly::plotly_json(...)`, check the top-level keys) follow this shape. MAcWorP only uses `data` and `layout`; a `config` in the file is ignored (a workflow cannot switch on editing or other page behaviour). An optional `<file>.mmdata` sidecar gives the card a header and description.

### The version goes into the file name

MAcWorP draws a plot with the **Plotly.js** major version named in the file name, and loads only the bundles a page needs. Several versions can be on one page. The name is the version of the JavaScript engine, not of the Python or R package, because that is what decides how the figure is drawn (defaults, removed trace types and so on differ between majors).

| File name | Drawn with |
| :--- | :--- |
| `name.plotly.json` | Plotly.js 2 (same as `.plotly2.json`, kept for plots written before versions existed) |
| `name.plotly2.json` | Plotly.js 2 |
| `name.plotly3.json` | Plotly.js 3 |
| `name.plotly4.json` | Plotly.js 4 |

Other names (`name.plotly5.json`, `data.json`) get no preview. The check is case-insensitive.

Name the file after the Plotly.js version of the library that **wrote** it, so the chart looks as it did when you developed it. Use the tables below to find that version.

### Plotly versions: Python, R and JavaScript

Version table as given by the workflow developers; check it against the release notes of the package you use.

| `plotly.js` (core JS engine) | `plotly` for Python (`plotly.py`) | `plotly` for R (`plotly.R`) | Notes |
| :--- | :--- | :--- | :--- |
| **v4.x** (latest: `v4.3.1`) | **v7.x** (latest: `v7.2.0`) | — | Python tracks `plotly.js` closely, within days of a release. |
| **v3.x** | **v6.x** | — | Major breaking changes in `plotly.js` trigger major bumps in `plotly.py`. |
| **v2.25.2** | **v5.17.0+** | **v4.12.0+** (latest: `v4.12.1`) | `plotly.js` bundle shipped in R (updated in early 2026). |
| **v2.11.1** | **v5.8.0+** | **v4.10.x – v4.11.x** | Long-standing bundle in R before 4.12.0. |
| **v2.x** (`v2.1.0` – `v2.35.x`) | **v5.x** (`v5.0.0` – `v5.24.x`) | **v4.10.0+** | R stays on the 4.x line and updates its JS bundle conservatively. |
| **v1.x** (up to `v1.58.5`) | **v4.x** (up to `v4.14.3`) | **v4.9.x and earlier** | Legacy `plotly.js` v1. MAcWorP has no v1 bundle. |

So, for example: Python `plotly` 6.x writes `.plotly3.json`, Python 7.x writes `.plotly4.json`, Python 5.x and R `plotly` 4.10+ write `.plotly.json` (or `.plotly2.json`). Figures from Python 4.x or R 4.9 (Plotly.js 1) are not supported; try `.plotly2.json`, most simple charts draw the same.

### How to find the Plotly.js version you use

#### Python

```python
from plotly.offline import get_plotlyjs_version
print(get_plotlyjs_version())
```

#### R

```r
# Base R, no extra packages
deps <- plotly::plotly_build(plotly::plot_ly())$dependencies
Filter(function(x) x$name == "plotly-main", deps)[[1]]$version

# Or with purrr
purrr::keep(
  plotly::plotly_build(plotly::plot_ly())$dependencies,
  ~ .x$name == "plotly-main"
)[[1]]$version
```

#### Browser / JavaScript console (any rendered chart)

```javascript
console.log(Plotly.version);
```

Take the first number of the result (`2.35.2` means `2`, so `.plotly2.json`).

### Examples

```python
import plotly.express as px
fig = px.scatter(x=[1, 2, 3], y=[4, 1, 7])
fig.write_json("results/coverage.plotly3.json")   # plotly.py 6.x
```

If a chart does not draw, the card shows "Not a Plotly file: ..." (missing `data`, broken JSON) or "Failed to draw the plot: ..." (the chosen Plotly.js version cannot draw a trace, for example a removed `scattermapbox` in version 4: use the `*map` traces there).

## Several plots in one folder

A folder is shown as one card with a drop-down of the plots inside when it has a sidecar next to it, named like the folder plus `.mmdata` (the same sidecar mechanism as for files): for the folder `coverage/` write `coverage.mmdata`:

```json
{"viewer": "multi-plot", "header": "Coverage per sample", "description": "Reads per base"}
```

`viewer` is required and must be `multi-plot` (the only folder viewer so far; any other value, a missing `viewer` or a broken sidecar means the folder is a plain folder). `header` and `description` are optional and work as for files (the header defaults to the folder name). Put Plotly files in the folder, named as in [Plotly result files](#plotly-result-files): `sample1.plotly3.json`, `sample2.plotly3.json`, ... The Plotly.js version is read from each file name, so plots of different versions can share a folder. The drop-down lists the files sorted by name and starts with the first; other files in the folder (other `.json` files, sidecars, unknown versions such as `.plotly5.json`) are ignored. The sidecar is hidden in the file browser, the folder stays browsable, and deleting the folder in the file browser deletes its sidecar. The sidecar is read when the page loads and the plots when the card is shown, so reload after a rerun that adds plots.

## Errors and logs

*To be written:* how a failed run is reported, where the engine logs end up, progress reporting.

## Images that already exist on the worker (no image pull)

By default a local workflow can map its `Dockerfile`s to image names and MAcWorP builds them (see `docs/developers/container-runtimes.md`). If you prepared an image on the worker yourself (`docker build`, an air-gapped load), switch on **Use images that already exist on the worker** in the editor instead. The switch replaces the image mappings (turning it on removes them).

You are responsible for the image on every worker that may run the workflow:

* A missing image makes tasks fail (`pull access denied`), or the runtime pulls a public image of the same name.
* Nothing guarantees the same image between runs; use `name@sha256:...` to pin it.
* Workers do not report which images they hold, so a run can be claimed by a worker without the image. Use it on the desktop or with a single worker for now.
* Snakemake's Apptainer cannot see the runtime's images: list the names under **Images on the worker** and MAcWorP copies them into the image cache before the run.

## Container runtimes

A worker may have Docker, Podman or both. By default MAcWorP runs a workflow on the first runtime that can run its engine, Podman before Docker. Under **Container runtimes** in the editor you can restrict the workflow to the runtimes it works with, for example a Nextflow workflow that needs Docker-only options, or one that needs rootless Podman.

* **Nothing selected** (default): any runtime the engine supports, Podman first. Two runs of the workflow may then use different runtimes; select one to keep runs comparable.
* **Runtimes you cannot select:** one the engine cannot run at all is disabled (`wslc` runs only plain `Container` workflows). Snakemake runs on Podman only on some Linux hosts, so it is marked "only on some hosts": choose Docker if it must work everywhere.
* **Availability:** the editor marks which runtimes the connected workers offer. Any one of the selected runtimes is enough, and selecting nothing is the same as selecting everything. You may select runtimes that are not offered where you edit, the workflow may run elsewhere; the editor warns only when none of the selected runtimes is offered. Saving works, but a run is refused at start if no worker has one of the selected runtimes ("This workflow needs Docker. Available for Nextflow: Podman.").
* **Which runtime ran:** the run log starts with a line naming the chosen runtime, why, and the skipped ones; the run panel shows it too.
* The list is part of an exported workflow.

## Exporting and importing a workflow

**Export** (button on the workflow page, any role that can see the workflow) saves the workflow as `<workflow name>.macworp-wf-integration.json` (characters that file systems reject become `_`); **Import** (workflow list) creates a new, private workflow from such a file, owned by the importer. The file is JSON, the same shape as the stored configuration:

```json
{
  "format_version": 1,
  "name": "My pipeline",
  "description": "Markdown",
  "configuration": { "engine": "Nextflow", "source": { "Remote": { "url": "...", "version": "v1.0", "script": null } }, "...": "..." }
}
```

What is **not** in the file: id, owner, shares, runs, the folder of a local workflow (the importer picks it; the script path inside the folder stays) and `Path` parameter defaults that are absolute or leave the project. Pin remote workflows to a tag or commit before exporting, an unpinned branch exports as it is.

Import treats the file as untrusted: at most 256 KiB, `format_version` must be `1`, unknown keys at the top level and in `configuration` are rejected, and the same checks as in the editor apply (parameter and engine option names, image rules, script paths inside the workflow, engine and source combination). A local source is only accepted from users who may create local workflows. Nothing in the file is run or fetched while importing.

## Contact for questions

Enter a contact name (person or institute, optional) and an e-mail address in the editor. Users see them in the start dialog with a mail link, so they know whom to ask. MAcWorP never sends mail to the address. It is personal data shown to everyone who can see the workflow and part of the exported file: prefer a functional address of your group or institute. The address must be one plain address (`name@domain.tld`, no display name, ASCII domain). Exports and imports keep both fields.

## Copying a workflow

**Copy** (workflow page, any role that can see the workflow, so shared and public workflows too) creates your own private, editable workflow named `<name> (copy)`: the whole configuration, no shares, no link to the original. On a server a local workflow is copied without its files (the copy gets the placeholder location, upload the archive again); on the desktop the folder is kept.

## Publishing in the workflow hub

The workflow hub is a catalog of remote and nf-core workflows that users install as their own private workflow (the sidebar entry "Workflow hub", shown when the server has a hub). To list yours, send a pull request to the hub repository with one `entries/<id>.json` file. The file is an exported workflow (see above) plus `title`, `summary`, `tags`, `license` and `maintainers`. Start from `hub_template/` in this repository: its README explains the steps, `entry.schema.json` describes the file and `macworp-hub-validate check <hub directory>` runs the same rules as the hub's CI and the app.

Entries must: use a remote or nf-core source pinned to a tag or commit (no branch), use no image build, `no_image_pull` or `host_images`, and carry a license and a real contact e-mail (not `example.com` and similar). The e-mail is public in the hub repository and its history. Installing copies your settings; the user then runs your code at the pinned version, so pin the commit you reviewed. Details and the trust model: [ADR 0009](https://github.com/cubimedrub/macworp/blob/dev/docs/adr/0009-workflow-hub.md).
