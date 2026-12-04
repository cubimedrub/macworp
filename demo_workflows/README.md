# Demo workflows: protein statistics

One analysis in three engines (Nextflow, Snakemake, CWL) that share this folder. Each reads a protein FASTA file with pyteomics and writes statistics (length, molecular weight, isoelectric point, GRAVY, amino-acid composition, tryptic digest with peptide counts) in one file format per result viewer of the project's Preview section, so the demos double as test data for the viewers (`docs/manual-testing.md`, "Demo workflows").

| Path | What |
| :--- | :--- |
| `main.nf`, `nextflow.config`, `nextflow_schema.json` | Nextflow: two tasks (`check_fasta`, `protein_stats`); publishes with workflow outputs, so Nextflow 25.10 or newer (not 24.x) |
| `Snakefile`, `workflow/schemas/config.schema.yaml` | Snakemake: one rule with `container: docker://macworp-demo/protein-stats:1`; validates its config against the schema |
| `main.cwl` | CWL: `CommandLineTool` with `DockerRequirement`; the output folder is called `results` below the output directory |
| `Dockerfile` | Tool image, built by the worker, see below |
| `pysrc/` | `protein_stats.py` and the pinned `requirements.txt`: pyteomics reads the FASTA and computes mass and pI, pandas holds every table and writes CSV/TSV/XLSX/ODS, plotly draws every plot (interactive JSON, and PNG/SVG/PDF through kaleido, which needs the Chromium in the image; GIF, BMP, JPEG and WebP are converted from PNG with Pillow) |
| `data/proteins.fasta` | 12 reviewed proteins from UniProtKB/Swiss-Prot (insulin, GFP, lysozyme, haemoglobin, p53, ...), [CC BY 4.0](https://www.uniprot.org/help/license) |

A single-image (`Container`) variant is not part of the demos: that engine runs a ready image and has no build step.

## Register the workflows

Create a project and copy `data/proteins.fasta` into it. Create three workflows (workflow list, New), all with the source **Local**, location = the absolute path of this folder (`demo_workflows`):

| Workflow | Engine | Script | Parameters |
| :--- | :--- | :--- | :--- |
| Protein statistics (Nextflow) | Nextflow | `main.nf` | "Import from schema": `fasta`, `missedCleavages` (default 1), `resultsFolder` (default `results`) in three groups; the Nextflow parameter is `--missedCleavages` |
| Protein statistics (Snakemake) | Snakemake | `Snakefile` | "Import from schema": the same three parameters from the Snakemake schema |
| Protein statistics (CWL) | CWL | `main.cwl` | "Import from schema": `fasta` (Path), `missedCleavages` |

### Map the Dockerfile to the image name (required)

All three workflows start the tool image `macworp-demo/protein-stats:1`, which exists nowhere until the worker builds it. **Every workflow needs the mapping**, otherwise the engines do not find the image (Toil tries to pull it and aborts, Snakemake's Apptainer looks it up on Docker Hub, Nextflow's task fails with `pull access denied`):

1. Save the workflow first (the editor reads the saved folder).
2. In the image section of the editor, the list of build files shows `Dockerfile`; enter `macworp-demo/protein-stats:1` as its image name (exactly this string, it is written in `main.nf`, `Snakefile` and `main.cwl`) and save.
3. The first run builds the image (about 1.5 GB, a few minutes, shown in the run log); later runs reuse it as long as `Dockerfile` and `pysrc/` are unchanged.

A `make` or `docker build` by hand does not replace the mapping: the name `macworp-demo/protein-stats:1` is the one the worker builds, and an image of that name from elsewhere is not used by Toil (no `--no-prepull`) or Snakemake (no cache seeding). The name has to follow the app's rule (`<prefix>/<name>:<version>`, no `latest`).

`--missed-cleavages` of the script must not be negative; `--min-length` (shortest protein) and `--min-peptide-length` (default 6) exist on the script only. Make sure the engine images exist first (`make engine-images-default`).

## Result files

| Viewer | Files |
| :--- | :--- |
| text | `summary.txt` |
| table | `protein_stats.csv`, `protein_stats.tsv`, `peptides.csv` (several hundred rows: paging and sorting) |
| spreadsheet | `composition.xlsx`, `composition.ods` (sheets `Stats`, `Composition`, `Peptides`) |
| image | `length_histogram.png`, `composition.bmp`, `composition.jpg`, `composition.webp`, `composition.gif` (animated) |
| SVG | `composition.svg`, `gravy.interactive.svg` (hover tooltip, reports whether the sandbox blocks `parent`) |
| HTML | `report.html` (sortable table, counter in `localStorage`) |
| PDF | `report.pdf` |
| Plotly | `composition`, `gravy`, `peptides_vs_length`, with the suffix of the installed plotly's Plotly.js major (`.plotly4.json` for plotly 7.x), plus `length_v2.plotly.json` (Plotly.js 2) and `length_v3.plotly3.json` (Plotly.js 3), so the 2, 3 and installed-major viewers are all covered |
| multi viewer | folder `digest/` (peptide mass histogram per protein) + sidecar `digest.mmdata` |


## Edit the script

`make demo-venv` creates `.venv` with the pinned dependencies (the environment is `.venv` in the repository root, not in this folder: everything here belongs to the workflow). `ty.toml` in the repository root points the `ty` type checker at it, so imports such as `pyteomics` resolve; other editors need the interpreter set to `demo_workflows/.venv`. PNG, SVG and PDF export also need a Chrome or Chromium on the machine (kaleido), the image has one.

## Run the tool without an engine

```bash
python3 -I pysrc/protein_stats.py --fasta data/proteins.fasta --out /tmp/protein-demo   # needs the packages of `make demo-venv`; PNG/SVG/PDF also a Chrome
```
