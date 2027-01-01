mod alignment;
mod analysis_binding;
mod bounded_text;
mod bt_import;
mod byte_tools;
mod compare;
mod comparison;
mod digest;
mod disassembly;
mod document;
mod expression;
mod format;
mod integer_expr;
mod number_text;
pub use number_text::{NumberTextFormat, NumberTextSpec};
mod jobs;
pub mod mcp;
mod name_scope;
mod named_types;
mod numeric_search;
mod orf;
mod pe;
mod process_source;
mod raw_device_source;
mod replace;
mod script;
mod search;
mod session;
mod source;
mod static_analysis;
mod strings;
mod structure;
mod structured_analysis;
mod text_codec;

pub use analysis_binding::AnalysisDocumentBinding;
pub use bt_import::{
    BtImportError, MAX_BT_SOURCE_BYTES, import_bt_template, import_bt_template_array,
};
pub use byte_tools::{ByteTool, ByteToolError, Fill};
pub use compare::{
    CompareOptions, CompareResult, DifferenceKind, DifferenceRange, compare_documents,
    compare_with_progress,
};
pub use comparison::ComparisonOp;
pub use digest::{
    DigestAlgorithm, DigestResult, digest_document, digest_document_cancellable,
    digest_with_progress,
};
pub use disassembly::{
    DisassembledInstruction, DisassemblyArchitecture, DisassemblyError, DisassemblyOptions,
    disassemble_document, disassemble_document_at, disassemble_view_at,
};
pub use document::{ByteView, Document, DocumentError, DocumentSnapshot, RecoveryEdit};
pub use format::format_bytes;
pub use jobs::{
    CancellationPolicy, JobActivity, JobContext, JobEvent, JobId, JobKind, JobManager, JobOwner,
    SubmitError,
};
pub use named_types::{
    MAX_NAMED_TYPES, MAX_TYPE_ARRAY_ITEMS, MAX_TYPE_DEFINITION_BYTES, MAX_TYPE_MEMBERS,
    NamedFlagValue, NamedScalarRegistry, NamedTypeDefinition, NamedTypeError, NamedTypeField,
    NamedTypeMember, NamedTypeRegistry, NamedTypeShape, ScalarTypeDefinition,
};
pub use numeric_search::{
    ByteOrder, NumericBound, NumericMatch, NumericParseError, NumericSearchError,
    NumericSearchOptions, NumericSearchResult, NumericType, parse_numeric_bound,
    scan_numeric_document, scan_numeric_with_progress,
};
pub use orf::{
    OrfError, OrfMatch, OrfOptions, OrfResult, OrfScalarType, OrfValue, RangeInclusiveUsize,
    scan_orf_document, scan_orf_with_progress,
};
pub use pe::{PeError, PeImage, PeKind, PeSection, parse_pe_image};
pub use process_source::ProcessMemorySource;
pub use raw_device_source::RawDeviceSource;
pub use replace::{ReplaceAllError, ReplaceAllOptions, ReplaceAllResult, replace_all};
pub use script::{
    LayoutArrayBudget, LayoutArrayCarry, LayoutArrayDefinition, LayoutArrayDescriptor,
    LayoutArrayError, LayoutArrayItem, LayoutArrayPosition, LayoutArrayProgram, LayoutArrayRead,
    LayoutArrayReadRequest, LayoutArrayReadState, LayoutArrayView, MAX_LAYOUT_ARRAY_BATCH_RECORDS,
    MAX_LAYOUT_ARRAY_CHECKPOINT_STATE_BYTES, MAX_LAYOUT_ARRAY_CHECKPOINTS,
    MAX_LAYOUT_ARRAY_DEFINITION_JSON_BYTES, MAX_LAYOUT_ARRAY_PAGE_BYTES,
    MAX_LAYOUT_ARRAY_PAGE_ITEMS, MAX_LAYOUT_ARRAY_PAGE_NODES, MAX_LAYOUT_ARRAY_STATE_BYTES,
    MAX_PACKED_ARRAY_PAGE_BYTES, MAX_PACKED_ARRAY_PAGE_ITEMS, MAX_PACKED_ARRAY_PAGE_NODES,
    MAX_SCRIPT_BREAKPOINTS, MAX_SCRIPT_CALL_DEPTH, MAX_SCRIPT_COMPOSITE_ITEMS,
    MAX_SCRIPT_FUNCTION_PARAMETERS, MAX_SCRIPT_FUNCTIONS, MAX_SCRIPT_IMPORT_DEPTH,
    MAX_SCRIPT_MODULES, MAX_SCRIPT_REQUEST_JSON_BYTES, MAX_SCRIPT_RESULT_BYTES, MAX_SCRIPT_RESULTS,
    MAX_SCRIPT_STRUCTURE_DEPTH, MAX_SCRIPT_VALUE_BYTES, MAX_SCRIPT_VALUE_DEPTH,
    MAX_SCRIPT_VALUE_EXPRESSION_WORK, MAX_SCRIPT_VALUE_JSON_BYTES, MAX_SCRIPT_VARIABLES,
    PackedArrayDescriptor, PackedArrayError, PackedArrayFieldPage, PackedArrayLayout,
    PackedArrayPage, PackedArrayPageRequest, PackedArrayView, ScriptDebugCommand,
    ScriptDebugControl, ScriptDebugFrame, ScriptDebugOptions, ScriptDebugReason, ScriptDebugState,
    ScriptDiagnostic, ScriptDiagnosticKind, ScriptDocumentBinding, ScriptEdit, ScriptEnvironment,
    ScriptError, ScriptExecution, ScriptImport, ScriptLimits, ScriptPermissions, ScriptPlan,
    ScriptRequest, ScriptResult, ScriptResultRange, ScriptResultValue, ScriptValue,
    apply_script_execution, debug_script_with_progress_in_environment, execute_layout_array_read,
    execute_script, execute_script_request, execute_script_request_in_environment,
    execute_script_request_with_progress, execute_script_with_progress,
    execute_script_with_progress_in_environment, load_layout_array_definition_json,
    load_script_request_json, load_script_value_json, read_packed_array_field_page,
    read_packed_array_page, script_imports, validate_script_module_path,
};
pub use search::{PatternError, SearchOptions, SearchPattern, SearchResult, search_document};
pub use session::{
    AddressSpace, DocumentViewState, SessionCapabilities, SessionId, SessionKind, SessionMetadata,
    ViewId,
};
pub use source::{
    ByteSource, FileSource, MemorySource, RegionState, SnapshotSource, SourceCapabilities,
    SourceError, SourceId, SourceRegion,
};
pub use static_analysis::{
    PeDataDirectory, PeExportSymbol, PeImportLibrary, PeImportSymbol, PeSectionAnalysis,
    PeStaticAnalysis, StaticAnalysisError, StaticAnalysisReport, StaticFormat, analyze_static,
};
pub use strings::{
    ExtractedString, StringEncoding, StringExtractionError, StringExtractionMode,
    StringExtractionOptions, StringExtractionRange, StringExtractionResult, StringKind,
    classify_string, extract_strings,
};
pub use structure::{
    BitSliceRange, BitSliceValueError, BuiltinTemplateRegistration, BytesDisplay, BytesValueError,
    CompiledTemplate, Diagnostic, DiagnosticSeverity, FieldStatus, LayoutArrayDeclaration,
    MAX_TEMPLATE_ARRAY_DEFINITION_BYTES, MAX_TEMPLATE_ARRAY_PAGE_BYTES,
    MAX_TEMPLATE_ARRAY_PAGE_ITEMS, MAX_TEMPLATE_ARRAY_PAGE_NODES, MAX_TEMPLATE_ARRAY_READ_BYTES,
    MAX_TEMPLATE_BREAKPOINTS, MAX_TEMPLATE_DEBUG_PATH_BYTES, MAX_TEMPLATE_JSON_BYTES,
    MAX_TEMPLATE_OBSERVED_FIELDS, MAX_TEMPLATE_PARSE_REQUEST_JSON_BYTES,
    MAX_TEMPLATE_RESULT_JSON_BYTES, MatchStrength, ParseLimits, RepeatCountSource, ScalarType,
    ScalarValueError, StructureAnalysis, StructureField, StructureFormat,
    TEMPLATE_VALUE_PREVIEW_BYTES, TemplateArrayDeclaration, TemplateArrayDefinition,
    TemplateArrayDescriptor, TemplateArrayError, TemplateArrayRead, TemplateArrayReadRequest,
    TemplateArrayView, TemplateBitSlice, TemplateCondition, TemplateDebugCommand,
    TemplateDebugControl, TemplateDebugOptions, TemplateDebugReason, TemplateDebugState,
    TemplateDocument, TemplateError, TemplateExtents, TemplateField, TemplateFieldKind,
    TemplateIdentity, TemplateMatcher, TemplateObservedField, TemplateOffsetBase,
    TemplateOffsetSource, TemplateParseRequest, TemplatePresentation, TemplateScalarSource,
    TemplateSwitchCase, TemplateTextCase, TemplateTextPart, TemplateUseLayout, TemplateValueSource,
    builtin_template_registrations, compile_template, continue_document_template,
    debug_document_with_template_request, deepest_field_at, detect_builtin_structure,
    encode_bit_slice_value, encode_bytes_value, encode_scalar_value, execute_template_array_read,
    identify_structure, load_template_array_definition_json, load_template_json,
    load_template_parse_request_json, match_template, parse_document_structure,
    parse_document_with_template, parse_document_with_template_request,
    parse_document_with_template_request_cancellable, parse_structure,
};
pub use structured_analysis::host::{
    AnalysisErrorCode, AnalysisFault, AnalysisHost, AnalysisHostOperation, AnalysisHostRequest,
    AnalysisHostResponse, AnalysisHostResult, AnalysisOutcome, AnalysisPageQuery,
    AnalysisPageResult, AnalysisReference, ByteRangeQuery, MAX_ANALYSIS_HOST_LAYOUT_INDICES,
    MAX_ANALYSIS_HOST_LINE_BYTES, StaticQuery, StaticSummary, StringQuery,
    TemplateArrayOpenRequest, TemplateCheck,
};
pub use structured_analysis::{
    MAX_STRUCTURED_ANALYSIS_REQUEST_JSON_BYTES, STRUCTURED_ANALYSIS_VERSION,
    StructuredAnalysisError, StructuredAnalysisOperation, StructuredAnalysisRequest,
    StructuredAnalysisResult, execute_structured_analysis, load_structured_analysis_request_json,
};
