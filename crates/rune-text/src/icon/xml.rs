//! Bounded tag scanner shared by the monochrome SVG rasterizers.

const MAX_ATTRS_PER_TAG: usize = rune_image::SvgLimits::MAX_ATTRS_PER_TAG;

pub(super) enum Tok<'a> {
    Open { tag: &'a str, attrs: Vec<(&'a str, &'a str)>, self_closing: bool },
    Close(&'a str),
}

/// Iterative XML tag scanner supporting XML comments (including `>` inside comments), both single
/// and double quoted attribute values (including `>` inside attributes), and rejecting DTD/CDATA.
pub(super) struct XmlScanner<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> XmlScanner<'a> {
    pub(super) fn new(src: &'a str) -> Self {
        Self { src, pos: 0 }
    }

    pub(super) fn next_token(&mut self) -> Option<Option<Tok<'a>>> {
        let bytes = self.src.as_bytes();
        loop {
            let Some(rel) = self.src[self.pos..].find('<') else {
                return Some(None);
            };
            self.pos += rel;
            let rem = &self.src[self.pos..];
            if let Some(after) = rem.strip_prefix("<!--") {
                let end = after.find("-->")?;
                self.pos += 4 + end + 3;
                continue;
            }
            if rem.starts_with("<!") {
                // Reject DTD / CDATA / entity declarations.
                return None;
            }
            if let Some(after) = rem.strip_prefix("<?") {
                let end = after.find("?>")?;
                self.pos += 2 + end + 2;
                continue;
            }
            if rem.starts_with("</") {
                let close = rem.find('>')?;
                let tag = rem[2..close].trim();
                if tag.is_empty() {
                    return None;
                }
                self.pos += close + 1;
                return Some(Some(Tok::Close(tag)));
            }
            let mut i = self.pos + 1;
            let tag_start = i;
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' && bytes[i] != b'/' {
                i += 1;
            }
            if i == tag_start {
                return None;
            }
            let tag = &self.src[tag_start..i];
            let mut attrs = Vec::new();
            loop {
                while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                if i >= bytes.len() {
                    return None;
                }
                if bytes[i] == b'>' {
                    self.pos = i + 1;
                    return Some(Some(Tok::Open { tag, attrs, self_closing: false }));
                }
                if bytes[i] == b'/' {
                    if bytes.get(i + 1) != Some(&b'>') {
                        return None;
                    }
                    self.pos = i + 2;
                    return Some(Some(Tok::Open { tag, attrs, self_closing: true }));
                }
                let attr_start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' && bytes[i] != b'>' && bytes[i] != b'/' {
                    i += 1;
                }
                let attr_name = &self.src[attr_start..i];
                if attr_name.is_empty() {
                    return None;
                }
                while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                if bytes.get(i) != Some(&b'=') {
                    return None;
                }
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                let &quote = bytes.get(i).filter(|&&b| b == b'"' || b == b'\'')?;
                i += 1;
                let val_start = i;
                while i < bytes.len() && bytes[i] != quote {
                    i += 1;
                }
                if i >= bytes.len() {
                    return None;
                }
                let attr_val = &self.src[val_start..i];
                i += 1;
                if attrs.len() >= MAX_ATTRS_PER_TAG {
                    return None;
                }
                attrs.push((attr_name, attr_val));
            }
        }
    }
}
