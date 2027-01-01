use super::*;
#[test]
fn process_audit_records_verified_prefix_failure_and_cancellation() {
    let outcome = ProcessWriteOutcome {
        pid: 42,
        completed: vec![CompletedProcessWrite {
            range: ProcessWriteRange {
                address: 4096,
                module: "module\nname".into(),
                expected: vec![0],
                replacement: vec![1],
            },
            executable: true,
        }],
        failure: Some((8192, "changed\nbytes".into())),
        cancelled: true,
    };
    let mut log = Vec::new();
    write_process_write_outcome(&mut log, &outcome, "123.456").unwrap();
    let text = String::from_utf8(log).unwrap();
    assert_eq!(text.lines().count(), 3);
    assert!(text.contains("123.456 status=verified pid=42"));
    assert!(text.contains("executable=true old=00 new=01"));
    assert!(text.contains("status=rejected pid=42 address=0x0000000000002000"));
    assert!(text.contains("status=cancelled pid=42 completed_ranges=1"));
}
#[test]
fn device_audit_records_exact_offset_and_lock_flags() {
    let outcome = DeviceWriteOutcome {
        path: "test-only".into(),
        completed: vec![CompletedDeviceWrite {
            range: DeviceWriteRange {
                offset: 512,
                expected: vec![0],
                replacement: vec![1],
            },
            volume_locked: true,
            volume_dismounted: false,
        }],
        failure: None,
        cancelled: true,
    };
    let mut log = Vec::new();
    write_device_write_outcome(&mut log, &outcome, "123.456").unwrap();
    let text = String::from_utf8(log).unwrap();
    assert!(
        text.contains(
            "offset=0x0000000000000200 bytes=1 locked=true dismounted=false old=00 new=01"
        )
    );
    assert!(text.contains("status=cancelled"));
    assert_eq!(text.lines().count(), 2);
}
#[test]
fn audit_propagates_writer_failure() {
    struct Broken;
    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("audit unavailable"))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let outcome = ProcessWriteOutcome {
        pid: 42,
        completed: vec![],
        failure: None,
        cancelled: true,
    };
    assert!(write_process_write_outcome(&mut Broken, &outcome, "0.0").is_err());
}
