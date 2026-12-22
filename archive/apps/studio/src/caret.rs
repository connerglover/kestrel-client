use winit::keyboard::KeyCode as K;

/// KSS caret is always a UTF-8 byte boundary. Never split multibyte comments.
pub fn move_to(s: &str, at: usize, key: K) -> Option<usize> {
    let at = s.floor_char_boundary(at.min(s.len()));
    let start = s[..at].rfind('\n').map_or(0, |x| x + 1);
    let end = s[at..].find('\n').map_or(s.len(), |x| x + at);
    let column = || s[start..at].chars().count();
    let offset = |t: &str| t.char_indices().nth(column()).map_or(t.len(), |(n, _)| n);
    Some(match key {
        K::Home => start,
        K::End => end,
        K::ArrowLeft => s.floor_char_boundary(at.saturating_sub(1)),
        K::ArrowRight => s.ceil_char_boundary((at + 1).min(s.len())),
        K::ArrowUp if start > 0 => {
            let row = &s[..start - 1];
            let prev = row.rsplit('\n').next().unwrap_or("");
            row.len() - prev.len() + offset(prev)
        }
        K::ArrowDown if end < s.len() => {
            let next = s[end + 1..].split('\n').next().unwrap_or("");
            end + 1 + offset(next)
        }
        K::ArrowUp => 0,
        K::ArrowDown => s.len(),
        _ => return None,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn utf8_navigation() {
        let s = "xyλ\na\ncc";
        assert_eq!(move_to(s, 4, K::ArrowLeft), Some(2));
        assert_eq!(move_to(s, 2, K::ArrowRight), Some(4));
        assert_eq!(move_to(s, 4, K::ArrowDown), Some(6));
        assert_eq!(move_to(s, 6, K::ArrowUp), Some(1));
        assert_eq!(move_to(s, s.len(), K::Home), Some(7));
    }
}
