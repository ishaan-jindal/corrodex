//! Fuzzy name matching: whether a query matches a name, and how well.

/// Matches a query against a name as a subsequence, case-insensitively, scoring higher for
/// better matches: adjacent characters and word starts count most, and shorter names win ties.
/// `None` when some query character is missing.
pub fn score(query: &str, name: &str) -> Option<i32> {
    // The ASCII fast path scores byte slices without allocating lowercased `char`s.
    if query.is_ascii() && name.is_ascii() {
        return ascii_score(query.as_bytes(), name.as_bytes());
    }
    let mut query = query.chars().flat_map(char::to_lowercase).peekable();
    if query.peek().is_none() {
        return Some(0);
    }
    let mut score = 0;
    let mut run = 0;
    let mut previous = None;
    let mut matched_before = false;
    for (i, raw) in name.chars().enumerate() {
        let c = raw.to_lowercase().next().unwrap_or(raw);
        if query.peek() == Some(&c) {
            query.next();
            let boundary =
                i == 0 || previous.is_some_and(|p| matches!(p, '/' | '\\' | '.' | '_' | '-' | ' '));
            run = if matched_before { run + 1 } else { 0 };
            score += 10 + run * 15 + if boundary { 20 } else { 0 };
            matched_before = true;
        } else {
            matched_before = false;
            run = 0;
        }
        previous = Some(c);
    }
    query
        .peek()
        .is_none()
        .then(|| score - name.chars().count() as i32)
}

fn ascii_score(query: &[u8], name: &[u8]) -> Option<i32> {
    let Some(&first) = query.first() else {
        return Some(0);
    };
    let mut wanted = first.to_ascii_lowercase();
    let mut qi = 0;
    let mut score = 0;
    let mut run = 0;
    let mut previous = 0;
    let mut matched_before = false;
    for (i, &raw) in name.iter().enumerate() {
        let c = raw.to_ascii_lowercase();
        if c == wanted {
            qi += 1;
            let boundary = i == 0 || matches!(previous, b'/' | b'\\' | b'.' | b'_' | b'-' | b' ');
            run = if matched_before { run + 1 } else { 0 };
            score += 10 + run * 15 + if boundary { 20 } else { 0 };
            matched_before = true;
            if qi == query.len() {
                return Some(score - name.len() as i32);
            }
            wanted = query[qi].to_ascii_lowercase();
        } else {
            matched_before = false;
            run = 0;
        }
        previous = c;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::score;

    #[test]
    fn a_query_matches_as_a_case_insensitive_subsequence() {
        assert!(score("app", "app.rs").is_some());
        assert!(score("APP", "app.rs").is_some());
        assert!(score("ars", "app.rs").is_some());
        assert_eq!(score("arp", "app.rs"), None);
        assert_eq!(score("appx", "app.rs"), None);
    }

    #[test]
    fn an_empty_query_matches_everything() {
        assert_eq!(score("", "anything"), Some(0));
    }

    #[test]
    fn adjacent_and_word_start_matches_rank_higher() {
        let tight = score("app", "app.rs").unwrap();
        let loose = score("app", "a_p_p.rs").unwrap();
        assert!(tight > loose, "tight {tight} vs loose {loose}");
    }

    #[test]
    fn a_shorter_name_wins_an_equal_match() {
        let short = score("app", "app.rs").unwrap();
        let long = score("app", "app_very_long_name.rs").unwrap();
        assert!(short > long, "short {short} vs long {long}");
    }

    #[test]
    fn unicode_queries_match_case_insensitively() {
        assert!(score("ÄPF", "äpfel.rs").is_some());
        assert!(score("äpf", "Äpfel.rs").is_some());
        assert_eq!(score("äpf", "apfel.rs"), None);
    }
}
