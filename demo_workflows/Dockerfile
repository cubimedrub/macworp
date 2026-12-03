# Tool image of the demo workflows: protein_stats.py with pandas, pyteomics and plotly as
# `protein_stats`. Chromium is there for kaleido, which plotly uses to export PNG, SVG and PDF.
# No ENTRYPOINT, so Nextflow, Snakemake and CWL can run their own commands in it.
#
# The worker builds this file (ADR 0007), but only once it is mapped to an image name in the
# workflow editor: map `Dockerfile` to `macworp-demo/protein-stats:1`, the name that main.nf,
# Snakefile and main.cwl use. Build context is this folder, see .dockerignore.
FROM python:3.13-slim
RUN apt-get update && apt-get install -y --no-install-recommends chromium \
    && rm -rf /var/lib/apt/lists/*
ENV BROWSER_PATH=/usr/bin/chromium
COPY pysrc/requirements.txt /tmp/requirements.txt
RUN pip install --no-cache-dir -r /tmp/requirements.txt && rm /tmp/requirements.txt
COPY pysrc/protein_stats.py /usr/local/bin/protein_stats
RUN chmod 0755 /usr/local/bin/protein_stats
