use freeorbit_core::{ExtractedString, StaticAnalysisReport, StringExtractionOptions};

mod job;
mod view;
pub(crate) use job::{StaticAnalysisEvent, StaticAnalysisStartError, StaticAnalysisTool};
pub(crate) use view::StaticAnalysisView;

pub(crate) const MAX_STRING_RESULTS: usize = 50_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StaticAnalysisStatus {
    Idle,
    Scanning,
    Complete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StaticAnalysisPage {
    Overview,
    PeStructure,
    Imports,
    Exports,
    Strings,
}

#[derive(Debug)]
pub(crate) struct StaticAnalysisState {
    pub(crate) minimum_characters: usize,
    pub(crate) include_utf8: bool,
    pub(crate) include_utf16: bool,
    pub(crate) filter: String,
    pub(crate) cache: StaticAnalysisCache,
    pub(crate) page: StaticAnalysisPage,
    pub(crate) overview_column_widths: Vec<f32>,
    pub(crate) directory_column_widths: Vec<f32>,
    pub(crate) section_column_widths: Vec<f32>,
    pub(crate) import_column_widths: Vec<f32>,
    pub(crate) export_column_widths: Vec<f32>,
    pub(crate) string_column_widths: Vec<f32>,
}

impl Default for StaticAnalysisState {
    fn default() -> Self {
        Self {
            minimum_characters: 4,
            include_utf8: true,
            include_utf16: true,
            filter: String::new(),
            cache: StaticAnalysisCache::default(),
            page: StaticAnalysisPage::Overview,
            overview_column_widths: Vec::new(),
            directory_column_widths: Vec::new(),
            section_column_widths: Vec::new(),
            import_column_widths: Vec::new(),
            export_column_widths: Vec::new(),
            string_column_widths: Vec::new(),
        }
    }
}

impl StaticAnalysisState {
    pub(crate) fn extraction_options(&self) -> StringExtractionOptions {
        StringExtractionOptions {
            minimum_characters: self.minimum_characters,
            maximum_results: MAX_STRING_RESULTS,
            include_utf8: self.include_utf8,
            include_utf16: self.include_utf16,
            include_utf16_big_endian: true,
            mode: Default::default(),
            ranges: Vec::new(),
            fallback_to_entire_view: true,
        }
    }
}

#[derive(Debug)]
struct FilteredStrings {
    filter: String,
    address_base: Option<u64>,
    indices: Vec<usize>,
}

/// Analysis output is independent of editable filters and table geometry.
#[derive(Debug)]
pub(crate) struct StaticAnalysisCache {
    results: Vec<ExtractedString>,
    visible: Option<FilteredStrings>,
    scanned_revision: Option<u64>,
    scanned_source_generation: Option<u64>,
    scanned_bytes: u64,
    scanned_regions: usize,
    truncated: bool,
    report: Option<StaticAnalysisReport>,
    status: StaticAnalysisStatus,
}

impl Default for StaticAnalysisCache {
    fn default() -> Self {
        Self {
            results: Vec::new(),
            visible: None,
            scanned_revision: None,
            scanned_source_generation: None,
            scanned_bytes: 0,
            scanned_regions: 0,
            truncated: false,
            report: None,
            status: StaticAnalysisStatus::Idle,
        }
    }
}

impl StaticAnalysisCache {
    /// Keep report, string results, metrics and revision consistent in one update.
    pub(crate) fn accept_report(
        &mut self,
        mut report: StaticAnalysisReport,
        revision: u64,
        source_generation: u64,
    ) {
        self.visible = None;
        self.results = std::mem::take(&mut report.strings.strings);
        self.scanned_bytes = report.strings.scanned_bytes;
        self.scanned_regions = report.strings.scanned_regions;
        self.truncated = report.strings.truncated;
        self.report = Some(report);
        self.scanned_revision = Some(revision);
        self.scanned_source_generation = Some(source_generation);
        self.status = StaticAnalysisStatus::Complete;
    }

    pub(crate) fn begin_scan(&mut self) {
        self.status = StaticAnalysisStatus::Scanning;
    }

    /// Retain any previous report when a scan is cancelled or discarded.
    pub(crate) fn stop_scan(&mut self) {
        if self.status == StaticAnalysisStatus::Scanning {
            self.status = StaticAnalysisStatus::Idle;
        }
    }

    pub(crate) fn status(&self) -> StaticAnalysisStatus {
        self.status
    }
    pub(crate) fn report(&self) -> Option<&StaticAnalysisReport> {
        self.report.as_ref()
    }
    pub(crate) fn results(&self) -> &[ExtractedString] {
        &self.results
    }
    #[cfg(test)]
    pub(crate) fn scanned_revision(&self) -> Option<u64> {
        self.scanned_revision
    }
    pub(crate) fn is_current(&self, revision: u64, source_generation: u64) -> bool {
        self.report.is_some()
            && self.scanned_revision == Some(revision)
            && self.scanned_source_generation == Some(source_generation)
    }
    pub(crate) fn invalidate(&mut self) {
        *self = Self::default();
    }
    pub(crate) fn scanned_bytes(&self) -> u64 {
        self.scanned_bytes
    }
    pub(crate) fn scanned_regions(&self) -> usize {
        self.scanned_regions
    }
    pub(crate) fn truncated(&self) -> bool {
        self.truncated
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use freeorbit_core::{Document, MemorySource, StringExtractionOptions, analyze_static};

    use super::*;

    fn report(data: &[u8]) -> StaticAnalysisReport {
        let document = Document::new(Arc::new(MemorySource::new(data.to_vec())));
        analyze_static(&document, StringExtractionOptions::default(), None).unwrap()
    }

    #[test]
    fn accepting_report_updates_results_metrics_and_revision_together() {
        let mut cache = StaticAnalysisCache::default();
        let report = report(b"hello-world\0");
        let strings = report.strings.strings.clone();
        let bytes = report.strings.scanned_bytes;
        let regions = report.strings.scanned_regions;
        let truncated = report.strings.truncated;
        cache.begin_scan();
        cache.accept_report(report, 7, 5);
        assert_eq!(cache.status(), StaticAnalysisStatus::Complete);
        assert_eq!(cache.scanned_revision(), Some(7));
        assert!(cache.is_current(7, 5));
        assert!(!cache.is_current(7, 6));
        assert!(!cache.is_current(8, 5));
        assert_eq!(cache.results().len(), strings.len());
        assert_eq!(cache.results()[0].value, strings[0].value);
        assert_eq!(cache.scanned_bytes(), bytes);
        assert_eq!(cache.scanned_regions(), regions);
        assert_eq!(cache.truncated(), truncated);
        assert!(cache.report().unwrap().strings.strings.is_empty());
    }

    #[test]
    fn stopping_rescan_retains_previous_report() {
        let mut cache = StaticAnalysisCache::default();
        cache.accept_report(report(b"previous-result\0"), 1, 0);
        let digest = cache.report().unwrap().sha256.clone();
        cache.begin_scan();
        cache.stop_scan();
        assert_eq!(cache.status(), StaticAnalysisStatus::Idle);
        assert_eq!(cache.scanned_revision(), Some(1));
        assert_eq!(cache.report().unwrap().sha256, digest);
        assert!(!cache.results().is_empty());
        cache.accept_report(report(b"next-result\0"), 2, 0);
        cache.stop_scan();
        assert_eq!(cache.status(), StaticAnalysisStatus::Complete);
        assert_eq!(cache.scanned_revision(), Some(2));
    }
}
