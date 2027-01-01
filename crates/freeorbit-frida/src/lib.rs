use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::Deserialize;
use thiserror::Error;

const DEFAULT_OUTPUT_LIMIT: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FridaDevice {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub os: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FridaProcess {
    pub pid: u32,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchMode {
    Attach,
    Spawn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltinAgent {
    ModuleInventory,
    Il2CppSummary,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug, Clone)]
pub struct FridaClient {
    executable: PathBuf,
    device: Option<String>,
    timeout: Duration,
    output_limit: usize,
}

#[derive(Debug, Error)]
pub enum FridaError {
    #[error("Frida executable path is empty")]
    EmptyExecutable,
    #[error("Frida command timed out after {seconds} seconds")]
    Timeout { seconds: u64 },
    #[error("Frida command was cancelled")]
    Cancelled,
    #[error("Frida output exceeded the {limit}-byte limit")]
    OutputLimit { limit: usize },
    #[error("could not start Frida executable {path}: {source}")]
    Spawn {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("Frida I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("Frida exited with code {status}: {message}")]
    Exit { status: i32, message: String },
    #[error("Frida returned invalid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid Frida argument: {0}")]
    InvalidArgument(&'static str),
    #[error("Frida dump output is missing or invalid")]
    InvalidDump,
}

impl FridaClient {
    pub fn new(executable: impl Into<PathBuf>) -> Result<Self, FridaError> {
        let executable = executable.into();
        if executable.as_os_str().is_empty() {
            return Err(FridaError::EmptyExecutable);
        }
        Ok(Self {
            executable,
            device: None,
            timeout: Duration::from_secs(30),
            output_limit: DEFAULT_OUTPUT_LIMIT,
        })
    }

    pub fn with_device(mut self, device: Option<String>) -> Self {
        self.device = device.filter(|value| !value.trim().is_empty());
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

    pub fn version(&self, cancellation: Option<&AtomicBool>) -> Result<String, FridaError> {
        Ok(self
            .run_tool(
                &self.executable,
                [OsString::from("--version")],
                cancellation,
            )?
            .stdout
            .trim()
            .to_owned())
    }

    pub fn devices(
        &self,
        cancellation: Option<&AtomicBool>,
    ) -> Result<Vec<FridaDevice>, FridaError> {
        let output = self.run_sibling(
            "frida-ls-devices",
            std::iter::empty::<OsString>(),
            cancellation,
        )?;
        Ok(parse_devices(&output.stdout))
    }

    pub fn processes(
        &self,
        applications_only: bool,
        cancellation: Option<&AtomicBool>,
    ) -> Result<Vec<FridaProcess>, FridaError> {
        let mut arguments = Vec::new();
        if let Some(device) = &self.device {
            arguments.extend([OsString::from("-D"), OsString::from(device)]);
        }
        if applications_only {
            arguments.push(OsString::from("-a"));
        }
        arguments.extend([OsString::from("--json"), OsString::from("-e")]);
        let output = self.run_sibling("frida-ps", arguments, cancellation)?;
        Ok(parse_processes_json(&output.stdout)?)
    }

    pub fn run_script(
        &self,
        mode: LaunchMode,
        target: &str,
        spawn_arguments: &[String],
        script: &Path,
        quiet_timeout: Duration,
        cancellation: Option<&AtomicBool>,
    ) -> Result<CommandOutput, FridaError> {
        let arguments = script_arguments(
            self.device.as_deref(),
            mode,
            target,
            spawn_arguments,
            script,
            quiet_timeout,
        )?;
        self.run(arguments, cancellation)
    }

    pub fn dump_memory(
        &self,
        target: &str,
        address: u64,
        size: usize,
        cancellation: Option<&AtomicBool>,
    ) -> Result<Vec<u8>, FridaError> {
        if size == 0 || size > 1024 * 1024 {
            return Err(FridaError::InvalidArgument(
                "dump size must be between 1 byte and 1 MiB",
            ));
        }
        let path = std::env::temp_dir().join(format!(
            "freeorbit-frida-dump-{}-{}.js",
            std::process::id(),
            unique_suffix()
        ));
        let script = format!(
            "const a=ptr(\"0x{address:X}\");const b=new Uint8Array(a.readByteArray({size}));let h=\"\";for(let i=0;i<b.length;i++){{h+=b[i].toString(16).padStart(2,\"0\");}}console.log(\"FREEORBIT_DUMP_HEX:\"+h);"
        );
        std::fs::write(&path, script)?;
        let result = self.run_script(
            LaunchMode::Attach,
            target,
            &[],
            &path,
            Duration::from_secs(20),
            cancellation,
        );
        let _ = std::fs::remove_file(&path);
        let output = result?;
        parse_dump_output(&output.stdout).ok_or(FridaError::InvalidDump)
    }

    pub fn dump_module_memory(
        &self,
        target: &str,
        module: &str,
        rva: u64,
        size: usize,
        cancellation: Option<&AtomicBool>,
    ) -> Result<(Vec<u8>, u64), FridaError> {
        if module.trim().is_empty() {
            return Err(FridaError::InvalidArgument("module name is empty"));
        }
        if size == 0 || size > 1024 * 1024 {
            return Err(FridaError::InvalidArgument(
                "dump size must be between 1 byte and 1 MiB",
            ));
        }
        let module_json = serde_json::to_string(module.trim())?;
        let script = format!(
            "const n={module_json};const m=Process.enumerateModules().find(x=>x.name.toLowerCase()===n.toLowerCase());if(!m)throw new Error('module not found: '+n);const a=m.base.add(0x{rva:X});const b=new Uint8Array(a.readByteArray({size}));let h='';for(let i=0;i<b.length;i++){{h+=b[i].toString(16).padStart(2,'0');}}console.log('FREEORBIT_DUMP_RVA:'+a.toString()+':'+h);"
        );
        let output = self.run_temporary_script(target, &script, cancellation)?;
        parse_rva_dump_output(&output.stdout).ok_or(FridaError::InvalidDump)
    }

    pub fn run_builtin_agent(
        &self,
        target: &str,
        agent: BuiltinAgent,
        cancellation: Option<&AtomicBool>,
    ) -> Result<String, FridaError> {
        let body = match agent {
            BuiltinAgent::ModuleInventory => {
                r#"
const items=Process.enumerateModules().slice(0,512).map(m=>({name:m.name,base:m.base.toString(),size:m.size,path:m.path}));
console.log("FREEORBIT_AGENT_JSON:"+JSON.stringify({kind:"modules",truncated:Process.enumerateModules().length>512,items:items}));
"#
            }
            BuiltinAgent::Il2CppSummary => {
                r#"
const modules=Process.enumerateModules();
const m=modules.find(x=>{const n=x.name.toLowerCase();return n.includes("il2cpp")||n.includes("gameassembly");});
if(!m)throw new Error("No libil2cpp.so or GameAssembly module found");
const all=m.enumerateExports();
const names=all.filter(x=>x.name.startsWith("il2cpp_")).slice(0,4096).map(x=>({name:x.name,address:x.address.toString(),type:x.type}));
console.log("FREEORBIT_AGENT_JSON:"+JSON.stringify({kind:"il2cpp",module:{name:m.name,base:m.base.toString(),size:m.size,path:m.path},exportCount:all.length,il2cppExportCount:names.length,truncated:all.filter(x=>x.name.startsWith("il2cpp_")).length>4096,exports:names}));
"#
            }
        };
        let output = self.run_temporary_script(target, body, cancellation)?;
        parse_agent_output(&output.stdout).ok_or(FridaError::InvalidDump)
    }

    fn run_temporary_script(
        &self,
        target: &str,
        script: &str,
        cancellation: Option<&AtomicBool>,
    ) -> Result<CommandOutput, FridaError> {
        let path = std::env::temp_dir().join(format!(
            "freeorbit-frida-agent-{}-{}.js",
            std::process::id(),
            unique_suffix()
        ));
        std::fs::write(&path, script)?;
        let result = self.run_script(
            LaunchMode::Attach,
            target,
            &[],
            &path,
            Duration::from_secs(20),
            cancellation,
        );
        let _ = std::fs::remove_file(path);
        result
    }

    pub fn run<I, S>(
        &self,
        arguments: I,
        cancellation: Option<&AtomicBool>,
    ) -> Result<CommandOutput, FridaError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        self.run_tool(&self.executable, arguments, cancellation)
    }

    fn run_sibling<I, S>(
        &self,
        name: &str,
        arguments: I,
        cancellation: Option<&AtomicBool>,
    ) -> Result<CommandOutput, FridaError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        self.run_tool(
            &sibling_tool(&self.executable, name),
            arguments,
            cancellation,
        )
    }

    fn run_tool<I, S>(
        &self,
        executable: &Path,
        arguments: I,
        cancellation: Option<&AtomicBool>,
    ) -> Result<CommandOutput, FridaError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let arguments = arguments
            .into_iter()
            .map(|value| value.as_ref().to_os_string())
            .collect::<Vec<_>>();
        run_bounded(
            executable,
            &arguments,
            self.timeout,
            self.output_limit,
            cancellation,
        )
    }
}

fn unique_suffix() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
}

pub fn parse_dump_output(output: &str) -> Option<Vec<u8>> {
    const MARKER: &str = "FREEORBIT_DUMP_HEX:";
    let encoded = output
        .lines()
        .find_map(|line| line.find(MARKER).map(|index| &line[index + MARKER.len()..]))?
        .trim();
    if encoded.is_empty() || encoded.len() % 2 != 0 || encoded.len() > 2 * 1024 * 1024 {
        return None;
    }
    (0..encoded.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&encoded[index..index + 2], 16).ok())
        .collect()
}

pub fn parse_rva_dump_output(output: &str) -> Option<(Vec<u8>, u64)> {
    const MARKER: &str = "FREEORBIT_DUMP_RVA:";
    let encoded = output
        .lines()
        .find_map(|line| line.find(MARKER).map(|index| &line[index + MARKER.len()..]))?
        .trim();
    let (address, hex) = encoded.split_once(':')?;
    let address = u64::from_str_radix(address.trim().trim_start_matches("0x"), 16).ok()?;
    parse_dump_output(&format!("FREEORBIT_DUMP_HEX:{hex}")).map(|bytes| (bytes, address))
}

pub fn parse_agent_output(output: &str) -> Option<String> {
    const MARKER: &str = "FREEORBIT_AGENT_JSON:";
    let encoded = output
        .lines()
        .find_map(|line| line.find(MARKER).map(|index| &line[index + MARKER.len()..]))?
        .trim();
    if encoded.is_empty() || encoded.len() > DEFAULT_OUTPUT_LIMIT {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(encoded).ok()?;
    serde_json::to_string_pretty(&value).ok()
}

fn script_arguments(
    device: Option<&str>,
    mode: LaunchMode,
    target: &str,
    spawn_arguments: &[String],
    script: &Path,
    quiet_timeout: Duration,
) -> Result<Vec<OsString>, FridaError> {
    let target = target.trim();
    if target.is_empty() {
        return Err(FridaError::InvalidArgument("target is empty"));
    }
    if spawn_arguments.len() > 32
        || spawn_arguments.iter().map(String::len).sum::<usize>() > 8 * 1024
    {
        return Err(FridaError::InvalidArgument(
            "spawn arguments exceed 32 items or 8 KiB",
        ));
    }
    let metadata = std::fs::metadata(script)?;
    if !metadata.is_file() {
        return Err(FridaError::InvalidArgument("script is not a regular file"));
    }
    if metadata.len() > 1024 * 1024 {
        return Err(FridaError::InvalidArgument(
            "script exceeds the 1 MiB limit",
        ));
    }
    if !script
        .extension()
        .and_then(OsStr::to_str)
        .is_some_and(|extension| extension.eq_ignore_ascii_case("js"))
    {
        return Err(FridaError::InvalidArgument(
            "script must use the .js extension",
        ));
    }
    let mut arguments = Vec::new();
    if let Some(device) = device.filter(|value| !value.trim().is_empty()) {
        arguments.extend([OsString::from("-D"), OsString::from(device)]);
    }
    match mode {
        LaunchMode::Attach if target.bytes().all(|byte| byte.is_ascii_digit()) => {
            arguments.extend([OsString::from("-p"), OsString::from(target)]);
        }
        LaunchMode::Attach => {
            arguments.extend([OsString::from("-N"), OsString::from(target)]);
        }
        LaunchMode::Spawn => {
            arguments.extend([OsString::from("-f"), OsString::from(target)]);
        }
    }
    arguments.extend([
        OsString::from("-l"),
        script.as_os_str().to_os_string(),
        OsString::from("-q"),
        OsString::from("-t"),
        OsString::from(quiet_timeout.as_secs().clamp(1, 300).to_string()),
        OsString::from("--exit-on-error"),
        OsString::from("--no-auto-reload"),
    ]);
    if mode == LaunchMode::Spawn {
        arguments.push(OsString::from("--kill-on-exit"));
        arguments.push(OsString::from("--"));
        arguments.extend(
            spawn_arguments
                .iter()
                .filter(|argument| !argument.is_empty())
                .map(OsString::from),
        );
    }
    Ok(arguments)
}

fn sibling_tool(executable: &Path, name: &str) -> PathBuf {
    let extension = executable.extension().and_then(OsStr::to_str);
    let file_name = extension.map_or_else(
        || OsString::from(name),
        |extension| OsString::from(format!("{name}.{extension}")),
    );
    if let Some(parent) = executable
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        parent.join(file_name)
    } else {
        PathBuf::from(file_name)
    }
}

fn run_bounded(
    executable: &Path,
    arguments: &[OsString],
    timeout: Duration,
    output_limit: usize,
    cancellation: Option<&AtomicBool>,
) -> Result<CommandOutput, FridaError> {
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
    let mut child = command.spawn().map_err(|source| FridaError::Spawn {
        path: executable.display().to_string(),
        source,
    })?;
    let stdout = bounded_reader(child.stdout.take().expect("stdout was piped"), output_limit);
    let stderr = bounded_reader(child.stderr.take().expect("stderr was piped"), output_limit);
    let started = Instant::now();
    let status = loop {
        if cancellation.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stdout.join();
            let _ = stderr.join();
            return Err(FridaError::Cancelled);
        }
        if started.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stdout.join();
            let _ = stderr.join();
            return Err(FridaError::Timeout {
                seconds: timeout.as_secs(),
            });
        }
        if let Some(status) = child.try_wait()? {
            break status;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let stdout = stdout
        .join()
        .map_err(|_| std::io::Error::other("stdout reader panicked"))??;
    let stderr = stderr
        .join()
        .map_err(|_| std::io::Error::other("stderr reader panicked"))??;
    if stdout.overflow || stderr.overflow {
        return Err(FridaError::OutputLimit {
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
        return Err(FridaError::Exit { status, message });
    }
    Ok(CommandOutput {
        status,
        stdout,
        stderr,
    })
}

struct BoundedRead {
    bytes: Vec<u8>,
    overflow: bool,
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
            let retained = read.min(limit.saturating_sub(result.bytes.len()));
            result.bytes.extend_from_slice(&chunk[..retained]);
            result.overflow |= retained < read;
        }
    })
}

pub fn parse_devices(output: &str) -> Vec<FridaDevice> {
    output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with("Id ") && !line.starts_with("--"))
        .filter_map(|line| {
            let fields = split_table_columns(line);
            (fields.len() >= 4).then(|| FridaDevice {
                id: fields[0].to_owned(),
                kind: fields[1].to_owned(),
                name: fields[2].to_owned(),
                os: fields[3..].join(" "),
            })
        })
        .collect()
}

pub fn parse_processes(output: &str) -> Vec<FridaProcess> {
    let mut processes = output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with("PID ") && !line.starts_with("--"))
        .filter_map(|line| {
            let fields = split_table_columns(line);
            let (pid, name) = (fields.first()?, fields.get(1)?);
            Some(FridaProcess {
                pid: pid.parse().ok()?,
                name: (*name).to_owned(),
            })
        })
        .collect::<Vec<_>>();
    processes.sort_by_key(|process| process.pid);
    processes
}

#[derive(Deserialize)]
struct JsonProcess {
    pid: u32,
    name: String,
}

pub fn parse_processes_json(output: &str) -> Result<Vec<FridaProcess>, serde_json::Error> {
    let mut processes = serde_json::from_str::<Vec<JsonProcess>>(output)?
        .into_iter()
        .map(|process| FridaProcess {
            pid: process.pid,
            name: process.name,
        })
        .collect::<Vec<_>>();
    processes.sort_by_key(|process| process.pid);
    Ok(processes)
}

fn split_table_columns(line: &str) -> Vec<&str> {
    let mut columns = Vec::new();
    let mut start = 0;
    let mut whitespace_start = None;
    let mut whitespace_count = 0;
    for (index, character) in line.char_indices() {
        if character == '\t' || character == ' ' {
            whitespace_start.get_or_insert(index);
            whitespace_count += if character == '\t' { 2 } else { 1 };
            continue;
        }
        if whitespace_count >= 2 {
            let end = whitespace_start.expect("whitespace run has a start");
            if start < end {
                columns.push(line[start..end].trim());
            }
            start = index;
        }
        whitespace_start = None;
        whitespace_count = 0;
    }
    if start < line.len() {
        columns.push(line[start..].trim());
    }
    columns
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sibling_tools_follow_configured_directory_and_extension() {
        assert_eq!(
            sibling_tool(Path::new(r"C:\tools\frida.exe"), "frida-ps"),
            PathBuf::from(r"C:\tools\frida-ps.exe")
        );
        assert_eq!(
            sibling_tool(Path::new("frida"), "frida-ps"),
            PathBuf::from("frida-ps")
        );
    }

    #[test]
    fn parses_device_and_process_tables() {
        let devices = parse_devices(
            "Id     Type    Name          OS\n--     ----    ----          --\nlocal  local   Local System  Windows 11\nusb    usb     Pixel 8       Android 14\n",
        );
        assert_eq!(devices[0].name, "Local System");
        assert_eq!(devices[1].id, "usb");
        let processes = parse_processes("PID  Name\n---  ----\n42   App One\n7    adbd\n");
        assert_eq!(processes[0].pid, 7);
        assert_eq!(processes[1].name, "App One");
        let processes =
            parse_processes_json(r#"[{"pid":42,"name":"App One"},{"pid":7,"name":"adbd"}]"#)
                .unwrap();
        assert_eq!(processes[0].pid, 7);
        assert!(parse_processes_json("not json").is_err());
    }

    #[test]
    fn bounded_reader_drains_after_retention_limit() {
        let result = bounded_reader(std::io::Cursor::new(vec![1_u8; 64]), 4)
            .join()
            .unwrap()
            .unwrap();
        assert_eq!(result.bytes.len(), 4);
        assert!(result.overflow);
    }

    #[test]
    fn script_arguments_are_explicit_and_target_aware() {
        let path =
            std::env::temp_dir().join(format!("freeorbit-frida-script-{}.js", std::process::id()));
        std::fs::write(&path, "send('ok');").unwrap();
        let pid = script_arguments(
            Some("SERIAL"),
            LaunchMode::Attach,
            "123",
            &[],
            &path,
            Duration::from_secs(10),
        )
        .unwrap();
        assert_eq!(pid[0..4], ["-D", "SERIAL", "-p", "123"]);
        assert!(pid.iter().any(|argument| argument == "--exit-on-error"));
        let name = script_arguments(
            None,
            LaunchMode::Attach,
            "com.example.app",
            &[],
            &path,
            Duration::from_secs(10),
        )
        .unwrap();
        assert_eq!(name[0..2], ["-N", "com.example.app"]);
        let spawn = script_arguments(
            None,
            LaunchMode::Spawn,
            "com.example.app",
            &["--flag with spaces".to_owned()],
            &path,
            Duration::from_secs(10),
        )
        .unwrap();
        assert_eq!(spawn[0..2], ["-f", "com.example.app"]);
        assert!(spawn.iter().any(|argument| argument == "--kill-on-exit"));
        assert_eq!(spawn.last().unwrap(), "--flag with spaces");
        assert_eq!(spawn[spawn.len() - 2], "--");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn dump_output_parser_is_bounded_and_strict() {
        assert_eq!(
            parse_dump_output("noise\nFREEORBIT_DUMP_HEX:00a5FF\n"),
            Some(vec![0x00, 0xA5, 0xFF])
        );
        assert_eq!(parse_dump_output("FREEORBIT_DUMP_HEX:0"), None);
        assert_eq!(parse_dump_output("FREEORBIT_DUMP_HEX:GG"), None);
        assert_eq!(parse_dump_output("no marker"), None);
    }

    #[test]
    fn rva_and_builtin_agent_markers_are_strict() {
        assert_eq!(
            parse_rva_dump_output("FREEORBIT_DUMP_RVA:0x7FF0:4d5a"),
            Some((vec![0x4D, 0x5A], 0x7FF0))
        );
        assert!(parse_rva_dump_output("FREEORBIT_DUMP_RVA:nope:4d5a").is_none());
        let pretty =
            parse_agent_output("noise\nFREEORBIT_AGENT_JSON:{\"kind\":\"modules\",\"items\":[]}\n")
                .unwrap();
        assert!(pretty.contains("\"kind\": \"modules\""));
        assert!(parse_agent_output("FREEORBIT_AGENT_JSON:not-json").is_none());
    }
}
