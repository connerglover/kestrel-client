//! Minecraft's own format for saves.

/// Steps through it without keeping any of it.
pub struct Nbt<'a>(pub &'a [u8]);
impl<'a> Nbt<'a> {
    pub fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (now, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(now)
    }
    pub fn number(&mut self, size: usize) -> Option<i64> {
        let bytes = self.take(size)?;
        let first = i64::from(*bytes.first()? as i8);
        Some(bytes[1..].iter().fold(first, |n, b| n << 8 | i64::from(*b)))
    }
    pub fn count(&mut self) -> Option<usize> {
        self.number(4)?.try_into().ok()
    }
    pub fn text(&mut self) -> Option<&'a [u8]> {
        let size = self.number(2)? as u16;
        self.take(size.into())
    }
    /// The kind and name of the next value, or `None` at the end of a group.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Option<Option<(u8, &'a [u8])>> {
        match self.take(1)?[0] {
            0 => Some(None),
            kind => Some(Some((kind, self.text()?))),
        }
    }
    pub fn skip(&mut self, kind: u8, depth: usize) -> Option<()> {
        if depth > 64 {
            return None;
        }
        let size = match kind {
            1 => 1,
            2 => 2,
            3 | 5 => 4,
            4 | 6 => 8,
            7 => self.count()?,
            8 => return self.text().map(drop),
            9 => {
                // An empty list may name no kind, and its count can be below zero.
                let (kind, count) = (self.take(1)?[0], self.number(4)?);
                if kind == 0 {
                    return Some(());
                }
                for _ in 0..count {
                    self.skip(kind, depth + 1)?;
                }
                return Some(());
            }
            10 => {
                while let Some((kind, _)) = self.next()? {
                    self.skip(kind, depth + 1)?;
                }
                return Some(());
            }
            11 => self.count()?.checked_mul(4)?,
            12 => self.count()?.checked_mul(8)?,
            _ => return None,
        };
        self.take(size).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_are_skipped_whole_and_nesting_has_a_limit() {
        let skip = |bytes: &[u8]| {
            let mut nbt = Nbt(bytes);
            nbt.skip(9, 0).map(|()| nbt.0.len())
        };
        // Two numbers, nothing of no kind, and less than nothing. One byte follows each.
        assert_eq!(skip(&[2, 0, 0, 0, 2, 0, 1, 0, 2, 9]), Some(1));
        assert_eq!(skip(&[0, 0, 0, 0, 5, 9]), Some(1));
        assert_eq!(skip(&[1, 255, 255, 255, 255, 9]), Some(1));
        assert_eq!(skip(&[2, 0, 0, 0, 2, 0, 1]), None);
        let deep = |lists: usize| [[9, 0, 0, 0, 1].repeat(lists), vec![0; 5]].concat();
        assert_eq!(skip(&deep(40)), Some(0));
        assert_eq!(skip(&deep(100)), None);
    }
}
