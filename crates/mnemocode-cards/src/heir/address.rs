//! Where the sheet for heirs names a web address (heir.rs): the one address its route names, which
//! must stand whole and once, and any other, which a hint must not carry.

/// `address` where it stands whole, removed from `sheet`, and how often it stood.
pub(super) fn without_address(sheet: &str, address: &str) -> (String, usize) {
    if address.is_empty() {
        return (sheet.to_owned(), 0);
    }
    let mut rest = String::new();
    let mut printed = 0;
    let mut from = 0;
    while let Some(at) = sheet[from..].find(address) {
        let start = from + at;
        let end = start + address.len();
        let after = sheet[end..].chars().next();
        let then = sheet[end..].chars().nth(1);
        let ends_sentence = |next: Option<char>| next.is_none_or(char::is_whitespace);
        let whole = match after {
            None => true,
            Some(next) if next.is_whitespace() || matches!(next, ',' | '"') => true,
            Some('.' | ';' | ':' | '!' | '?' | ')') => ends_sentence(then),
            Some(_) => false,
        };
        rest.push_str(&sheet[from..start]);
        if whole {
            printed += 1;
            rest.push(' ');
        } else {
            rest.push_str(address);
        }
        from = end;
    }
    rest.push_str(&sheet[from..]);
    (rest, printed)
}

/// Whether byte `at` of `text` starts a word.
fn starts_word(text: &[u8], at: usize) -> bool {
    let word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    word(text[at]) && (at == 0 || !word(text[at - 1]))
}

/// Whether a host name with a domain ending starts at `at`, such as example.org.
fn host_at(text: &[u8], at: usize) -> bool {
    let label = |byte: u8| byte.is_ascii_alphabetic() || byte.is_ascii_digit() || byte == b'-';
    let word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    let mut place = at;
    loop {
        let start = place;
        while place < text.len() && label(text[place]) {
            place += 1;
        }
        while place > start && text[place - 1] == b'-' {
            place -= 1;
        }
        if place == start || text.get(place) != Some(&b'.') {
            return false;
        }
        let ending = place + 1;
        let mut end = ending;
        while end < text.len() && text[end].is_ascii_alphabetic() {
            end += 1;
        }
        if end - ending >= 2 && text.get(end).is_none_or(|byte| !word(*byte)) {
            return true;
        }
        place = ending;
    }
}

/// Whether `text` holds a web address: with http:// or https://, with www., or a host name with a
/// domain ending, with or without a path.
pub(super) fn holds_web_address(text: &str) -> bool {
    let bytes = text.as_bytes();
    (0..bytes.len()).any(|at| {
        if !starts_word(bytes, at) {
            return false;
        }
        let linked = [&b"http://"[..], b"https://", b"www."].iter().any(|start| {
            bytes[at..]
                .get(..start.len())
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case(start))
                && bytes
                    .get(at + start.len())
                    .is_some_and(|next| !next.is_ascii_whitespace() && !matches!(next, b',' | b'"'))
        });
        linked || host_at(bytes, at)
    })
}
