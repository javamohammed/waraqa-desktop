//! 1-based page range parser (e.g. `"1-10, 15, 20-25"` or `"all"`).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::error::{PdfError, Result};

/// Specifies which pages of a PDF document should be processed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "pages", rename_all = "kebab-case")]
pub enum PageRange {
    /// Process every page in the document (`0..page_count`).
    #[default]
    All,
    /// Process a specific sorted, deduplicated list of 1-based page numbers.
    Selected(Vec<usize>),
}

impl PageRange {
    /// Parse a user-supplied page range string such as `"all"`, `"1-5"`, or `"1-3, 7, 10-12"`.
    /// Empty or whitespace-only input defaults to [`PageRange::All`].
    pub fn parse(input: &str) -> Result<Self> {
        let trimmed = input.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("all") {
            return Ok(Self::All);
        }

        let mut pages = BTreeSet::new();
        for part in trimmed.split([',', '،']) {
            let token = part.trim();
            if token.is_empty() {
                continue;
            }
            if let Some((start_s, end_s)) = token.split_once('-') {
                let start: usize =
                    start_s
                        .trim()
                        .parse()
                        .map_err(|_| PdfError::InvalidPageRange {
                            input: input.to_string(),
                            reason: format!("invalid range start '{start_s}'"),
                        })?;
                let end: usize = end_s
                    .trim()
                    .parse()
                    .map_err(|_| PdfError::InvalidPageRange {
                        input: input.to_string(),
                        reason: format!("invalid range end '{end_s}'"),
                    })?;
                if start == 0 || end == 0 {
                    return Err(PdfError::InvalidPageRange {
                        input: input.to_string(),
                        reason: "page numbers are 1-based and must be >= 1".into(),
                    });
                }
                if start > end {
                    return Err(PdfError::InvalidPageRange {
                        input: input.to_string(),
                        reason: format!("start page {start} is greater than end page {end}"),
                    });
                }
                for p in start..=end {
                    pages.insert(p);
                }
            } else {
                let p: usize = token.parse().map_err(|_| PdfError::InvalidPageRange {
                    input: input.to_string(),
                    reason: format!("invalid page number '{token}'"),
                })?;
                if p == 0 {
                    return Err(PdfError::InvalidPageRange {
                        input: input.to_string(),
                        reason: "page numbers are 1-based and must be >= 1".into(),
                    });
                }
                pages.insert(p);
            }
        }

        if pages.is_empty() {
            return Err(PdfError::InvalidPageRange {
                input: input.to_string(),
                reason: "no pages specified".into(),
            });
        }

        Ok(Self::Selected(pages.into_iter().collect()))
    }

    /// Resolve this page range into sorted, deduplicated **0-based** page indices validated
    /// against `total_pages`.
    pub fn resolve_zero_based(&self, total_pages: usize) -> Result<Vec<usize>> {
        if total_pages == 0 {
            return Ok(Vec::new());
        }
        match self {
            Self::All => Ok((0..total_pages).collect()),
            Self::Selected(one_based) => {
                let mut indices = Vec::with_capacity(one_based.len());
                for &p in one_based {
                    if p == 0 || p > total_pages {
                        return Err(PdfError::PageOutOfBounds {
                            page: p,
                            total: total_pages,
                        });
                    }
                    indices.push(p - 1);
                }
                indices.sort_unstable();
                indices.dedup();
                Ok(indices)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ranges_including_arabic_comma_and_deduplicates() {
        let r = PageRange::parse("1-3, 5، 2-4, 8").unwrap();
        assert_eq!(r, PageRange::Selected(vec![1, 2, 3, 4, 5, 8]));
        assert_eq!(r.resolve_zero_based(10).unwrap(), vec![0, 1, 2, 3, 4, 7]);
    }

    #[test]
    fn parses_all_and_empty() {
        assert_eq!(PageRange::parse("").unwrap(), PageRange::All);
        assert_eq!(PageRange::parse("ALL").unwrap(), PageRange::All);
        assert_eq!(PageRange::All.resolve_zero_based(3).unwrap(), vec![0, 1, 2]);
    }

    #[test]
    fn rejects_invalid_and_out_of_bounds_ranges() {
        assert!(PageRange::parse("0-3").is_err());
        assert!(PageRange::parse("5-2").is_err());
        assert!(PageRange::parse("abc").is_err());

        let r = PageRange::parse("1-5").unwrap();
        assert!(matches!(
            r.resolve_zero_based(3),
            Err(PdfError::PageOutOfBounds { page: 4, total: 3 })
        ));
    }
}
