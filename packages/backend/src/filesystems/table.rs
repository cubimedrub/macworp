use std::{cmp::Ordering, path::Path};

use macworp_core::responses::{TableCell, TablePage};

use super::errors::Error;

/// Largest table file the viewer parses (sorting and the row count need the whole file).
pub const MAX_TABLE_BYTES: usize = 50 * 1024 * 1024;

/// Most rows one page may hold.
pub const MAX_PAGE_ROWS: usize = 1000;

/// A parsed table: a header and rows with one cell per column.
#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    /// Column names
    pub columns: Vec<String>,
    /// Rows, each as long as `columns`
    pub rows: Vec<Vec<TableCell>>,
}

impl Table {
    /// Delimiter of a table file, by extension (case-insensitive).
    ///
    /// # Arguments
    /// * `path` - File name or path
    pub fn delimiter_of(path: &Path) -> Result<u8, Error> {
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        match extension.as_str() {
            "csv" => Ok(b','),
            "tsv" => Ok(b'\t'),
            _ => Err(Error::UnsupportedTableFormat(extension)),
        }
    }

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
        let mut records = records.into_iter();
        let header = records.next().unwrap_or_default();
        let rows: Vec<Vec<String>> = records.collect();
        let width = rows
            .iter()
            .map(Vec::len)
            .max()
            .unwrap_or(0)
            .max(header.len());
        let columns = (0..width)
            .map(|index| match header.get(index) {
                Some(name) if !name.trim().is_empty() => name.clone(),
                _ => format!("Column {}", index + 1),
            })
            .collect();
        let rows = rows
            .into_iter()
            .map(|mut row| {
                row.resize(width, String::new());
                row.into_iter().map(Self::infer).collect()
            })
            .collect();
        Ok(Table { columns, rows })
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
mod tests {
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

    /// The delimiter follows the extension; others are refused.
    #[test]
    fn delimiter_by_extension() {
        assert_eq!(Table::delimiter_of(Path::new("a/B.CSV")).unwrap(), b',');
        assert_eq!(Table::delimiter_of(Path::new("a.tsv")).unwrap(), b'\t');
        assert!(Table::delimiter_of(Path::new("a.txt")).is_err());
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
}
