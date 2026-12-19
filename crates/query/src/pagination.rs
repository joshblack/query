use anyhow::Result;

/// One slice of a list and the total matching rows before pagination.
#[derive(Debug)]
pub struct ListPage<T> {
    pub rows: Vec<T>,
    pub total_rows: usize,
}

/// Selects rows from a list in its existing order.
///
/// The default returns all rows. An offset past the end or a limit of zero
/// returns an empty list.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Pagination {
    offset: usize,
    limit: Option<usize>,
}

impl Pagination {
    /// Skips `offset` rows and returns at most `limit` rows (`None` is unlimited).
    pub const fn new(offset: usize, limit: Option<usize>) -> Self {
        Self { offset, limit }
    }

    pub(crate) fn collect<T>(self, rows: impl ExactSizeIterator<Item = T>) -> ListPage<T> {
        ListPage {
            total_rows: rows.len(),
            rows: self.apply(rows).collect(),
        }
    }

    pub(crate) fn try_collect<T>(
        self,
        rows: impl ExactSizeIterator<Item = Result<T>>,
    ) -> Result<ListPage<T>> {
        Ok(ListPage {
            total_rows: rows.len(),
            rows: self.apply(rows).collect::<Result<_>>()?,
        })
    }

    pub(crate) fn apply<T>(self, rows: impl Iterator<Item = T>) -> impl Iterator<Item = T> {
        rows.skip(self.offset)
            .take(self.limit.unwrap_or(usize::MAX))
    }
}
