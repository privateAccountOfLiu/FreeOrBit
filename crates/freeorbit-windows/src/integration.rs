use thiserror::Error;

#[derive(Debug, Error)]
pub enum IntegrationError {
    #[error("Windows integration is only available on Windows")]
    Unsupported,
    #[error("executable path is empty or contains invalid Unicode or a NUL character")]
    InvalidExecutablePath,
    #[error("{operation} failed: {source}")]
    Os {
        operation: &'static str,
        #[source]
        source: std::io::Error,
    },
    #[error("{extension}: {source}")]
    Association {
        extension: String,
        #[source]
        source: Box<IntegrationError>,
    },
    #[error("the UAC request was cancelled or could not be started")]
    ElevationCancelled,
    #[error("SeDebugPrivilege is not assigned to this process token")]
    DebugPrivilegeNotAssigned,
}

pub fn quote_windows_argument(argument: &str) -> String {
    if !argument.is_empty()
        && !argument
            .chars()
            .any(|character| character.is_whitespace() || character == '"')
    {
        return argument.to_owned();
    }
    let mut output = String::from('"');
    let mut slashes = 0_usize;
    for character in argument.chars() {
        if character == '\\' {
            slashes += 1;
        } else if character == '"' {
            output.extend(std::iter::repeat_n('\\', slashes * 2 + 1));
            output.push('"');
            slashes = 0;
        } else {
            output.extend(std::iter::repeat_n('\\', slashes));
            slashes = 0;
            output.push(character);
        }
    }
    output.extend(std::iter::repeat_n('\\', slashes * 2));
    output.push('"');
    output
}

mod file_assoc;
pub use file_assoc::*;

#[cfg(windows)]
mod imp;

#[cfg(not(windows))]
mod imp {
    use std::path::Path;

    use super::*;

    pub const fn is_administrator() -> bool {
        false
    }

    pub fn is_open_with_registered() -> bool {
        false
    }

    pub fn register_open_with(_executable: &Path) -> Result<(), IntegrationError> {
        Err(IntegrationError::Unsupported)
    }

    pub fn unregister_open_with() -> Result<(), IntegrationError> {
        Err(IntegrationError::Unsupported)
    }

    pub fn query_association(
        _extension: &str,
    ) -> Result<super::file_assoc::AssociationStatus, IntegrationError> {
        Err(IntegrationError::Unsupported)
    }

    pub fn register_association(
        _extension: &str,
        _executable: &Path,
    ) -> Result<(), IntegrationError> {
        Err(IntegrationError::Unsupported)
    }

    pub fn unregister_association(_extension: &str) -> Result<(), IntegrationError> {
        Err(IntegrationError::Unsupported)
    }

    pub fn apply_association_changes(
        _changes: &[(String, bool)],
        _executable: &Path,
    ) -> Result<(), IntegrationError> {
        Err(IntegrationError::Unsupported)
    }

    pub fn remove_shared_registration() -> Result<(), IntegrationError> {
        Err(IntegrationError::Unsupported)
    }

    pub fn refresh_shell_associations() {}

    pub fn restart_as_administrator(
        _executable: &Path,
        _arguments: &[String],
    ) -> Result<(), IntegrationError> {
        Err(IntegrationError::Unsupported)
    }

    pub fn enable_debug_privilege() -> Result<(), IntegrationError> {
        Err(IntegrationError::Unsupported)
    }
}

pub use imp::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_argument_quoting_handles_spaces_quotes_and_trailing_slashes() {
        assert_eq!(quote_windows_argument("plain"), "plain");
        assert_eq!(quote_windows_argument("two words"), "\"two words\"");
        assert_eq!(quote_windows_argument(""), "\"\"");
        assert_eq!(quote_windows_argument("a\"b"), "\"a\\\"b\"");
        assert_eq!(
            quote_windows_argument("C:\\path with space\\"),
            "\"C:\\path with space\\\\\""
        );
    }
}
