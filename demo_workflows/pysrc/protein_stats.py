#!/usr/bin/env python3
"""Protein statistics demo for MAcWorP.

Reads a protein FASTA file (pyteomics), computes length, molecular weight, isoelectric point,
GRAVY, amino-acid composition and a tryptic digest (pyteomics, pandas) and writes them, drawn
with plotly, in many file formats, one per result viewer of the project's Preview section.

    protein_stats --fasta proteins.fasta --out results [--missed-cleavages 1] [--min-length 0]
    protein_stats --check proteins.fasta      # count records, exit 1 if none
    protein_stats --selftest
"""

import argparse
import io
import json
import sys
from pathlib import Path

import pandas as pd
import plotly.graph_objects as go
from PIL import Image
from plotly.offline import get_plotlyjs_version
from pyteomics import electrochem, fasta, mass, parser

AMINO_ACIDS = list("ACDEFGHIKLMNPQRSTVWY")

# Colours of the RUB design (accent fills)
BLUE, LIGHT_BLUE, ORANGE, GREEN = "#003560", "#66B3FB", "#FF7C5F", "#37DE6F"


def plotly_suffix():
    """File suffix that tells MAcWorP which Plotly.js major version draws the file: the major
    version of the Plotly.js bundled with the installed `plotly` package."""
    major = int(get_plotlyjs_version().split(".")[0])
    return ".plotly.json" if major <= 2 else f".plotly{major}.json"


def digest(proteins, missed_cleavages, min_peptide_length):
    """Tryptic digest of every protein (pyteomics `parser.cleave` with the ExPASy trypsin rule,
    no cut before proline): one row per distinct peptide with its length, mass and pI."""
    rows = []
    for protein in proteins.itertuples():
        peptides = parser.cleave(
            protein.sequence,
            parser.expasy_rules["trypsin"],
            missed_cleavages=missed_cleavages,
            min_length=min_peptide_length,
        )
        for peptide in sorted(peptides):
            rows.append(
                {
                    "protein": protein.id,
                    "peptide": peptide,
                    "length": len(peptide),
                    "mass_da": round(
                        mass.calculate_mass(sequence=peptide, average=False), 4
                    ),
                    "isoelectric_point": round(electrochem.pI(peptide), 2),
                }
            )
    return pd.DataFrame(
        rows, columns=["protein", "peptide", "length", "mass_da", "isoelectric_point"]
    )


def read_proteins(path):
    """Read a FASTA file into a DataFrame with the columns id, name, sequence. UniProt headers
    are split by pyteomics (`sp|P01308|INS_HUMAN Insulin OS=...`); other headers keep their first
    word as id and the rest as name."""
    rows = []
    for description, sequence in fasta.read(str(path)):
        parsed = (
            fasta.parse(description, flavor="uniprot") if "|" in description else {}
        )
        identifier = parsed.get("id") or description.split()[0]
        name = parsed.get("name") or description.partition(" ")[2] or identifier
        rows.append({"id": identifier, "name": name, "sequence": sequence.upper()})
    return pd.DataFrame(rows, columns=["id", "name", "sequence"])


def analyse(proteins, min_length):
    """Statistics per protein. Sequences with non-standard letters (X, U, B, ...) are skipped
    because the mass and charge models of pyteomics need the 20 standard residues."""
    valid = proteins["sequence"].map(lambda s: bool(s) and set(s) <= set(AMINO_ACIDS))
    proteins = proteins[
        valid & (proteins["sequence"].str.len() >= min_length)
    ].reset_index(drop=True)
    stats = pd.DataFrame(
        {
            "id": proteins["id"],
            "name": proteins["name"],
            "length": proteins["sequence"].str.len(),
            "mass_da": proteins["sequence"]
            .map(lambda s: mass.calculate_mass(sequence=s, average=True))
            .round(2),
            "isoelectric_point": proteins["sequence"].map(electrochem.pI).round(2),
            "gravy": proteins["sequence"].map(electrochem.gravy).round(3),
        }
    )
    counts = (
        pd.DataFrame(
            [
                parser.amino_acid_composition(s, show_unmodified_termini=False)
                for s in proteins["sequence"]
            ]
        )
        .reindex(columns=AMINO_ACIDS)
        .fillna(0)
    )
    composition = counts.div(counts.sum(axis=1), axis=0).mul(100).round(2)
    composition.insert(0, "id", proteins["id"])
    return proteins, stats, composition


# ----------------------------------------------------------------------------- tables


def write_tables(stats, composition, peptides, out):
    peptides.to_csv(out / "peptides.csv", index=False)
    stats.to_csv(out / "protein_stats.csv", index=False)
    stats.to_csv(out / "protein_stats.tsv", index=False, sep="\t")
    for name, engine in (("composition.xlsx", "openpyxl"), ("composition.ods", "odf")):
        with pd.ExcelWriter(out / name, engine=engine) as writer:
            stats.to_excel(writer, sheet_name="Stats", index=False)
            composition.to_excel(writer, sheet_name="Composition", index=False)
            peptides.to_excel(writer, sheet_name="Peptides", index=False)


def write_summary(stats, missed_cleavages, out):
    longest = stats.loc[stats["length"].idxmax()]
    lines = [
        "Protein statistics",
        "==================",
        f"Proteins:            {len(stats)}",
        f"Missed cleavages:   {missed_cleavages}",
        f"Tryptic peptides:    {stats['peptides'].sum()}",
        f"Total residues:      {stats['length'].sum()}",
        f"Longest:             {longest['id']} ({longest['length']} aa)",
        f"Mean length:         {stats['length'].mean():.1f} aa",
        f"Mean GRAVY:          {stats['gravy'].mean():.3f}",
        "",
        stats.to_string(index=False),
    ]
    (out / "summary.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")


# ----------------------------------------------------------------------------- figures


def composition_figure(mean, shown):
    """Mean composition as a bar chart with the first `shown` bars drawn (all when `shown` is
    the number of amino acids)."""
    fig = go.Figure(
        go.Bar(
            x=mean.index[:shown].tolist(),
            y=mean.values[:shown].tolist(),
            marker_color=ORANGE,
        )
    )
    fig.update_layout(
        title="Mean amino-acid composition",
        yaxis_title="percent",
        template="plotly_white",
        width=480,
        height=280,
    )
    fig.update_xaxes(range=[-0.5, len(mean) - 0.5])
    fig.update_yaxes(range=[0, float(mean.max()) * 1.1])
    return fig


def picture(fig, fmt):
    """Static image of a figure (kaleido renders it with the browser in the image)."""
    return Image.open(io.BytesIO(fig.to_image(format=fmt))).convert("RGB")


def write_images(stats, composition, out):
    histogram = go.Figure(
        go.Histogram(x=stats["length"].tolist(), marker_color=LIGHT_BLUE, nbinsx=12)
    )
    histogram.update_layout(
        title="Protein lengths", xaxis_title="length (residues)", yaxis_title="proteins",
        template="plotly_white", width=480, height=280,
    )  # fmt: skip
    (out / "length_histogram.png").write_bytes(histogram.to_image(format="png"))

    heat = go.Figure(
        go.Heatmap(
            z=composition[AMINO_ACIDS].values.tolist(),
            x=AMINO_ACIDS,
            y=composition["id"].tolist(),
            colorscale="Viridis",
            colorbar_title="percent",
        )
    )
    heat.update_layout(
        title="Composition per protein", template="plotly_white", width=560, height=480
    )
    heat.update_yaxes(autorange="reversed", type="category")
    heat_picture = picture(heat, "png")
    heat_picture.save(out / "composition.bmp")
    heat_picture.save(out / "composition.jpg", quality=90)
    heat_picture.save(out / "composition.webp", quality=90)

    mean = composition[AMINO_ACIDS].mean()
    frames = [
        picture(composition_figure(mean, n), "png") for n in range(2, len(mean) + 1, 2)
    ]
    frames[0].save(
        out / "composition.gif",
        save_all=True,
        append_images=frames[1:],
        duration=500,
        loop=0,
    )


INTERACTIVE_SCRIPT = """<script type="text/javascript"><![CDATA[
const ns = 'http://www.w3.org/2000/svg';
const svg = document.documentElement;
const tips = TIPS;
const tip = document.createElementNS(ns, 'text');
tip.setAttribute('x', '10'); tip.setAttribute('y', '14'); tip.textContent = 'hover a bar';
svg.appendChild(tip);
document.querySelectorAll('.trace.bars .point').forEach((bar, i) => {
  bar.addEventListener('mouseover', () => { tip.textContent = tips[i]; });
});
// A sandboxed frame must not reach the app; the result is shown at the bottom.
const probe = document.createElementNS(ns, 'text');
probe.setAttribute('x', '10'); probe.setAttribute('y', '30'); probe.setAttribute('font-size', '9');
try { probe.textContent = 'parent access: ' + (parent.document ? 'ALLOWED (bad)' : 'no'); }
catch (e) { probe.textContent = 'parent access blocked (' + e.name + ')'; }
svg.appendChild(probe);
]]></script>"""


def write_svgs(stats, composition, out):
    mean = composition[AMINO_ACIDS].mean()
    (out / "composition.svg").write_bytes(
        composition_figure(mean, len(mean)).to_image(format="svg")
    )

    fig = go.Figure(
        go.Bar(x=stats["id"].tolist(), y=stats["gravy"].tolist(), marker_color=ORANGE)
    )
    fig.update_layout(
        title="GRAVY per protein (hover a bar)", yaxis_title="GRAVY", template="plotly_white", width=640, height=340,
        margin={"t": 60},
    )  # fmt: skip
    tips = [
        f"{r.id}: GRAVY {r.gravy}, {r.length} aa, {r.peptides} peptides"
        for r in stats.itertuples()
    ]
    svg = fig.to_image(format="svg").decode("utf-8")
    script = INTERACTIVE_SCRIPT.replace("TIPS", json.dumps(tips))
    (out / "gravy.interactive.svg").write_text(
        svg.replace("</svg>", script + "</svg>"), encoding="utf-8"
    )


HTML_PAGE = """<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><title>Protein statistics</title>
<style>
body {{ font-family: sans-serif; margin: 1rem; color: #003560; }}
table {{ border-collapse: collapse; }} th, td {{ border: 1px solid #99a; padding: .25rem .6rem; text-align: right; }}
th {{ background: #66B3FB; cursor: pointer; }} td:nth-child(1), td:nth-child(2) {{ text-align: left; }}
</style></head><body>
<h1>Protein statistics</h1>
<p>{count} proteins. Click a header to sort. Visits on this page: <b id="visits">?</b>
(kept in <code>localStorage</code>; sandboxed frames get an in-memory replacement).</p>
{table}
{plot}
<script>
const body = document.querySelector('#t tbody');
document.querySelectorAll('#t th').forEach((th, column) => th.addEventListener('click', () => {{
  const dir = th.dataset.dir === 'asc' ? -1 : 1; th.dataset.dir = dir === 1 ? 'asc' : 'desc';
  const rows = [...body.rows].sort((a, b) => {{
    const x = a.cells[column].textContent, y = b.cells[column].textContent;
    return (isNaN(x) || isNaN(y) ? x.localeCompare(y) : x - y) * dir;
  }});
  rows.forEach(r => body.appendChild(r));
}}));
const n = Number(localStorage.getItem('visits') || 0) + 1;
localStorage.setItem('visits', n);
document.getElementById('visits').textContent = n;
</script></body></html>
"""


def write_documents(stats, out):
    """The HTML report embeds Plotly.js (several MB, like a MultiQC report) with an interactive
    scatter plot; the PDF is a table rendered by Plotly."""
    scatter = go.Figure(
        go.Scatter(
            x=stats["length"].tolist(),
            y=stats["mass_da"].tolist(),
            text=stats["id"].tolist(),
            mode="markers+text",
        )
    )
    scatter.update_layout(
        title="Length vs molecular weight", xaxis_title="residues", yaxis_title="Da"
    )
    (out / "report.html").write_text(
        HTML_PAGE.format(
            count=len(stats),
            table=stats.to_html(index=False, table_id="t", border=0),
            plot=scatter.to_html(full_html=False, include_plotlyjs=True),
        ),
        encoding="utf-8",
    )
    columns = [c for c in stats.columns if c != "name"]
    table = go.Figure(
        go.Table(
            header={"values": columns, "fill_color": LIGHT_BLUE, "align": "left"},
            cells={
                "values": [stats[c].astype(str).tolist() for c in columns],
                "align": "left",
            },
        )
    )
    table.update_layout(
        title="Protein statistics", width=700, height=120 + 30 * len(stats)
    )
    (out / "report.pdf").write_bytes(table.to_image(format="pdf"))


# ----------------------------------------------------------------------------- plotly


def write_plotly(stats, peptides, out):
    """Plotly figures as JSON. Lists, not numpy arrays, so the file has plain numbers that every
    Plotly.js version reads (plotly.py 6+ would write binary-encoded arrays)."""
    suffix = plotly_suffix()

    def save(fig, name):
        fig.write_json(out / f"{name}{suffix}")

    gravy_fig = go.Figure(
        go.Bar(
            x=stats["id"].tolist(),
            y=stats["gravy"].tolist(),
            text=stats["name"].tolist(),
            marker_color=ORANGE,
        )
    )
    gravy_fig.update_layout(title="GRAVY (Kyte-Doolittle): above 0 hydrophobic")
    save(gravy_fig, "gravy")

    scatter = go.Figure(
        go.Scatter(
            x=stats["length"].tolist(),
            y=stats["peptides"].tolist(),
            text=stats["id"].tolist(),
            mode="markers+text",
            textposition="top center",
            marker_color=BLUE,
        )
    )
    scatter.update_layout(
        title="Tryptic peptides vs length",
        xaxis_title="residues",
        yaxis_title="peptides",
    )
    save(scatter, "peptides_vs_length")

    folder = out / "digest"
    folder.mkdir(exist_ok=True)
    for protein, group in peptides.groupby("protein"):
        fig = go.Figure(
            go.Histogram(x=group["mass_da"].tolist(), marker_color=LIGHT_BLUE)
        )
        fig.update_layout(
            title=f"{protein}: tryptic peptide masses ({len(group)} peptides)",
            xaxis_title="monoisotopic mass (Da)",
            yaxis_title="peptides",
        )
        fig.write_json(folder / f"{protein}{suffix}")
    (out / "digest.mmdata").write_text(
        json.dumps(
            {
                "viewer": "multi-plot",
                "header": "Tryptic peptide masses",
                "description": "One plot per protein, choose it in the list",
            }
        ),
        encoding="utf-8",
    )


def write_composition_plotly(composition, out):
    mean = composition[AMINO_ACIDS].mean().round(3)
    fig = go.Figure(
        go.Bar(x=mean.index.tolist(), y=mean.tolist(), marker_color=LIGHT_BLUE)
    )
    fig.update_layout(title="Mean amino-acid composition (%)", yaxis_title="percent")
    fig.write_json(out / f"composition{plotly_suffix()}")


def write_plotly_versions(stats, out):
    """Writes one plain bar chart under the file names of Plotly.js 2 (`.plotly.json`) and
    Plotly.js 3 (`.plotly3.json`), so the viewers of those majors are covered whatever plotly
    version the image has. The figure uses only lists and a bar trace, which every Plotly.js
    major reads; the suffix alone selects the viewer.

    Arguments:
        stats: table of protein statistics (columns `id`, `length`).
        out: output directory.
    """
    fig = go.Figure(
        go.Bar(
            x=stats["id"].tolist(),
            y=stats["length"].tolist(),
            marker_color=BLUE,
        )
    )
    fig.update_layout(title="Protein length", yaxis_title="residues")
    fig.write_json(out / "length_v2.plotly.json")
    fig.write_json(out / "length_v3.plotly3.json")


def write_sidecars(out):
    labels = {
        "composition.jpg": (
            "Composition heat map",
            "Rows: proteins, columns: amino acids (JPEG)",
        ),
        "composition.webp": (
            "Composition heat map",
            "Rows: proteins, columns: amino acids (WebP)",
        ),
        "length_v2.plotly.json": (
            "Protein length, Plotly.js 2",
            "Shown by the Plotly 2 viewer (.plotly.json)",
        ),
        "length_v3.plotly3.json": (
            "Protein length, Plotly.js 3",
            "Shown by the Plotly 3 viewer (.plotly3.json)",
        ),
        "length_histogram.png": ("Length histogram", "Proteins per length range (PNG)"),
        "composition.bmp": (
            "Composition heat map",
            "Rows: proteins, columns: amino acids (BMP)",
        ),
        "composition.gif": (
            "Composition, animated",
            "Bars appear one after the other (GIF)",
        ),
        "composition.xlsx": (
            "Composition workbook",
            "Sheets Stats and Composition (XLSX)",
        ),
        "composition.ods": (
            "Composition workbook",
            "Sheets Stats and Composition (ODS)",
        ),
        "composition.svg": ("Composition", "Static SVG shown as an image"),
        "gravy.interactive.svg": (
            "GRAVY per protein",
            "Interactive SVG: hover the bars",
        ),
        "report.pdf": ("PDF report", "Statistics table"),
    }
    for name, (header, description) in labels.items():
        (out / f"{name}.mmdata").write_text(
            json.dumps({"header": header, "description": description}), encoding="utf-8"
        )


# ----------------------------------------------------------------------------- entry points


def selftest():
    """Checks of the digest and of the pyteomics values the statistics build on."""
    assert parser.cleave("AAKGGRCC", parser.expasy_rules["trypsin"]) == {
        "AAK",
        "GGR",
        "CC",
    }
    assert abs(electrochem.gravy("AIL") - (1.8 + 4.5 + 3.8) / 3) < 1e-9
    assert 9.5 < electrochem.pI("KKKKK") < 11.5
    assert abs(mass.calculate_mass(sequence="G", average=True) - 75.067) < 0.01
    print("selftest ok")


def main():
    parser_ = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser_.add_argument("--fasta", help="protein FASTA file")
    parser_.add_argument(
        "--out", default="results", help="output directory (default: results)"
    )
    parser_.add_argument(
        "--missed-cleavages",
        type=int,
        default=1,
        help="missed trypsin cleavages (default: 1)",
    )
    parser_.add_argument(
        "--min-peptide-length",
        type=int,
        default=6,
        help="shortest peptide to count (default: 6)",
    )
    parser_.add_argument(
        "--min-length", type=int, default=0, help="skip shorter proteins"
    )
    parser_.add_argument("--check", metavar="FASTA", help="count the records and exit")
    parser_.add_argument("--selftest", action="store_true")
    args = parser_.parse_args()

    if args.selftest:
        selftest()
        return 0
    if args.check:
        count = len(read_proteins(args.check))
        print(f"{count} records")
        return 0 if count else 1
    if not args.fasta:
        parser_.error("--fasta is required")
    if args.missed_cleavages < 0:
        parser_.error("--missed-cleavages must not be negative")

    proteins, stats, composition = analyse(read_proteins(args.fasta), args.min_length)
    if stats.empty:
        print("Error: no protein left to analyse", file=sys.stderr)
        return 1
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    peptides = digest(proteins, args.missed_cleavages, args.min_peptide_length)
    stats["peptides"] = (
        stats["id"].map(peptides["protein"].value_counts()).fillna(0).astype(int)
    )
    write_summary(stats, args.missed_cleavages, out)
    write_tables(stats, composition, peptides, out)
    write_images(stats, composition, out)
    write_svgs(stats, composition, out)
    write_documents(stats, out)
    write_plotly(stats, peptides, out)
    write_composition_plotly(composition, out)
    write_plotly_versions(stats, out)
    write_sidecars(out)
    print(f"{len(stats)} proteins analysed, results in {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
