/// Rows per page of the table viewer.
pub const PAGE_ROWS: usize = 50;

/// Which page of a table is shown and how it is sorted. Pure state, so the paging and sorting
/// rules are unit-testable without a UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TableView {
    /// Zero-based page index
    pub page: usize,
    /// Index of the column the table is sorted by
    pub sort: Option<usize>,
    /// Sorted descending
    pub descending: bool,
}

impl TableView {
    /// Index of the first row of the current page.
    pub fn offset(&self) -> usize {
        self.page * PAGE_ROWS
    }

    /// Number of pages for a table of `total_rows` rows (at least one, so an empty table still
    /// has a page to show).
    ///
    /// # Arguments
    /// * `total_rows` - Rows in the whole table
    pub fn page_count(total_rows: usize) -> usize {
        total_rows.div_ceil(PAGE_ROWS).max(1)
    }

    /// Click on a column header: sort by it ascending, a second click reverses, a third click
    /// removes the sorting. Goes back to the first page.
    ///
    /// # Arguments
    /// * `column` - Index of the clicked column
    pub fn click_column(&mut self, column: usize) {
        match (self.sort, self.descending) {
            (Some(current), false) if current == column => self.descending = true,
            (Some(current), true) if current == column => {
                self.sort = None;
                self.descending = false;
            }
            _ => {
                self.sort = Some(column);
                self.descending = false;
            }
        }
        self.page = 0;
    }

    /// Whether there is a page before the current one.
    pub fn has_previous(&self) -> bool {
        self.page > 0
    }

    /// Whether there is a page after the current one.
    ///
    /// # Arguments
    /// * `total_rows` - Rows in the whole table
    pub fn has_next(&self, total_rows: usize) -> bool {
        self.page + 1 < Self::page_count(total_rows)
    }

    /// Text such as `51–100 of 230` for the current page, `No rows` for an empty table.
    ///
    /// # Arguments
    /// * `total_rows` - Rows in the whole table
    pub fn range_label(&self, total_rows: usize) -> String {
        if total_rows == 0 {
            return "No rows".to_string();
        }
        let first = (self.offset() + 1).min(total_rows);
        let last = (self.offset() + PAGE_ROWS).min(total_rows);
        format!("{first}–{last} of {total_rows}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Page count rounds up and is never zero.
    #[test]
    fn page_count_rounds_up() {
        assert_eq!(TableView::page_count(0), 1);
        assert_eq!(TableView::page_count(50), 1);
        assert_eq!(TableView::page_count(51), 2);
    }

    /// Column clicks cycle ascending, descending, off, and reset the page.
    #[test]
    fn column_click_cycles() {
        let mut view = TableView {
            page: 3,
            ..Default::default()
        };
        view.click_column(2);
        assert_eq!((view.sort, view.descending, view.page), (Some(2), false, 0));
        view.click_column(2);
        assert_eq!((view.sort, view.descending), (Some(2), true));
        view.click_column(2);
        assert_eq!((view.sort, view.descending), (None, false));
        view.click_column(1);
        view.click_column(0);
        assert_eq!((view.sort, view.descending), (Some(0), false));
    }

    /// Previous/next availability and the range text follow the total.
    #[test]
    fn navigation_and_label() {
        let mut view = TableView::default();
        assert!(!view.has_previous());
        assert!(view.has_next(120));
        assert_eq!(view.range_label(120), "1–50 of 120");
        view.page = 2;
        assert!(view.has_previous());
        assert!(!view.has_next(120));
        assert_eq!(view.range_label(120), "101–120 of 120");
        assert_eq!(TableView::default().range_label(0), "No rows");
    }
}
