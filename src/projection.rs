//! The projection contract between a format model and the Eikobar Bar Symbol
//! Model: the [`ToBars`] / [`FromBars`] traits and the [`LossReport`] every
//! projection carries (faithful or loud).
//!
//! A format model projects into the format-free bar model and back through
//! one projection pair; the projection lives with its format model (the
//! `eikobar.rs` module of a symbology crate). The hub composes projections
//! through the super-model.

use std::fmt;

use crate::bar::Bars;

/// The report a projection carries: empty when faithful, one entry per loss
/// when loud. It doubles as the projection error: a projection that cannot
/// run answers with a report whose entry explains the failure.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LossReport {
    entries: Vec<LossEntry>,
}

/// One recorded loss: a stable machine-readable code and a human-readable
/// detail.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LossEntry {
    pub code: String,
    pub detail: String,
}

impl LossReport {
    /// The faithful report: nothing was lost.
    #[must_use]
    pub fn faithful() -> Self {
        LossReport {
            entries: Vec::new(),
        }
    }

    /// A one-entry report.
    #[must_use]
    pub fn loss(code: impl Into<String>, detail: impl Into<String>) -> Self {
        LossReport {
            entries: vec![LossEntry {
                code: code.into(),
                detail: detail.into(),
            }],
        }
    }

    /// Whether the projection lost nothing.
    #[must_use]
    pub fn is_faithful(&self) -> bool {
        self.entries.is_empty()
    }

    /// The recorded losses in order.
    #[must_use]
    pub fn entries(&self) -> &[LossEntry] {
        &self.entries
    }

    /// The first recorded loss, when the report is loud.
    #[must_use]
    pub fn first(&self) -> Option<&LossEntry> {
        self.entries.first()
    }

    /// The code of the first recorded loss, when the report is loud.
    #[must_use]
    pub fn code(&self) -> Option<&str> {
        self.entries.first().map(|entry| entry.code.as_str())
    }

    /// Records one loss.
    pub fn push(&mut self, code: impl Into<String>, detail: impl Into<String>) {
        self.entries.push(LossEntry {
            code: code.into(),
            detail: detail.into(),
        });
    }

    /// Merges another report's losses into this one.
    pub fn merge(&mut self, other: LossReport) {
        self.entries.extend(other.entries);
    }
}

impl fmt::Display for LossReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.entries.is_empty() {
            return write!(f, "faithful projection");
        }
        for (index, entry) in self.entries.iter().enumerate() {
            if index > 0 {
                write!(f, "; ")?;
            }
            write!(f, "{}: {}", entry.code, entry.detail)?;
        }
        Ok(())
    }
}

impl std::error::Error for LossReport {}

/// Projects a format model into the format-free Eikobar Bar Symbol Model.
pub trait ToBars {
    /// Projects into a bar symbol, reporting any loss.
    ///
    /// # Errors
    ///
    /// Returns a [`LossReport`] describing why the projection could not run.
    fn to_bars(&self) -> Result<Bars, LossReport>;
}

/// Projects the Eikobar Bar Symbol Model into a format model.
pub trait FromBars: Sized {
    /// Builds the format model from a bar symbol, reporting any loss.
    ///
    /// # Errors
    ///
    /// Returns a [`LossReport`] describing why the projection could not run.
    fn from_bars(bars: &Bars) -> Result<Self, LossReport>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faithful_report_is_empty() {
        let report = LossReport::faithful();
        assert!(report.is_faithful());
        assert!(report.entries().is_empty());
        assert!(report.first().is_none());
        assert!(report.code().is_none());
        assert_eq!(report, LossReport::default());
        assert_eq!(report.to_string(), "faithful projection");
    }

    #[test]
    fn loss_report_records_and_merges() {
        let mut report = LossReport::loss("unsupported-symbology", "symbology dropped");
        assert!(!report.is_faithful());
        assert_eq!(report.code(), Some("unsupported-symbology"));
        report.push("quiet-zone", "quiet zone narrowed");
        let mut other = LossReport::faithful();
        other.push("checksum", "check symbol mismatch");
        report.merge(other);
        assert_eq!(report.entries().len(), 3);
        assert_eq!(report.entries()[0].code, "unsupported-symbology");
        assert_eq!(report.entries()[2].detail, "check symbol mismatch");
        let text = report.to_string();
        assert!(
            text.contains("unsupported-symbology: symbology dropped"),
            "{text}"
        );
        assert!(text.contains("checksum: check symbol mismatch"), "{text}");
    }
}
