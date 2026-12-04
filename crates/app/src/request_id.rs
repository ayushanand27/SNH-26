pub(crate) fn valid_request_id(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.is_empty() || bytes.len() > 64 {
        return false;
    }
    if bytes.iter().all(u8::is_ascii_alphanumeric) {
        return true;
    }
    bytes.len() == 36
        && [8, 13, 18, 23].iter().all(|index| bytes[*index] == b'-')
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| [8, 13, 18, 23].contains(&index) || byte.is_ascii_hexdigit())
}

pub(crate) fn request_id_header(value: &[u8]) -> Option<&str> {
    let value = std::str::from_utf8(value).ok()?;
    valid_request_id(value).then_some(value)
}
