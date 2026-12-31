use super::*;

#[test]
fn coverage_bands_phases_are_distinct_and_never_read_or_write_default_persistent_masks() {
    let mut first = TextSystem::default();
    let size = (18, 18.0);
    let src = crate::IconSource::Static(&ICON);
    let default = first
        .icon_quad_sized(&ICON, size, [0.0; 2], Facing::Upright)
        .unwrap();
    let mut seen = vec![default.uv];
    for x in -2..=2 {
        for y in -2..=2 {
            let offset = [x as f32 * 0.25, y as f32 * 0.25];
            let band = first
                .icon_quad_coverage_bands(&src, size, [0.0; 2], 1.0, offset)
                .unwrap();
            assert!(!seen.contains(&band.uv), "aliased phase {offset:?}");
            seen.push(band.uv);
            let reused = first
                .icon_quad_coverage_bands(&src, size, [20.0; 2], 1.0, offset)
                .unwrap();
            assert_eq!(reused.uv, band.uv);
        }
    }
    let saved = first.mask_snapshot(7).encode();
    let mut cache = decode(&saved, Some(7)).unwrap();
    assert_eq!(cache.len(), 1);
    cache.data.fill(0x5a);
    let mut second = TextSystem::default();
    second.raster.masks.offered = Some(Arc::new(cache));
    let data = |text: &TextSystem, q: crate::GlyphQuad| {
        let page = text.atlas.page_data(q.atlas_page()).unwrap();
        let [x, y] = q.atlas_uv().map(|v| v as usize);
        (y..y + 18)
            .flat_map(|row| {
                let at = row * ATLAS_SIZE as usize + x;
                page[at..at + 18].iter().copied()
            })
            .collect::<Vec<_>>()
    };
    let band = second
        .icon_quad_coverage_bands(&src, size, [0.0; 2], 1.0, [-0.5; 2])
        .unwrap();
    let original = first
        .icon_quad_coverage_bands(&src, size, [0.0; 2], 1.0, [-0.5; 2])
        .unwrap();
    assert_eq!(data(&second, band), data(&first, original));
    let loaded = second
        .icon_quad_sized(&ICON, size, [0.0; 2], Facing::Upright)
        .unwrap();
    assert!(data(&second, loaded).into_iter().all(|byte| byte == 0x5a));
    let outside = second
        .icon_quad_coverage_bands(&src, size, [0.0; 2], 1.0, [0.75, 0.0])
        .unwrap();
    assert_eq!(outside.uv, loaded.uv);
}
