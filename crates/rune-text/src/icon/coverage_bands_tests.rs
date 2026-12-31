use super::*;
use crate::Icon;

fn raster(body: &'static str) -> Option<Vec<u8>> {
    let icon = Icon {
        name: "coverage-test",
        view: 16.0,
        body,
    };
    rasterize(IconData::from_icon(&icon), 18, 18.0, [-2, 0])
}

#[test]
fn svg_admission_uses_attributes_and_requires_a_simple_closed_concave_outline() {
    let normal = raster(r#"<path fill="currentColor" d="M2 2h9v4H6v8H2z"/>"#).unwrap();
    assert_eq!(
        raster("<path d='M2 2h9v4H6v8H2z' fill='currentColor' ></path>"),
        Some(normal)
    );
    for body in [
        r#"<path d="M2 2h9v8H2z" fill="currentColor"/>"#,
        r#"<path d="M2 2h9v4H6v8H2" fill="currentColor"/>"#,
        r#"<path d="M2 2h9v4H6v8H2zx" fill="currentColor"/>"#,
        r#"<path d="M2 2h9v4H6v8H2z M4 4h2v2H4z" fill="currentColor"/>"#,
        r#"<path d="M2 2L13 13H4L12 2H9L8 7z" fill="currentColor"/>"#,
        r#"<path d="M2 2h9v4H6v8H2z" fill="currentColor" transform="translate(2)"/>"#,
        r#"<path d="M2 2h9v4H6v8H2z" fill="currentColor" stroke="currentColor"/>"#,
        r#"<path d="M2 2h9v4H6v8H2z" fill="currentColor"/><rect width="2" height="2"/>"#,
        r#"<path d="M0 0h9v4H6v8H0z" fill="currentColor"/>"#,
    ] {
        assert!(raster(body).is_none(), "{body}");
    }
}
