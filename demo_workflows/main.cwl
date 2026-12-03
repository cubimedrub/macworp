cwlVersion: v1.2
class: CommandLineTool
# Protein statistics demo: writes the result files that the project's Preview section can show.
requirements:
  DockerRequirement:
    dockerPull: macworp-demo/protein-stats:1
  ResourceRequirement:
    ramMin: 128
    coresMin: 1
baseCommand: protein_stats
arguments:
  - prefix: --out
    valueFrom: results
inputs:
  fasta:
    type: File
    inputBinding:
      prefix: --fasta
  missedCleavages:
    type: int
    default: 1
    inputBinding:
      prefix: --missed-cleavages
outputs:
  results:
    type: Directory
    outputBinding:
      glob: results
