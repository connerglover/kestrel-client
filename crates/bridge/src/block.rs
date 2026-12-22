//! The memory shared with the add-on. Numbers use the processor's byte order.
//! A text is its length in bytes, then UTF-8.
pub struct Block<'a> {
    bytes: &'a mut [u8],
    at: usize,
}

impl<'a> Block<'a> {
    pub fn new(bytes: &'a mut [u8]) -> Self {
        Self { bytes, at: 0 }
    }
    pub fn rewind(&mut self) {
        self.at = 0;
    }
    #[cfg(feature = "record")]
    pub fn place(&self) -> usize {
        self.at
    }
    /// What was read since `start`.
    #[cfg(feature = "record")]
    pub fn since(&self, start: usize) -> &[u8] {
        &self.bytes[start..self.at]
    }
    fn take(&mut self) -> Result<[u8; 4], String> {
        let end = self.at + 4;
        let four = self
            .bytes
            .get(self.at..end)
            .ok_or("The block ended early.")?;
        self.at = end;
        Ok([four[0], four[1], four[2], four[3]])
    }
    pub fn int(&mut self) -> Result<i32, String> {
        self.take().map(i32::from_ne_bytes)
    }
    pub fn num(&mut self) -> Result<f32, String> {
        let n = f32::from_ne_bytes(self.take()?);
        Ok(if n.is_finite() { n } else { 0. })
    }
    pub fn on(&mut self) -> Result<bool, String> {
        Ok(self.int()? != 0)
    }
    pub fn text(&mut self) -> Result<String, String> {
        let length = usize::try_from(self.int()?).map_err(|_| "A text has no length.")?;
        let end = self.at.checked_add(length).ok_or("A text is too long.")?;
        let text = self
            .bytes
            .get(self.at..end)
            .ok_or("The block ended early.")?;
        self.at = end;
        Ok(String::from_utf8_lossy(text).into_owned())
    }
    pub fn bytes(&mut self, length: usize) -> Result<&[u8], String> {
        let start = self.at;
        let end = start.checked_add(length).ok_or("A list is too long.")?;
        let bytes = self.bytes.get(start..end).ok_or("The block ended early.")?;
        self.at = end;
        Ok(bytes)
    }
    fn put(&mut self, four: [u8; 4]) {
        if let Some(place) = self.bytes.get_mut(self.at..self.at + 4) {
            place.copy_from_slice(&four);
            self.at += 4;
        }
    }
    /// How many bytes are left.
    pub fn left(&self) -> usize {
        self.bytes.len() - self.at
    }
    pub fn put_int(&mut self, n: i32) {
        self.put(n.to_ne_bytes());
    }
    pub fn put_num(&mut self, n: f32) {
        self.put(n.to_ne_bytes());
    }
    /// Texts that don't fit are cut short.
    pub fn put_text(&mut self, text: &str) {
        let room = self.bytes.len().saturating_sub(self.at + 4);
        let text = &text.as_bytes()[..text.floor_char_boundary(room)];
        self.put_int(text.len() as i32);
        if let Some(place) = self.bytes.get_mut(self.at..self.at + text.len()) {
            place.copy_from_slice(text);
            self.at += text.len();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_come_back_in_order_and_short_blocks_are_refused() {
        let mut bytes = [0; 32];
        let mut b = Block::new(&mut bytes);
        b.put_int(-7);
        b.put_num(0.5);
        b.put_text("Zoë");
        b.rewind();
        assert_eq!(b.int().unwrap(), -7);
        assert_eq!(b.num().unwrap(), 0.5);
        assert_eq!(b.text().unwrap(), "Zoë");
        b.rewind();
        b.put_int(1000);
        b.rewind();
        assert!(b.text().is_err());
        let mut small = [0; 7];
        Block::new(&mut small).put_text("éé");
        assert_eq!(Block::new(&mut small).text().unwrap(), "é");
        assert!(Block::new(&mut [0; 3]).int().is_err());
    }
}
