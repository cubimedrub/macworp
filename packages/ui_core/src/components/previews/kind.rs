use crate::components::plotly::PlotlyVersion;

/// How a previewable file is shown, decided by its file name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewKind {
    /// Raster image (`.png .jpg .jpeg .gif .webp .bmp`)
    Image,
    /// Vector image (`.svg`)
    Svg,
    /// HTML report (`.html .htm`), shown in a sandboxed frame
    Html,
    /// PDF document (`.pdf`)
    Pdf,
    /// Plain text (`.txt`)
    Text,
    /// Delimited text table (`.csv .tsv`)
    Table,
    /// Spreadsheet with several sheets (`.xlsx .ods`)
    Spreadsheet,
    /// Plotly chart definition (`.plotly.json`, `.plotly2.json`, `.plotly3.json`,
    /// `.plotly4.json`), drawn with the Plotly.js version the name asks for
    Plotly(PlotlyVersion),
    /// Folder of Plotly plot files whose sidecar asks for the multi viewer
    /// (`macworp_core::paths::MULTI_PLOT_VIEWER`), one plot at a time chosen from a drop-down.
    /// Never the result of [`PreviewKind::from_file_name`]: it belongs to a folder.
    MultiPlot,
}

impl PreviewKind {
    /// The viewer a folder asks for in its sidecar, `None` for a viewer this version does not
    /// know (the folder then only shows in the file browser).
    ///
    /// # Arguments
    /// * `viewer` - The `viewer` value of the folder's sidecar
    pub fn from_directory_viewer(viewer: &str) -> Option<Self> {
        match viewer {
            macworp_core::paths::MULTI_PLOT_VIEWER => Some(Self::MultiPlot),
            _ => None,
        }
    }

    /// The viewer for a file name, `None` if no viewer knows the file (it then only shows in
    /// the file browser). Case-insensitive; `.plotly.json` is checked before the
    /// last extension, so other `.json` files have no preview. Editor leftovers are never
    /// previewed even with a valid extension, see `macworp_core::paths::is_editor_leftover_name`.
    ///
    /// # Arguments
    /// * `name` - File name, not a path
    pub fn from_file_name(name: &str) -> Option<Self> {
        if macworp_core::paths::is_editor_leftover_name(name) {
            return None;
        }
        let name = name.to_ascii_lowercase();
        if let Some(version) = PlotlyVersion::from_file_name(&name) {
            return Some(Self::Plotly(version));
        }
        Some(match name.rsplit_once('.')?.1 {
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" => Self::Image,
            "svg" => Self::Svg,
            "html" | "htm" => Self::Html,
            "pdf" => Self::Pdf,
            "txt" => Self::Text,
            "csv" | "tsv" => Self::Table,
            "xlsx" | "ods" => Self::Spreadsheet,
            _ => return None,
        })
    }

    /// Short name for badges.
    pub fn label(self) -> &'static str {
        match self {
            Self::Image => "Image",
            Self::Svg => "SVG",
            Self::Html => "HTML",
            Self::Pdf => "PDF",
            Self::Text => "Text",
            Self::Table => "Table",
            Self::Spreadsheet => "Spreadsheet",
            Self::Plotly(_) => "Plot",
            Self::MultiPlot => "Plots",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every extension maps to its viewer, case does not matter.
    #[test]
    fn extensions_select_the_viewer() {
        let cases = [
            ("a.png", PreviewKind::Image),
            ("a.JPEG", PreviewKind::Image),
            ("a.webp", PreviewKind::Image),
            ("a.svg", PreviewKind::Svg),
            ("report.html", PreviewKind::Html),
            ("report.HTM", PreviewKind::Html),
            ("a.pdf", PreviewKind::Pdf),
            ("notes.txt", PreviewKind::Text),
            ("a.csv", PreviewKind::Table),
            ("a.tsv", PreviewKind::Table),
            ("a.xlsx", PreviewKind::Spreadsheet),
            ("a.ODS", PreviewKind::Spreadsheet),
            ("curve.plotly.json", PreviewKind::Plotly(PlotlyVersion::V2)),
            ("curve.PLOTLY.JSON", PreviewKind::Plotly(PlotlyVersion::V2)),
            ("curve.plotly2.json", PreviewKind::Plotly(PlotlyVersion::V2)),
            ("curve.plotly3.json", PreviewKind::Plotly(PlotlyVersion::V3)),
            ("curve.PLOTLY4.json", PreviewKind::Plotly(PlotlyVersion::V4)),
            (
                "fig06_barplot_MS1_TIC_quartiles.plotly4.json",
                PreviewKind::Plotly(PlotlyVersion::V4),
            ),
        ];
        for (name, kind) in cases {
            assert_eq!(PreviewKind::from_file_name(name), Some(kind), "{name}");
        }
    }

    /// Files without a viewer get no preview.
    #[test]
    fn unknown_files_have_no_preview() {
        for name in [
            "data.json",
            "a.fastq.gz",
            "README",
            "a.mmdata",
            "a.png.bak",
            "curve.plotly5.json",
            "~$book.xlsx",
            "~$BOOK.XLSX",
            ".~lock.book.ods#",
            "._book.xlsx",
            "._plot.png",
        ] {
            assert_eq!(PreviewKind::from_file_name(name), None, "{name}");
        }
    }

    /// Only the known viewer names select a folder viewer.
    #[test]
    fn folder_viewers() {
        assert_eq!(
            PreviewKind::from_directory_viewer("multi-plot"),
            Some(PreviewKind::MultiPlot)
        );
        for viewer in ["", "Multi-Plot", "multi", "gallery"] {
            assert_eq!(PreviewKind::from_directory_viewer(viewer), None, "{viewer}");
        }
    }
}
