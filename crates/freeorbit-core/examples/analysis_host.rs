//! Reference client boundary: one operator-selected regular file, one reply
//! per stdin line. This is not MCP or a network service.
use freeorbit_core::*;
use std::{
    io::{self, BufRead, BufReader, BufWriter, Read, Write},
    path::Path,
};

#[path = "common/selected_file.rs"]
mod selected_file;

fn main() {
    if let Err(error) = run() {
        eprintln!("Analysis host failed: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let usage =
        "usage: analysis_host <regular-file, up to 64 MiB>; requests are JSON Lines on stdin";
    let mut args = std::env::args_os().skip(1);
    let path = args.next().ok_or(usage)?;
    if args.next().is_some() {
        return Err(usage.into());
    }
    let mut host = selected_file::open(Path::new(&path))?;
    serve(
        &mut host,
        BufReader::new(io::stdin().lock()),
        BufWriter::new(io::stdout().lock()),
    )?;
    Ok(())
}

fn serve(
    host: &mut AnalysisHost<impl ByteView>,
    mut input: impl BufRead,
    mut output: impl Write,
) -> io::Result<()> {
    let mut line = Vec::new();
    loop {
        line.clear();
        // Reserve only the capped line plus optional CRLF and one overflow byte.
        if (&mut input)
            .take((MAX_ANALYSIS_HOST_LINE_BYTES + 3) as u64)
            .read_until(b'\n', &mut line)?
            == 0
        {
            return Ok(());
        }
        if line.last() == Some(&b'\n') {
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
        }
        let too_long = line.len() > MAX_ANALYSIS_HOST_LINE_BYTES;
        let response = host.handle_json(&line, None);
        serde_json::to_writer(&mut output, &response)?;
        output.write_all(b"\n")?;
        output.flush()?;
        // Do not keep draining an arbitrarily long hostile line.
        if too_long {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Cursor, sync::Arc};
    const DESCRIBE: &[u8] = b"{\"version\":1,\"operation\":{\"kind\":\"describe\"}}";

    fn empty_host() -> AnalysisHost<DocumentSnapshot> {
        let doc = Document::new(Arc::new(SnapshotSource::new(Vec::new())));
        AnalysisHost::new(
            doc.snapshot(),
            SessionMetadata {
                id: SessionId::new(),
                kind: SessionKind::File,
                address_space: AddressSpace::FileOffset,
                capabilities: SessionCapabilities::READ,
                display_name: String::new(),
                source_generation: 0,
            },
        )
        .unwrap()
    }

    #[test]
    fn malformed_line_isolated_and_limit_excludes_crlf() {
        let mut input = b"{\r\n".to_vec();
        input.extend_from_slice(DESCRIBE);
        input.resize(3 + MAX_ANALYSIS_HOST_LINE_BYTES, b' ');
        input.extend_from_slice(b"\r\n");
        input.extend_from_slice(DESCRIBE); // EOF without a trailing LF is valid.
        let mut output = Vec::new();
        serve(&mut empty_host(), Cursor::new(input), &mut output).unwrap();
        let replies: Vec<AnalysisHostResponse> = output
            .lines()
            .map(|line| serde_json::from_str(&line.unwrap()).unwrap())
            .collect();
        assert_eq!(replies.len(), 3);
        assert!(
            matches!(&replies[0].outcome, AnalysisOutcome::Error(fault) if fault.code == AnalysisErrorCode::InvalidJson)
        );
        assert!(matches!(
            replies[1].outcome,
            AnalysisOutcome::Ok(AnalysisHostResult::Source { .. })
        ));
        assert_eq!(replies[1], replies[2]);
    }

    #[test]
    fn oversized_line_emits_one_fault_without_draining_unbounded_input() {
        let mut input = vec![b' '; MAX_ANALYSIS_HOST_LINE_BYTES + 500];
        input.extend_from_slice(b"\n");
        input.extend_from_slice(DESCRIBE);
        let mut reader = Cursor::new(input);
        let mut output = Vec::new();
        serve(&mut empty_host(), &mut reader, &mut output).unwrap();
        let reply: AnalysisHostResponse = serde_json::from_slice(&output).unwrap();
        assert!(
            matches!(reply.outcome, AnalysisOutcome::Error(fault) if fault.code == AnalysisErrorCode::LimitExceeded)
        );
        assert_eq!(reader.position(), (MAX_ANALYSIS_HOST_LINE_BYTES + 3) as u64);
    }
}
