//! Bounded, read-only operations independent of the current template and page cursors.
use super::*;
use crate::{
    DocumentError, ExtractedString, StaticAnalysisError, StringExtractionError,
    StringExtractionOptions,
};
use std::fmt::Write;

pub(super) struct Inspection {
    summary: StaticSummary,
    strings: Vec<ExtractedString>,
}

fn invalid(message: &str) -> AnalysisFault {
    fault(AnalysisErrorCode::InvalidRequest, message)
}

impl<V: ByteView> AnalysisHost<V> {
    pub(super) fn read_bytes(
        &self,
        query: ByteRangeQuery,
        cancel: Option<&AtomicBool>,
    ) -> Result<AnalysisHostResult, AnalysisFault> {
        let ByteRangeQuery { offset, length } = query;
        if !(1..=4096).contains(&length)
            || offset
                .checked_add(length as u64)
                .is_none_or(|end| end > self.view.len())
        {
            return Err(invalid(
                "expected 1..4096 bytes entirely within the selected source",
            ));
        }
        let (bytes, available) = self
            .view
            .read_with_availability(offset, length)
            .map_err(|e| fault(AnalysisErrorCode::ReadFailed, e))?;
        check(&self.view, self.binding, cancel)?;
        if bytes.len() != length || available.len() != length || available.contains(&false) {
            return Err(fault(
                AnalysisErrorCode::ReadFailed,
                "range contains unavailable bytes",
            ));
        }
        let mut hex = String::with_capacity(length * 2);
        let mut ascii = String::with_capacity(length);
        for byte in bytes {
            write!(hex, "{byte:02X}").expect("format into string");
            ascii.push(if (32..=126).contains(&byte) {
                char::from(byte)
            } else {
                '.'
            });
        }
        Ok(AnalysisHostResult::Bytes {
            offset,
            length,
            hex,
            ascii,
        })
    }

    fn inspect(
        &mut self,
        minimum: Option<usize>,
        cancel: Option<&AtomicBool>,
    ) -> Result<&Inspection, AnalysisFault> {
        let minimum = minimum.unwrap_or(4);
        if !(2..=4096).contains(&minimum) {
            return Err(invalid("minimum_characters must be 2..4096"));
        }
        if self.view.len() > 64 * 1024 * 1024 {
            return Err(fault(
                AnalysisErrorCode::LimitExceeded,
                "static analysis is limited to 64 MiB",
            ));
        }
        if self
            .inspection
            .as_ref()
            .is_none_or(|i| i.summary.minimum_characters != minimum)
        {
            let result = crate::analyze_static(
                &self.view,
                StringExtractionOptions {
                    minimum_characters: minimum,
                    ..Default::default()
                },
                cancel,
            );
            check(&self.view, self.binding, cancel)?;
            let report = result.map_err(|err| {
                let code = match err {
                    StaticAnalysisError::Document(DocumentError::Cancelled)
                    | StaticAnalysisError::Strings(
                        StringExtractionError::Cancelled
                        | StringExtractionError::Document(DocumentError::Cancelled),
                    ) => AnalysisErrorCode::Cancelled,
                    _ => AnalysisErrorCode::ReadFailed,
                };
                fault(code, err)
            })?;
            let pe = report.pe.as_ref();
            let summary = StaticSummary {
                format: report.format.name().into(),
                architecture: report.architecture,
                byte_order: report.byte_order.into(),
                bitness: report.bitness,
                file_size: report.file_size,
                md5: report.md5,
                sha1: report.sha1,
                sha256: report.sha256,
                minimum_characters: minimum,
                string_count: report.strings.strings.len(),
                scanned_bytes: report.strings.scanned_bytes,
                scanned_regions: report.strings.scanned_regions,
                truncated: report.strings.truncated,
                sections: pe.map_or(0, |p| p.sections.len()),
                import_libraries: pe.map_or(0, |p| p.imports.len()),
                exports: pe.map_or(0, |p| p.exports.len()),
            };
            self.inspection = Some(Inspection {
                summary,
                strings: report.strings.strings,
            });
        }
        Ok(self.inspection.as_ref().expect("initialized report"))
    }
    pub(super) fn static_summary(
        &mut self,
        query: StaticQuery,
        cancel: Option<&AtomicBool>,
    ) -> Result<AnalysisHostResult, AnalysisFault> {
        let summary = self
            .inspect(query.minimum_characters, cancel)?
            .summary
            .clone();
        Ok(AnalysisHostResult::Static(Box::new(summary)))
    }
    pub(super) fn search_strings(
        &mut self,
        query: StringQuery,
        cancel: Option<&AtomicBool>,
    ) -> Result<AnalysisHostResult, AnalysisFault> {
        let limit = query.page_size.unwrap_or(32);
        if !(1..=64).contains(&limit) || query.contains.len() > 512 || query.region.len() > 512 {
            return Err(invalid(
                "page_size must be 1..64 and filters must each be at most 512 UTF-8 bytes",
            ));
        }
        let region = query.region.to_lowercase();
        let needle = if query.case_sensitive {
            query.contains
        } else {
            query.contains.to_lowercase()
        };
        let inspection = self.inspect(query.minimum_characters, cancel)?;
        let mut items = Vec::with_capacity(limit);
        let mut total = 0;
        for (i, s) in inspection.strings.iter().enumerate() {
            if i % 128 == 0 && cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
                return Err(fault(
                    AnalysisErrorCode::Cancelled,
                    "string search cancelled",
                ));
            }
            if query.kind.is_some_and(|k| k != s.kind)
                || query.encoding.is_some_and(|e| e != s.encoding)
            {
                continue;
            }
            if !region.is_empty()
                && !s
                    .region
                    .as_deref()
                    .unwrap_or_default()
                    .to_lowercase()
                    .contains(&region)
            {
                continue;
            }
            if !needle.is_empty()
                && !(if query.case_sensitive {
                    s.value.contains(&needle)
                } else {
                    s.value.to_lowercase().contains(&needle)
                })
            {
                continue;
            }
            if total >= query.start && items.len() < limit {
                items.push(s.clone());
            }
            total += 1;
        }
        let end = query.start.saturating_add(items.len());
        let result = AnalysisHostResult::Strings {
            items,
            start: query.start,
            next_start: (end < total).then_some(end),
            total,
            truncated: inspection.summary.truncated,
            minimum_characters: inspection.summary.minimum_characters,
        };
        check(&self.view, self.binding, cancel)?;
        Ok(result)
    }
}
