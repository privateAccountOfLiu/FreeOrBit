use std::sync::Arc;

use freeorbit_core::{
    Document, FieldStatus, MemorySource, ParseLimits, load_template_json, match_template,
    parse_document_with_template,
};

fn document(data: Vec<u8>) -> Document {
    Document::new(Arc::new(MemorySource::new(data)))
}

#[test]
fn terraria_v319_template_maps_decrypted_fixed_prefix_and_rejects_wrong_layouts() {
    let compiled = load_template_json(include_str!(
        "../../../examples/terraria-plr-v319/terraria-plr-v319.json"
    ))
    .unwrap();
    let name = b"Terra";
    let base = 25 + name.len();
    let mut bytes = vec![0_u8; base + 2696];
    bytes[0..4].copy_from_slice(&319_i32.to_le_bytes());
    bytes[4..11].copy_from_slice(b"relogic");
    bytes[11] = 3;
    bytes[24] = name.len() as u8;
    bytes[25..base].copy_from_slice(name);
    bytes[base + 19..base + 23].copy_from_slice(&400_i32.to_le_bytes());
    bytes[base + 229..base + 233].copy_from_slice(&42_i32.to_le_bytes());
    bytes[base + 233..base + 237].copy_from_slice(&99_i32.to_le_bytes());
    bytes[base + 2340..base + 2344].copy_from_slice(&7_i32.to_le_bytes());
    bytes[base + 2344..base + 2348].copy_from_slice(&600_i32.to_le_bytes());
    bytes[base + 2692..base + 2696].copy_from_slice(&(-1_i32).to_le_bytes());
    bytes.extend([0_u8; 964]);

    let sample = document(bytes.clone());
    assert!(match_template(&sample, None, &compiled));
    let mut wrong_file_type = bytes.clone();
    wrong_file_type[11] = 2;
    assert!(!match_template(&document(wrong_file_type), None, &compiled));
    let analysis = parse_document_with_template(&sample, &compiled, ParseLimits::default());
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    let find = |path: &str| {
        fn walk<'a>(
            fields: &'a [freeorbit_core::StructureField],
            path: &str,
        ) -> Option<&'a freeorbit_core::StructureField> {
            fields.iter().find_map(|field| {
                (field.path == path)
                    .then_some(field)
                    .or_else(|| walk(&field.children, path))
            })
        }
        walk(&analysis.fields, path)
    };
    assert_eq!(find("version_319.name").unwrap().value, "Terra");
    assert_eq!(find("version_319.player_data").unwrap().offset, base as u64);
    assert_eq!(find("version_319.player_data.health").unwrap().value, "400");
    assert_eq!(
        find("version_319.player_data.inventory[0].id")
            .unwrap()
            .value,
        "42"
    );
    assert_eq!(
        find("version_319.player_data.inventory[0].count")
            .unwrap()
            .value,
        "99"
    );
    assert_eq!(
        find("version_319.player_data.buffs[0].id").unwrap().value,
        "7"
    );
    assert_eq!(
        find("version_319.player_data.buffs[0].time_ticks")
            .unwrap()
            .value,
        "600"
    );
    assert_eq!(find("version_319.spawn_points").unwrap().size, 4);
    assert_eq!(find("version_319.spawn_points").unwrap().value, "0");
    assert_eq!(find("version_319.one_time_dialogues").unwrap().value, "0");
    for (path, relative_offset, size) in [
        ("colors", 58, 21),
        ("equipment", 79, 100),
        ("dye", 179, 50),
        ("inventory", 229, 500),
        ("coins", 729, 40),
        ("ammo", 769, 40),
        ("misc", 809, 50),
        ("piggy_bank", 859, 360),
        ("safe", 1219, 360),
        ("defenders_forge", 1579, 360),
        ("void_bag", 1939, 400),
        ("buffs", 2340, 352),
    ] {
        let path = format!("version_319.player_data.{path}");
        let field = find(&path).unwrap();
        assert_eq!(field.offset, (base + relative_offset) as u64, "{path}");
        assert_eq!(field.size, size, "{path}");
    }

    bytes[0..4].copy_from_slice(&320_i32.to_le_bytes());
    let newer =
        parse_document_with_template(&document(bytes.clone()), &compiled, ParseLimits::default());
    assert!(newer.fields.iter().all(|field| field.path != "version_319"));
    bytes[0..4].copy_from_slice(&319_i32.to_le_bytes());
    let long_name = vec![b'T'; 130];
    let long_base = 24 + 2 + long_name.len();
    let mut long_bytes = vec![0_u8; long_base + 2696];
    long_bytes[..24].copy_from_slice(&bytes[..24]);
    long_bytes[24..26].copy_from_slice(&[0x82, 0x01]);
    long_bytes[26..long_base].copy_from_slice(&long_name);
    long_bytes[long_base + 19..long_base + 23].copy_from_slice(&500_i32.to_le_bytes());
    long_bytes[long_base + 2692..long_base + 2696].copy_from_slice(&(-1_i32).to_le_bytes());
    long_bytes.extend([0_u8; 964]);
    let long_analysis =
        parse_document_with_template(&document(long_bytes), &compiled, ParseLimits::default());
    assert_eq!(
        long_analysis.status,
        FieldStatus::Complete,
        "{:?}",
        long_analysis.diagnostics
    );
    fn find_nested<'a>(
        fields: &'a [freeorbit_core::StructureField],
        path: &str,
    ) -> Option<&'a freeorbit_core::StructureField> {
        fields.iter().find_map(|field| {
            (field.path == path)
                .then_some(field)
                .or_else(|| find_nested(&field.children, path))
        })
    }
    assert_eq!(
        find_nested(&long_analysis.fields, "version_319.name")
            .unwrap()
            .size,
        132
    );
    assert_eq!(
        find_nested(&long_analysis.fields, "version_319.player_data")
            .unwrap()
            .offset,
        long_base as u64
    );
    assert_eq!(
        find_nested(&long_analysis.fields, "version_319.player_data.health")
            .unwrap()
            .value,
        "500"
    );
}

#[test]
fn terraria_v319_tail_tracks_variable_items_and_rejects_unknown_power() {
    let compiled = load_template_json(include_str!(
        "../../../examples/terraria-plr-v319/terraria-plr-v319.json"
    ))
    .unwrap();
    let mut bytes = vec![0_u8; 26 + 2692];
    bytes[0..4].copy_from_slice(&319_i32.to_le_bytes());
    bytes[4..11].copy_from_slice(b"relogic");
    bytes[11] = 3;
    bytes[24] = 1;
    bytes[25] = b'T';

    bytes.extend(10_i32.to_le_bytes());
    bytes.extend(20_i32.to_le_bytes());
    bytes.extend(30_i32.to_le_bytes());
    bytes.push(6);
    bytes.extend("世界".as_bytes());
    bytes.extend((-1_i32).to_le_bytes());
    bytes.push(1);
    bytes.extend([0_u8; 13]);
    bytes.extend(17_i32.to_le_bytes());
    bytes.extend([0_u8; 16 + 48]);
    bytes.extend(2_i32.to_le_bytes());
    bytes.push(1);
    bytes.extend(123_i32.to_le_bytes());
    bytes.extend(123456_i64.to_le_bytes());
    bytes.extend(9_i32.to_le_bytes());
    bytes.push(0);
    let research_count_offset = bytes.len();
    bytes.extend(1_i32.to_le_bytes());
    bytes.push(6);
    bytes.extend(b"Copper");
    bytes.extend(25_i32.to_le_bytes());
    bytes.push(0b0101);
    bytes.extend(100_i32.to_le_bytes());
    bytes.extend(2_i32.to_le_bytes());
    bytes.push(3);
    bytes.extend(200_i32.to_le_bytes());
    bytes.extend(4_i32.to_le_bytes());
    bytes.push(5);
    bytes.push(1);
    let power_id_offset = bytes.len();
    bytes.extend(14_u16.to_le_bytes());
    bytes.extend(1.5_f32.to_le_bytes());
    bytes.push(0);
    bytes.push(3);
    bytes.extend(2_i32.to_le_bytes());
    bytes.extend([0_u8; 840]);
    bytes.push(2);
    bytes.extend(0.5_f32.to_le_bytes());
    bytes.extend(1_i32.to_le_bytes());
    bytes.extend(300_i32.to_le_bytes());
    bytes.extend(6_i32.to_le_bytes());
    bytes.push(7);
    bytes.extend(1_i32.to_le_bytes());
    bytes.push(5);
    bytes.extend(b"Guide");

    let analysis =
        parse_document_with_template(&document(bytes.clone()), &compiled, ParseLimits::default());
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    fn find<'a>(
        fields: &'a [freeorbit_core::StructureField],
        path: &str,
    ) -> Option<&'a freeorbit_core::StructureField> {
        fields.iter().find_map(|field| {
            (field.path == path)
                .then_some(field)
                .or_else(|| find(&field.children, path))
        })
    }
    let at = |path: &str| find(&analysis.fields, path).unwrap();
    assert_eq!(at("version_319.spawn_points").value, "1");
    assert_eq!(at("version_319.spawn_points[0].world_name").value, "世界");
    assert_eq!(at("version_319.death_state.respawn_timer").value, "123");
    assert_eq!(at("version_319.research[0].item").value, "Copper");
    assert_eq!(at("version_319.research[0].count").value, "25");
    assert_eq!(at("version_319.temporary_slots").value, "2");
    assert_eq!(at("version_319.temporary_slots[2].id").value, "200");
    assert_eq!(at("version_319.creative_powers[0].spawn_rate").value, "1.5");
    assert_eq!(at("version_319.super_cart.unlocked").value, "1");
    assert_eq!(at("version_319.loadouts").size, 840);
    assert_eq!(at("version_319.pending_refunds[0].id").value, "300");
    assert_eq!(at("version_319.one_time_dialogues[0]").value, "Guide");
    assert_eq!(
        at("version_319.one_time_dialogues").offset as usize
            + at("version_319.one_time_dialogues").size as usize,
        bytes.len()
    );

    bytes[power_id_offset..power_id_offset + 2].copy_from_slice(&99_u16.to_le_bytes());
    let unknown =
        parse_document_with_template(&document(bytes.clone()), &compiled, ParseLimits::default());
    assert_eq!(unknown.status, FieldStatus::Invalid);
    assert!(find(&unknown.fields, "version_319.super_cart").is_none());

    bytes[power_id_offset..power_id_offset + 2].copy_from_slice(&14_u16.to_le_bytes());
    bytes[research_count_offset..research_count_offset + 4]
        .copy_from_slice(&(-1_i32).to_le_bytes());
    let negative =
        parse_document_with_template(&document(bytes), &compiled, ParseLimits::default());
    assert_eq!(negative.status, FieldStatus::Invalid);
    assert!(find(&negative.fields, "version_319.temporary_slots").is_none());
}
