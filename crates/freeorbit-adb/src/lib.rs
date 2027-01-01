use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use thiserror::Error;

const DEFAULT_OUTPUT_LIMIT: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdbDevice {
    pub serial: String,
    pub state: String,
    pub model: Option<String>,
    pub product: Option<String>,
    pub transport_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdbProcess {
    pub pid: u32,
    pub name: String,
    pub user: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug, Clone)]
pub struct AdbClient {
    executable: PathBuf,
    serial: Option<String>,
    timeout: Duration,
    output_limit: usize,
}

#[derive(Debug, Error)]
pub enum AdbError {
    #[error("ADB executable path is empty")]
    EmptyExecutable,
    #[error("ADB command timed out after {seconds} seconds")]
    Timeout { seconds: u64 },
    #[error("ADB command was cancelled")]
    Cancelled,
    #[error("ADB output exceeded the {limit}-byte limit")]
    OutputLimit { limit: usize },
    #[error("could not start ADB executable {path}: {source}")]
    Spawn {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("ADB I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("ADB exited with code {status}: {message}")]
    Exit { status: i32, message: String },
    #[error("ADB returned invalid UTF-8-compatible output")]
    InvalidOutput,
}

impl AdbClient {
    pub fn new(executable: impl Into<PathBuf>) -> Result<Self, AdbError> {
        let executable = executable.into();
        if executable.as_os_str().is_empty() {
            return Err(AdbError::EmptyExecutable);
        }
        Ok(Self {
            executable,
            serial: None,
            timeout: Duration::from_secs(60),
            output_limit: DEFAULT_OUTPUT_LIMIT,
        })
    }

    pub fn with_serial(mut self, serial: Option<String>) -> Self {
        self.serial = serial.filter(|serial| !serial.trim().is_empty());
        self
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout.max(Duration::from_millis(1));
        self
    }

    pub fn with_output_limit(mut self, limit: usize) -> Self {
        self.output_limit = limit.max(1);
        self
    }

    pub fn executable(&self) -> &Path {
        &self.executable
    }

    pub fn serial(&self) -> Option<&str> {
        self.serial.as_deref()
    }

    pub fn devices(&self, cancellation: Option<&AtomicBool>) -> Result<Vec<AdbDevice>, AdbError> {
        let output = self.run(
            [OsString::from("devices"), OsString::from("-l")],
            cancellation,
        )?;
        parse_devices(&output.stdout).ok_or(AdbError::InvalidOutput)
    }

    pub fn packages(
        &self,
        third_party_only: bool,
        cancellation: Option<&AtomicBool>,
    ) -> Result<Vec<String>, AdbError> {
        let mut command = vec!["pm", "list", "packages"];
        if third_party_only {
            command.push("-3");
        }
        let output = self.shell(command, cancellation)?;
        Ok(parse_packages(&output.stdout))
    }

    pub fn processes(
        &self,
        cancellation: Option<&AtomicBool>,
    ) -> Result<Vec<AdbProcess>, AdbError> {
        let output = self.shell(["ps", "-A"], cancellation).or_else(|error| {
            if matches!(error, AdbError::Exit { .. }) {
                self.shell(["ps"], cancellation)
            } else {
                Err(error)
            }
        })?;
        Ok(parse_processes(&output.stdout))
    }

    /// Captures a bounded tail of the device log without starting a streaming process.
    pub fn logcat(
        &self,
        lines: usize,
        cancellation: Option<&AtomicBool>,
    ) -> Result<CommandOutput, AdbError> {
        let lines = lines.clamp(1, 10_000).to_string();
        self.shell(["logcat", "-d", "-t", lines.as_str()], cancellation)
    }

    pub fn shell<I, S>(
        &self,
        arguments: I,
        cancellation: Option<&AtomicBool>,
    ) -> Result<CommandOutput, AdbError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let mut args = self.serial_arguments();
        args.push(OsString::from("shell"));
        args.push(OsString::from("--"));
        args.extend(
            arguments
                .into_iter()
                .map(|argument| argument.as_ref().to_os_string()),
        );
        self.run(args, cancellation)
    }

    pub fn pull(
        &self,
        remote: &str,
        local: &Path,
        cancellation: Option<&AtomicBool>,
    ) -> Result<CommandOutput, AdbError> {
        let mut args = self.serial_arguments();
        args.extend([
            OsString::from("pull"),
            OsString::from(remote),
            local.as_os_str().to_os_string(),
        ]);
        self.run(args, cancellation)
    }

    pub fn push(
        &self,
        local: &Path,
        remote: &str,
        cancellation: Option<&AtomicBool>,
    ) -> Result<CommandOutput, AdbError> {
        let metadata = std::fs::metadata(local)?;
        if !metadata.is_file() {
            return Err(AdbError::InvalidOutput);
        }
        let mut args = self.serial_arguments();
        args.extend([
            OsString::from("push"),
            local.as_os_str().to_os_string(),
            OsString::from(remote),
        ]);
        self.run(args, cancellation)
    }

    pub fn run<I, S>(
        &self,
        arguments: I,
        cancellation: Option<&AtomicBool>,
    ) -> Result<CommandOutput, AdbError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let arguments = arguments
            .into_iter()
            .map(|argument| argument.as_ref().to_os_string())
            .collect::<Vec<_>>();
        run_bounded(
            &self.executable,
            &arguments,
            self.timeout,
            self.output_limit,
            cancellation,
        )
    }

    fn serial_arguments(&self) -> Vec<OsString> {
        self.serial.as_ref().map_or_else(Vec::new, |serial| {
            vec![OsString::from("-s"), OsString::from(serial)]
        })
    }
}

fn run_bounded(
    executable: &Path,
    arguments: &[OsString],
    timeout: Duration,
    output_limit: usize,
    cancellation: Option<&AtomicBool>,
) -> Result<CommandOutput, AdbError> {
    let mut command = Command::new(executable);
    command
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn().map_err(|source| AdbError::Spawn {
        path: executable.display().to_string(),
        source,
    })?;
    let stdout = child.stdout.take().expect("stdout was piped");
    let stderr = child.stderr.take().expect("stderr was piped");
    let stdout_reader = bounded_reader(stdout, output_limit);
    let stderr_reader = bounded_reader(stderr, output_limit);
    let started = Instant::now();
    let status = loop {
        if cancellation.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stdout_reader.join();
            let _ = stderr_reader.join();
            return Err(AdbError::Cancelled);
        }
        if started.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stdout_reader.join();
            let _ = stderr_reader.join();
            return Err(AdbError::Timeout {
                seconds: timeout.as_secs(),
            });
        }
        if let Some(status) = child.try_wait()? {
            break status;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let stdout = stdout_reader
        .join()
        .map_err(|_| std::io::Error::other("stdout reader panicked"))??;
    let stderr = stderr_reader
        .join()
        .map_err(|_| std::io::Error::other("stderr reader panicked"))??;
    if stdout.overflow || stderr.overflow {
        return Err(AdbError::OutputLimit {
            limit: output_limit,
        });
    }
    let stdout = String::from_utf8_lossy(&stdout.bytes).into_owned();
    let stderr = String::from_utf8_lossy(&stderr.bytes).into_owned();
    let status = status.code().unwrap_or(-1);
    if status != 0 {
        let message = if stderr.trim().is_empty() {
            stdout.trim().to_owned()
        } else {
            stderr.trim().to_owned()
        };
        return Err(AdbError::Exit { status, message });
    }
    Ok(CommandOutput {
        status,
        stdout,
        stderr,
    })
}

fn bounded_reader(
    mut reader: impl Read + Send + 'static,
    limit: usize,
) -> std::thread::JoinHandle<Result<BoundedRead, std::io::Error>> {
    std::thread::spawn(move || {
        let mut result = BoundedRead {
            bytes: Vec::with_capacity(limit.min(64 * 1024)),
            overflow: false,
        };
        let mut chunk = [0_u8; 8192];
        loop {
            let read = reader.read(&mut chunk)?;
            if read == 0 {
                return Ok(result);
            }
            let remaining = limit.saturating_sub(result.bytes.len());
            let retained = read.min(remaining);
            result.bytes.extend_from_slice(&chunk[..retained]);
            result.overflow |= retained < read;
        }
    })
}

struct BoundedRead {
    bytes: Vec<u8>,
    overflow: bool,
}

pub fn parse_devices(output: &str) -> Option<Vec<AdbDevice>> {
    if !output
        .lines()
        .any(|line| line.starts_with("List of devices"))
    {
        return None;
    }
    let mut devices = Vec::new();
    for line in output.lines().map(str::trim) {
        if line.is_empty() || line.starts_with("List of devices") || line.starts_with('*') {
            continue;
        }
        let mut fields = line.split_whitespace();
        let Some(serial) = fields.next() else {
            continue;
        };
        let Some(state) = fields.next() else { continue };
        let properties = fields
            .filter_map(|field| field.split_once(':'))
            .collect::<std::collections::HashMap<_, _>>();
        devices.push(AdbDevice {
            serial: serial.to_owned(),
            state: state.to_owned(),
            model: properties.get("model").map(|value| (*value).to_owned()),
            product: properties.get("product").map(|value| (*value).to_owned()),
            transport_id: properties
                .get("transport_id")
                .map(|value| (*value).to_owned()),
        });
    }
    Some(devices)
}

pub fn parse_packages(output: &str) -> Vec<String> {
    let mut packages = output
        .lines()
        .filter_map(|line| line.trim().strip_prefix("package:"))
        .map(str::trim)
        .filter(|package| !package.is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    packages.sort();
    packages.dedup();
    packages
}

pub fn parse_processes(output: &str) -> Vec<AdbProcess> {
    let lines = output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>();
    let Some(header) = lines.first() else {
        return Vec::new();
    };
    let columns = header.split_whitespace().collect::<Vec<_>>();
    let pid_index = columns
        .iter()
        .position(|column| column.eq_ignore_ascii_case("PID"));
    let user_index = columns
        .iter()
        .position(|column| column.eq_ignore_ascii_case("USER"));
    let name_index = columns.iter().rposition(|column| {
        column.eq_ignore_ascii_case("NAME") || column.eq_ignore_ascii_case("CMD")
    });
    let mut processes = Vec::new();
    for line in lines.into_iter().skip(1) {
        let fields = line.split_whitespace().collect::<Vec<_>>();
        let pid = pid_index
            .and_then(|index| fields.get(index))
            .or_else(|| {
                fields
                    .iter()
                    .find(|field| field.bytes().all(|byte| byte.is_ascii_digit()))
            })
            .and_then(|pid| pid.parse::<u32>().ok());
        let Some(pid) = pid else { continue };
        let name = name_index
            .and_then(|index| fields.get(index))
            .or_else(|| fields.last())
            .copied()
            .unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        processes.push(AdbProcess {
            pid,
            name: name.to_owned(),
            user: user_index
                .and_then(|index| fields.get(index))
                .map(|user| (*user).to_owned()),
        });
    }
    processes.sort_by_key(|process| process.pid);
    processes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_devices_with_states_and_metadata() {
        let output = "List of devices attached\nABC\tdevice product:p model:Pixel_8 transport_id:1\nXYZ unauthorized usb:2\n";
        let devices = parse_devices(output).unwrap();
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].serial, "ABC");
        assert_eq!(devices[0].model.as_deref(), Some("Pixel_8"));
        assert_eq!(devices[1].state, "unauthorized");
        assert!(parse_devices("not adb").is_none());
    }

    #[test]
    fn parses_packages_and_common_android_ps_layouts() {
        assert_eq!(
            parse_packages("package:z\nnoise\npackage:a\npackage:a\n"),
            ["a", "z"]
        );
        let processes = parse_processes(
            "USER PID PPID VSZ RSS WCHAN ADDR S NAME\nu0_a1 123 1 0 0 0 0 S com.example\nroot 7 2 0 0 0 0 S adbd\n",
        );
        assert_eq!(processes[0].pid, 7);
        assert_eq!(processes[1].name, "com.example");
    }

    #[test]
    fn client_constructs_serial_scoped_argument_prefix() {
        let client = AdbClient::new("adb")
            .unwrap()
            .with_serial(Some("SERIAL".to_owned()));
        assert_eq!(client.serial_arguments(), ["-s", "SERIAL"]);
        assert_eq!(client.serial(), Some("SERIAL"));
    }

    #[test]
    fn bounded_reader_drains_input_without_retaining_past_limit() {
        let result = bounded_reader(std::io::Cursor::new(vec![7_u8; 32]), 8)
            .join()
            .unwrap()
            .unwrap();
        assert_eq!(result.bytes, vec![7_u8; 8]);
        assert!(result.overflow);
    }
}
