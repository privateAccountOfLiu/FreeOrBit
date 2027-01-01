pub(crate) mod bitfield;
mod builtins;
mod debugging;
mod definitions;
mod formats;
mod matcher;
mod model;
mod parser;
pub(crate) mod presentation;
mod registry;
mod template;
pub(crate) use template::validate_bit_definition;

pub use debugging::{
    MAX_TEMPLATE_BREAKPOINTS, MAX_TEMPLATE_DEBUG_PATH_BYTES, MAX_TEMPLATE_OBSERVED_FIELDS,
    TemplateDebugCommand, TemplateDebugControl, TemplateDebugOptions, TemplateDebugReason,
    TemplateDebugState, TemplateObservedField,
};
pub use matcher::match_template;
pub use model::{
    BitSliceRange, BytesDisplay, CompiledTemplate, Diagnostic, DiagnosticSeverity, FieldStatus,
    LayoutArrayDeclaration, ParseLimits, RepeatCountSource, ScalarType, StructureAnalysis,
    StructureField, StructureFormat, TEMPLATE_VALUE_PREVIEW_BYTES, TemplateBitSlice,
    TemplateCondition, TemplateDocument, TemplateField, TemplateFieldKind, TemplateIdentity,
    TemplateMatcher, TemplateOffsetBase, TemplateOffsetSource, TemplateParseRequest,
    TemplatePresentation, TemplateScalarSource, TemplateSwitchCase, TemplateTextCase,
    TemplateTextPart, TemplateUseLayout, TemplateValueSource,
};
pub(crate) use parser::extent_key;
pub use parser::{
    BitSliceValueError, BytesValueError, MAX_TEMPLATE_ARRAY_DEFINITION_BYTES,
    MAX_TEMPLATE_ARRAY_PAGE_BYTES, MAX_TEMPLATE_ARRAY_PAGE_ITEMS, MAX_TEMPLATE_ARRAY_PAGE_NODES,
    MAX_TEMPLATE_ARRAY_READ_BYTES, ScalarValueError, TemplateArrayDeclaration,
    TemplateArrayDefinition, TemplateArrayDescriptor, TemplateArrayError, TemplateArrayRead,
    TemplateArrayReadRequest, TemplateArrayView, TemplateExtents, continue_document_template,
    debug_document_with_template_request, deepest_field_at, encode_bit_slice_value,
    encode_bytes_value, encode_scalar_value, execute_template_array_read,
    load_template_array_definition_json, parse_document_with_template,
    parse_document_with_template_request, parse_document_with_template_request_cancellable,
};
pub use registry::{
    BuiltinTemplateRegistration, MatchStrength, builtin_template_registrations,
    detect_builtin_structure, identify_structure, parse_document_structure, parse_structure,
};
pub use template::{
    MAX_TEMPLATE_JSON_BYTES, MAX_TEMPLATE_PARSE_REQUEST_JSON_BYTES, MAX_TEMPLATE_RESULT_JSON_BYTES,
    TemplateError, compile_template, load_template_json, load_template_parse_request_json,
};
