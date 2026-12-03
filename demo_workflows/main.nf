#!/usr/bin/env nextflow

// Protein statistics demo: checks the FASTA file, then writes the result files that the
// project's Preview section can show (tables, images, plots, report).

nextflow.enable.dsl = 2

params.fasta = ""
params.resultsFolder = "results"
params.missedCleavages = 1

process check_fasta {
    container 'macworp-demo/protein-stats:1'

    input:
    path fasta

    output:
    path fasta

    script:
    """
    protein_stats --check ${fasta}
    """
}

process protein_stats {
    container 'macworp-demo/protein-stats:1'

    input:
    path fasta
    val missedCleavages

    output:
    path 'out/*', arity: '1..*'

    script:
    """
    protein_stats --fasta ${fasta} --out out --missed-cleavages ${missedCleavages}
    """
}

workflow {
    main:
    checked = check_fasta(file(params.fasta, checkIfExists: true))
    files = protein_stats(checked, params.missedCleavages)

    publish:
    results = files.flatten()
}

// The files come from `out/`; `file >> file.name` publishes each one directly into the output
// folder under its own name (a plain `path { file -> file.name }` is a directory name and would
// give `results/<file name>/out/<file name>`). Workflow outputs need Nextflow 25.10 or newer.
output {
    results {
        path { file -> file >> file.name }
        mode 'copy'
    }
}
