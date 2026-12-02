use std::{cmp::Ordering, io::Cursor, path::Path};

use calamine::{Data, Ods, Reader, Xlsx};
use macworp_core::responses::{TableCell, TablePage};

use super::errors::Error;

/// Largest table file the viewer parses (sorting and the row count need the whole file).
pub const MAX_TABLE_BYTES: usize = 50 * 1024 * 1024;

/// Most rows one page may hold.
pub const MAX_PAGE_ROWS: usize = 1000;

/// Largest size all entries of a spreadsheet archive may unpack to; a small archive can claim far
/// more (zip bomb), and the reader holds the unpacked sheets in memory.
pub const MAX_UNPACKED_BYTES: usize = 256 * 1024 * 1024;

/// File format of a table file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableFormat {
    /// Delimited text with this field separator (`.csv`, `.tsv`)
    Delimited(u8),
    /// Excel workbook (`.xlsx`, `.xlsm`)
    Xlsx,
    /// OpenDocument spreadsheet (`.ods`)
    Ods,
}

impl TableFormat {
    /// Format of a table file, by extension (case-insensitive).
    ///
    /// # Arguments
    /// * `path` - File name or path
    pub fn of(path: &Path) -> Result<TableFormat, Error> {
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        match extension.as_str() {
            "csv" => Ok(Self::Delimited(b',')),
            "tsv" => Ok(Self::Delimited(b'\t')),
            "xlsx" | "xlsm" => Ok(Self::Xlsx),
            "ods" => Ok(Self::Ods),
            _ => Err(Error::UnsupportedTableFormat(extension)),
        }
    }

    /// Whether the format holds several sheets.
    pub fn is_spreadsheet(self) -> bool {
        !matches!(self, Self::Delimited(_))
    }
}

/// A parsed table: a header and rows with one cell per column.
#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    /// Column names
    pub columns: Vec<String>,
    /// Rows, each as long as `columns`
    pub rows: Vec<Vec<TableCell>>,
}

impl Table {
    /// Parses delimited text. The first record is the header; ragged rows are padded, a row
    /// wider than the header adds generated columns. Invalid UTF-8 is replaced, a BOM dropped.
    /// Whole numbers and floats that print back exactly as written become numbers (so `007` and
    /// `1.50` stay text), `true`/`false` become booleans, empty cells are empty.
    ///
    /// # Arguments
    /// * `bytes` - File content
    /// * `delimiter` - Field separator
    pub fn parse_delimited(bytes: &[u8], delimiter: u8) -> Result<Table, Error> {
        let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
        let mut reader = csv::ReaderBuilder::new()
            .delimiter(delimiter)
            .has_headers(false)
            .flexible(true)
            .from_reader(bytes);
        let mut records = Vec::new();
        for record in reader.byte_records() {
            let record = record.map_err(|error| Error::InvalidTable(error.to_string()))?;
            records.push(
                record
                    .iter()
                    .map(|field| String::from_utf8_lossy(field).into_owned())
                    .collect::<Vec<_>>(),
            );
        }
        Ok(Self::from_cells(
            records
                .into_iter()
                .map(|record| record.into_iter().map(Self::infer).collect())
                .collect(),
        ))
    }

    /// Table from rows of cells: the first row is the header (its cells as text), the others are
    /// padded to the widest row; an empty header cell is named `Column N`.
    ///
    /// # Arguments
    /// * `rows` - All rows including the header, possibly ragged
    fn from_cells(rows: Vec<Vec<TableCell>>) -> Table {
        let mut rows = rows.into_iter();
        let header = rows.next().unwrap_or_default();
        let mut rows: Vec<Vec<TableCell>> = rows.collect();
        let width = rows
            .iter()
            .map(Vec::len)
            .max()
            .unwrap_or(0)
            .max(header.len());
        let columns = (0..width)
            .map(|index| match header.get(index).map(Self::text_of) {
                Some(name) if !name.trim().is_empty() => name,
                _ => format!("Column {}", index + 1),
            })
            .collect();
        for row in &mut rows {
            row.resize(width, TableCell::Empty(()));
        }
        Table { columns, rows }
    }

    /// A cell as text.
    ///
    /// # Arguments
    /// * `cell` - The cell
    fn text_of(cell: &TableCell) -> String {
        match cell {
            TableCell::Empty(()) => String::new(),
            TableCell::Bool(value) => value.to_string(),
            TableCell::Integer(value) => value.to_string(),
            TableCell::Float(value) => value.to_string(),
            TableCell::Text(text) => text.clone(),
        }
    }

    /// Rejects spreadsheet archives that unpack to more than [`MAX_UNPACKED_BYTES`].
    ///
    /// # Arguments
    /// * `bytes` - Content of the `.xlsx` / `.ods` file
    fn check_unpacked_size(bytes: &[u8]) -> Result<(), Error> {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
            .map_err(|error| Error::InvalidTable(error.to_string()))?;
        let mut total: u64 = 0;
        for index in 0..archive.len() {
            let entry = archive
                .by_index_raw(index)
                .map_err(|error| Error::InvalidTable(error.to_string()))?;
            total = total.saturating_add(entry.size());
        }
        if total > MAX_UNPACKED_BYTES as u64 {
            return Err(Error::TextFileTooLarge(MAX_UNPACKED_BYTES));
        }
        Ok(())
    }

    /// Names of the sheets of a spreadsheet, in workbook order.
    ///
    /// # Arguments
    /// * `bytes` - Content of the `.xlsx` / `.ods` file
    /// * `format` - [`TableFormat::Xlsx`] or [`TableFormat::Ods`]
    pub fn sheet_names(bytes: &[u8], format: TableFormat) -> Result<Vec<String>, Error> {
        Self::check_unpacked_size(bytes)?;
        let invalid = |error: &dyn std::fmt::Display| Error::InvalidTable(error.to_string());
        match format {
            TableFormat::Xlsx => Xlsx::new(Cursor::new(bytes))
                .map(|workbook| workbook.sheet_names())
                .map_err(|error| invalid(&error)),
            TableFormat::Ods => Ods::new(Cursor::new(bytes))
                .map(|workbook| workbook.sheet_names())
                .map_err(|error| invalid(&error)),
            TableFormat::Delimited(_) => Err(Error::UnsupportedTableFormat("delimited".into())),
        }
    }

    /// One sheet of a spreadsheet as a table (first row = header). Numbers keep their type
    /// (whole values as integers), dates and times become ISO text, formula errors become text.
    ///
    /// # Arguments
    /// * `bytes` - Content of the `.xlsx` / `.ods` file
    /// * `format` - [`TableFormat::Xlsx`] or [`TableFormat::Ods`]
    /// * `sheet` - Name of the sheet; the first sheet if `None`, 422 if there is no such sheet
    pub fn parse_spreadsheet(
        bytes: &[u8],
        format: TableFormat,
        sheet: Option<&str>,
    ) -> Result<Table, Error> {
        Self::check_unpacked_size(bytes)?;
        let invalid = |error: &dyn std::fmt::Display| Error::InvalidTable(error.to_string());
        let range = match format {
            TableFormat::Xlsx => {
                let mut workbook =
                    Xlsx::new(Cursor::new(bytes)).map_err(|error| invalid(&error))?;
                let names = workbook.sheet_names();
                Self::pick_sheet(&names, sheet)?
                    .map(|name| workbook.worksheet_range(&name))
                    .transpose()
                    .map_err(|error| invalid(&error))?
            }
            TableFormat::Ods => {
                let mut workbook = Ods::new(Cursor::new(bytes)).map_err(|error| invalid(&error))?;
                let names = workbook.sheet_names();
                Self::pick_sheet(&names, sheet)?
                    .map(|name| workbook.worksheet_range(&name))
                    .transpose()
                    .map_err(|error| invalid(&error))?
            }
            TableFormat::Delimited(_) => {
                return Err(Error::UnsupportedTableFormat("delimited".into()));
            }
        };
        Ok(Self::from_cells(
            range
                .map(|range| {
                    range
                        .rows()
                        .map(|row| row.iter().map(Self::cell_of).collect())
                        .collect()
                })
                .unwrap_or_default(),
        ))
    }

    /// The sheet to read: the named one, or the first if none is named; `None` for a workbook
    /// without sheets.
    ///
    /// # Arguments
    /// * `names` - Sheet names of the workbook
    /// * `wanted` - Requested sheet name
    fn pick_sheet(names: &[String], wanted: Option<&str>) -> Result<Option<String>, Error> {
        match wanted {
            Some(name) if names.iter().any(|candidate| candidate == name) => {
                Ok(Some(name.to_string()))
            }
            Some(name) => Err(Error::InvalidTable(format!("no sheet named {name:?}"))),
            None => Ok(names.first().cloned()),
        }
    }

    /// Cell for a spreadsheet value.
    ///
    /// # Arguments
    /// * `data` - The value as read
    fn cell_of(data: &Data) -> TableCell {
        match data {
            Data::Empty => TableCell::Empty(()),
            Data::String(text) if text.is_empty() => TableCell::Empty(()),
            Data::String(text) => TableCell::Text(text.clone()),
            Data::Bool(value) => TableCell::Bool(*value),
            Data::Int(value) => TableCell::Integer(*value),
            Data::Float(value) if !value.is_finite() => TableCell::Text(value.to_string()),
            Data::Float(value) if value.fract() == 0.0 && value.abs() < 1e15 => {
                TableCell::Integer(*value as i64)
            }
            Data::Float(value) => TableCell::Float(*value),
            Data::DateTime(value) => match value.as_datetime() {
                Some(moment) if moment.time() == chrono::NaiveTime::MIN => {
                    TableCell::Text(moment.format("%Y-%m-%d").to_string())
                }
                Some(moment) => TableCell::Text(moment.format("%Y-%m-%d %H:%M:%S").to_string()),
                None => TableCell::Float(value.as_f64()),
            },
            Data::DateTimeIso(text) | Data::DurationIso(text) => TableCell::Text(text.clone()),
            Data::Error(error) => TableCell::Text(error.to_string()),
        }
    }

    /// Cell for a text field, see [`Self::parse_delimited`].
    ///
    /// # Arguments
    /// * `text` - Field as written
    fn infer(text: String) -> TableCell {
        if text.is_empty() {
            return TableCell::Empty(());
        }
        match text.as_str() {
            "true" => return TableCell::Bool(true),
            "false" => return TableCell::Bool(false),
            _ => {}
        }
        if let Ok(number) = text.parse::<i64>()
            && number.to_string() == text
        {
            return TableCell::Integer(number);
        }
        if let Ok(number) = text.parse::<f64>()
            && number.is_finite()
            && number.to_string() == text
        {
            return TableCell::Float(number);
        }
        TableCell::Text(text)
    }

    /// Orders two cells: numbers, then booleans, then text (case-insensitive), empty cells last.
    ///
    /// # Arguments
    /// * `left` - First cell
    /// * `right` - Second cell
    fn compare(left: &TableCell, right: &TableCell) -> Ordering {
        fn rank(cell: &TableCell) -> u8 {
            match cell {
                TableCell::Integer(_) | TableCell::Float(_) => 0,
                TableCell::Bool(_) => 1,
                TableCell::Text(_) => 2,
                TableCell::Empty(_) => 3,
            }
        }
        fn number(cell: &TableCell) -> f64 {
            match cell {
                TableCell::Integer(value) => *value as f64,
                TableCell::Float(value) => *value,
                _ => 0.0,
            }
        }
        match (left, right) {
            (TableCell::Bool(a), TableCell::Bool(b)) => a.cmp(b),
            (TableCell::Text(a), TableCell::Text(b)) => a
                .to_lowercase()
                .cmp(&b.to_lowercase())
                .then_with(|| a.cmp(b)),
            _ if rank(left) == 0 && rank(right) == 0 => number(left).total_cmp(&number(right)),
            _ => rank(left).cmp(&rank(right)),
        }
    }

    /// One page of the table, optionally sorted by a column (stable; empty cells stay last in
    /// both directions). An out-of-range column or offset gives no sorting or an empty page.
    ///
    /// # Arguments
    /// * `offset` - Index of the first row of the page
    /// * `limit` - Rows per page, clamped to `1..=MAX_PAGE_ROWS`
    /// * `sort` - Column index to sort by
    /// * `descending` - Reverse the sort order
    pub fn page(
        mut self,
        offset: usize,
        limit: usize,
        sort: Option<usize>,
        descending: bool,
    ) -> TablePage {
        let limit = limit.clamp(1, MAX_PAGE_ROWS);
        if let Some(column) = sort.filter(|column| *column < self.columns.len()) {
            self.rows.sort_by(|a, b| {
                let (left, right) = (&a[column], &b[column]);
                let empty = |cell: &TableCell| matches!(cell, TableCell::Empty(_));
                if empty(left) || empty(right) {
                    return empty(left).cmp(&empty(right));
                }
                let order = Self::compare(left, right);
                if descending { order.reverse() } else { order }
            });
        }
        let total_rows = self.rows.len();
        let rows = self.rows.into_iter().skip(offset).take(limit).collect();
        TablePage {
            columns: self.columns,
            rows,
            offset,
            total_rows,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Quotes, embedded newlines and a BOM parse; types are inferred losslessly.
    #[test]
    fn parses_quotes_types_and_bom() {
        let table = Table::parse_delimited(
            b"\xEF\xBB\xBFname,n,x,flag,id\n\"a, \"\"b\"\"\n c\",3,1.5,true,007\nz,,1.50,false,8\n",
            b',',
        )
        .unwrap();
        assert_eq!(table.columns, ["name", "n", "x", "flag", "id"]);
        assert_eq!(table.rows[0][0], TableCell::Text("a, \"b\"\n c".into()));
        assert_eq!(table.rows[0][1], TableCell::Integer(3));
        assert_eq!(table.rows[0][2], TableCell::Float(1.5));
        assert_eq!(table.rows[0][3], TableCell::Bool(true));
        assert_eq!(table.rows[0][4], TableCell::Text("007".into()));
        assert_eq!(table.rows[1][1], TableCell::Empty(()));
        assert_eq!(table.rows[1][2], TableCell::Text("1.50".into()));
    }

    /// Ragged rows are padded, a wider row adds named columns, empty header cells are named.
    #[test]
    fn ragged_rows_and_blank_headers() {
        let table = Table::parse_delimited(b"a,,c\n1\n1,2,3,4\n", b',').unwrap();
        assert_eq!(table.columns, ["a", "Column 2", "c", "Column 4"]);
        assert!(table.rows.iter().all(|row| row.len() == 4));
        assert_eq!(table.rows[0][3], TableCell::Empty(()));
    }

    /// An empty file is an empty table; tab separated files split on tabs.
    #[test]
    fn empty_and_tsv() {
        let table = Table::parse_delimited(b"", b',').unwrap();
        assert!(table.columns.is_empty() && table.rows.is_empty());
        let table = Table::parse_delimited(b"a\tb\n1,5\t2\n", b'\t').unwrap();
        assert_eq!(table.columns, ["a", "b"]);
        assert_eq!(table.rows[0][0], TableCell::Text("1,5".into()));
    }

    /// The format follows the extension; others are refused.
    #[test]
    fn format_by_extension() {
        let format = |name: &str| TableFormat::of(Path::new(name));
        assert_eq!(format("a/B.CSV").unwrap(), TableFormat::Delimited(b','));
        assert_eq!(format("a.tsv").unwrap(), TableFormat::Delimited(b'\t'));
        assert_eq!(format("a.XLSX").unwrap(), TableFormat::Xlsx);
        assert_eq!(format("a.xlsm").unwrap(), TableFormat::Xlsx);
        assert_eq!(format("a.ods").unwrap(), TableFormat::Ods);
        assert!(format("a.txt").is_err());
        assert!(format("a.xls").is_err());
    }

    /// Pages cut the rows, report the total and tolerate offsets past the end.
    #[test]
    fn pagination() {
        let text: String = std::iter::once("n\n".to_string())
            .chain((0..5).map(|n| format!("{n}\n")))
            .collect();
        let table = Table::parse_delimited(text.as_bytes(), b',').unwrap();
        let page = table.clone().page(3, 2, None, false);
        assert_eq!((page.offset, page.total_rows, page.rows.len()), (3, 5, 2));
        assert!(table.clone().page(9, 2, None, false).rows.is_empty());
        assert_eq!(table.page(0, 0, None, false).rows.len(), 1);
    }

    /// Numbers sort numerically, text case-insensitively, empty cells stay last both ways.
    #[test]
    fn sorting() {
        let table = Table::parse_delimited(b"v,k\n10,x\n2,x\n,x\nb,x\nA,x\n", b',').unwrap();
        let ascending = table.clone().page(0, 10, Some(0), false).rows;
        let cells: Vec<_> = ascending.into_iter().map(|row| row[0].clone()).collect();
        assert_eq!(
            cells,
            [
                TableCell::Integer(2),
                TableCell::Integer(10),
                TableCell::Text("A".into()),
                TableCell::Text("b".into()),
                TableCell::Empty(())
            ]
        );
        let descending = table.page(0, 10, Some(0), true).rows;
        assert_eq!(descending[0][0], TableCell::Text("b".into()));
        assert_eq!(descending[4][0], TableCell::Empty(()));
    }

    /// Builds a zip archive of named text entries (stored, not compressed).
    ///
    /// # Arguments
    /// * `entries` - File name and content of every entry
    fn archive(entries: &[(&str, &str)]) -> Vec<u8> {
        use std::io::Write;
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in entries {
            writer
                .start_file(
                    *name,
                    zip::write::SimpleFileOptions::default()
                        .compression_method(zip::CompressionMethod::Stored),
                )
                .unwrap();
            writer.write_all(content.as_bytes()).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    /// A minimal `.xlsx` with the sheets `Samples` (header, text, whole, fractional number, date)
    /// and `Empty` (no cells).
    pub(crate) fn xlsx() -> Vec<u8> {
        archive(&[
            (
                "[Content_Types].xml",
                r#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/worksheets/sheet2.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/></Types>"#,
            ),
            (
                "_rels/.rels",
                r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
            ),
            (
                "xl/workbook.xml",
                r#"<?xml version="1.0"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Samples" sheetId="1" r:id="rId1"/><sheet name="Empty" sheetId="2" r:id="rId2"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet2.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#,
            ),
            (
                "xl/styles.xml",
                r#"<?xml version="1.0"?><styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><cellXfs count="2"><xf numFmtId="0"/><xf numFmtId="14"/></cellXfs></styleSheet>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                r#"<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>name</t></is></c><c r="B1" t="inlineStr"><is><t>count</t></is></c><c r="C1" t="inlineStr"><is><t>ratio</t></is></c><c r="D1" t="inlineStr"><is><t>day</t></is></c></row><row r="2"><c r="A2" t="inlineStr"><is><t>alpha</t></is></c><c r="B2"><v>3</v></c><c r="C2"><v>1.5</v></c><c r="D2" s="1"><v>45000</v></c></row></sheetData></worksheet>"#,
            ),
            (
                "xl/worksheets/sheet2.xml",
                r#"<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData/></worksheet>"#,
            ),
        ])
    }

    /// Sheets of an `.xlsx` are listed in order; the first is the default, another can be named,
    /// an empty sheet is an empty table and an unknown name is refused.
    #[test]
    fn reads_xlsx_sheets_and_types() {
        let bytes = xlsx();
        assert_eq!(
            Table::sheet_names(&bytes, TableFormat::Xlsx).unwrap(),
            ["Samples", "Empty"]
        );
        let table = Table::parse_spreadsheet(&bytes, TableFormat::Xlsx, None).unwrap();
        assert_eq!(table.columns, ["name", "count", "ratio", "day"]);
        assert_eq!(table.rows.len(), 1);
        assert_eq!(table.rows[0][0], TableCell::Text("alpha".into()));
        assert_eq!(table.rows[0][1], TableCell::Integer(3));
        assert_eq!(table.rows[0][2], TableCell::Float(1.5));
        assert_eq!(table.rows[0][3], TableCell::Text("2023-03-15".into()));
        let empty = Table::parse_spreadsheet(&bytes, TableFormat::Xlsx, Some("Empty")).unwrap();
        assert!(empty.columns.is_empty() && empty.rows.is_empty());
        assert!(Table::parse_spreadsheet(&bytes, TableFormat::Xlsx, Some("Nope")).is_err());
    }

    /// A minimal `.ods` with two sheets reads like an `.xlsx`.
    #[test]
    fn reads_ods_sheets() {
        let content = r#"<?xml version="1.0"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><office:body><office:spreadsheet><table:table table:name="First"><table:table-row><table:table-cell office:value-type="string"><text:p>id</text:p></table:table-cell></table:table-row><table:table-row><table:table-cell office:value-type="float" office:value="7"><text:p>7</text:p></table:table-cell></table:table-row></table:table><table:table table:name="Second"><table:table-row><table:table-cell office:value-type="string"><text:p>x</text:p></table:table-cell></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>"#;
        let bytes = archive(&[
            ("mimetype", "application/vnd.oasis.opendocument.spreadsheet"),
            (
                "META-INF/manifest.xml",
                r#"<?xml version="1.0"?><manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>"#,
            ),
            ("content.xml", content),
        ]);
        assert_eq!(
            Table::sheet_names(&bytes, TableFormat::Ods).unwrap(),
            ["First", "Second"]
        );
        let table = Table::parse_spreadsheet(&bytes, TableFormat::Ods, Some("First")).unwrap();
        assert_eq!(table.columns, ["id"]);
        assert_eq!(table.rows[0][0], TableCell::Integer(7));
        let second = Table::parse_spreadsheet(&bytes, TableFormat::Ods, Some("Second")).unwrap();
        assert_eq!(second.columns, ["x"]);
    }

    /// Something that is no archive is an invalid table, not a panic.
    #[test]
    fn garbage_is_invalid() {
        assert!(matches!(
            Table::sheet_names(b"not a zip", TableFormat::Xlsx),
            Err(Error::InvalidTable(_))
        ));
    }
}
