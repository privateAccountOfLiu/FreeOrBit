use super::*;
fn process() -> ProcessWritePlan {
    ProcessWritePlan {
        session_id: SessionId::new(),
        revision: 1,
        source_generation: 2,
        pid: 42,
        ranges: vec![ProcessWriteRange {
            address: 4096,
            module: "target".into(),
            expected: vec![0],
            replacement: vec![1],
        }],
        acknowledged: true,
        confirmation: "WRITE 42".into(),
    }
}
fn device() -> DeviceWritePlan {
    DeviceWritePlan {
        session_id: SessionId::new(),
        revision: 1,
        source_generation: 2,
        path: "test-only".into(),
        sector_size: 4,
        ranges: vec![DeviceWriteRange {
            offset: 4096,
            expected: vec![0; 4],
            replacement: vec![1; 4],
        }],
        lock_volume: false,
        dismount_volume: false,
        acknowledged: true,
        confirmation: "WRITE DISK".into(),
    }
}
#[test]
fn process_requires_exact_confirmation_and_current_owner() {
    let mut plan = process();
    assert!(plan.authorize(Some(plan.owner())).is_ok());
    assert!(plan.authorize(None).is_err());
    let mut stale = plan.owner();
    stale.source_generation += 1;
    assert!(plan.authorize(Some(stale)).is_err());
    stale = plan.owner();
    stale.revision += 1;
    assert!(plan.authorize(Some(stale)).is_err());
    plan.confirmation = "WRITE 43".into();
    assert!(plan.authorize(Some(plan.owner())).is_err());
    plan.confirmation = "WRITE 42".into();
    plan.acknowledged = false;
    assert!(plan.authorize(Some(plan.owner())).is_err());
}
#[test]
fn process_rejects_empty_mismatched_overlapping_and_oversized_ranges() {
    let mut plan = process();
    plan.ranges[0].replacement.clear();
    assert!(plan.authorize(Some(plan.owner())).is_err());
    plan = process();
    plan.ranges[0].address = u64::MAX;
    assert!(plan.authorize(Some(plan.owner())).is_err());
    plan = process();
    plan.ranges.push(plan.ranges[0].clone());
    assert!(plan.authorize(Some(plan.owner())).is_err());
    plan = process();
    plan.ranges[0].expected = vec![0; MAX_PROCESS_WRITE_BYTES as usize + 1];
    plan.ranges[0].replacement = vec![1; MAX_PROCESS_WRITE_BYTES as usize + 1];
    assert!(plan.authorize(Some(plan.owner())).is_err());
    plan.ranges.clear();
    assert!(plan.authorize(Some(plan.owner())).is_err());
}
#[test]
fn device_requires_admin_confirmation_and_owner() {
    let mut plan = device();
    assert!(plan.authorize(Some(plan.owner()), true).is_ok());
    assert!(plan.authorize(Some(plan.owner()), false).is_err());
    assert!(plan.authorize(None, true).is_err());
    plan.confirmation = "write disk".into();
    assert!(plan.authorize(Some(plan.owner()), true).is_err());
    plan.confirmation = "WRITE DISK".into();
    plan.acknowledged = false;
    assert!(plan.authorize(Some(plan.owner()), true).is_err());
}
#[test]
fn device_rejects_unaligned_ranges_zero_sector_and_unlocked_dismount() {
    let mut plan = device();
    plan.sector_size = 0;
    assert!(plan.authorize(Some(plan.owner()), true).is_err());
    plan = device();
    plan.ranges[0].offset += 1;
    assert!(plan.authorize(Some(plan.owner()), true).is_err());
    plan = device();
    plan.ranges[0].replacement.pop();
    assert!(plan.authorize(Some(plan.owner()), true).is_err());
    plan = device();
    plan.dismount_volume = true;
    assert!(plan.authorize(Some(plan.owner()), true).is_err());
    plan.lock_volume = true;
    assert!(plan.authorize(Some(plan.owner()), true).is_ok());
}
