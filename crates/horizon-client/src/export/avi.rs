//! Sparrow's videos: an AVI file with a JPEG for each picture, as `Film.java` writes it for 1.8.9.
//! Every system and video editor can open it, and nothing else has to be installed.
use super::FrameSink;
use std::{
    fs::File,
    io::{self, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

const RATE: u32 = 60;
const HEAD: u32 = 224;
/// Many programs can't read more of such a file, so another one follows then.
const LARGEST: usize = 1900 << 20;
/// Pictures that are packed at the same time.
const TOGETHER: usize = 4;

struct Part {
    file: File,
    /// How much is written, and where each picture is.
    size: usize,
    index: Vec<u8>,
    count: u32,
    largest: u32,
}
pub struct Avi {
    path: PathBuf,
    size: [u32; 2],
    parts: u32,
    part: Part,
    waiting: Vec<Vec<u8>>,
    ended: bool,
}

fn head([w, h]: [u32; 2], count: u32, largest: u32, movie: u32, index: u32) -> Vec<u8> {
    let mut b = Vec::with_capacity(HEAD as usize);
    let word = |b: &mut Vec<u8>, w: &[u8; 4]| b.extend(w);
    let ints = |b: &mut Vec<u8>, all: &[u32]| all.iter().for_each(|n| b.extend(n.to_le_bytes()));
    word(&mut b, b"RIFF");
    ints(&mut b, &[HEAD - 8 + movie + 8 + index]);
    word(&mut b, b"AVI ");
    word(&mut b, b"LIST");
    ints(&mut b, &[4 + 64 + 124]);
    word(&mut b, b"hdrl");
    word(&mut b, b"avih");
    let speed = largest.saturating_mul(RATE);
    ints(&mut b, &[56, 1_000_000 / RATE, speed, 0, 16, count, 0, 1]);
    ints(&mut b, &[largest, w, h, 0, 0, 0, 0]);
    word(&mut b, b"LIST");
    ints(&mut b, &[4 + 64 + 48]);
    word(&mut b, b"strl");
    word(&mut b, b"strh");
    ints(&mut b, &[56]);
    word(&mut b, b"vids");
    word(&mut b, b"MJPG");
    ints(&mut b, &[0, 0, 0, 1, RATE, 0, count, largest, u32::MAX, 0]);
    ints(&mut b, &[0, w | h << 16]);
    word(&mut b, b"strf");
    ints(&mut b, &[40, 40, w, h, 1 | 24 << 16]);
    word(&mut b, b"MJPG");
    ints(&mut b, &[w * h * 3, 0, 0, 0, 0]);
    word(&mut b, b"LIST");
    ints(&mut b, &[4 + movie]);
    word(&mut b, b"movi");
    b
}
fn packed(rgb: &[u8], [w, h]: [u32; 2]) -> io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(rgb.len() / 6);
    let mut to = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92);
    to.encode(rgb, w, h, image::ExtendedColorType::Rgb8)
        .map_err(io::Error::other)?;
    Ok(out)
}
impl Part {
    fn new(path: &Path, size: [u32; 2]) -> io::Result<Self> {
        let mut file = File::create_new(path)?;
        file.write_all(&head(size, 0, 0, 0, 0))?;
        Ok(Self {
            file,
            size: 0,
            index: Vec::new(),
            count: 0,
            largest: 0,
        })
    }
    fn add(&mut self, picture: &[u8]) -> io::Result<u64> {
        let long = picture.len() as u32;
        self.index.extend(b"00dc");
        for n in [16, self.size as u32 + 4, long] {
            self.index.extend(n.to_le_bytes());
        }
        let mut all = Vec::with_capacity(picture.len() + 9);
        all.extend(b"00dc");
        all.extend(long.to_le_bytes());
        all.extend(picture);
        all.resize(all.len().next_multiple_of(2), 0);
        self.file.write_all(&all)?;
        self.size += all.len();
        self.count += 1;
        self.largest = self.largest.max(long);
        Ok(all.len() as u64)
    }
    /// The sizes at its start are only known now.
    fn end(&mut self, size: [u32; 2]) -> io::Result<()> {
        let index = self.index.len() as u32;
        self.file.write_all(b"idx1")?;
        self.file.write_all(&index.to_le_bytes())?;
        self.file.write_all(&self.index)?;
        self.file.seek(SeekFrom::Start(0))?;
        let head = head(size, self.count, self.largest, self.size as u32, index);
        self.file.write_all(&head)
    }
}
impl Avi {
    pub fn new(path: PathBuf, size: [u32; 2]) -> io::Result<Self> {
        Ok(Self {
            part: Part::new(&path, size)?,
            path,
            size,
            parts: 1,
            waiting: Vec::new(),
            ended: false,
        })
    }
    fn pack(&mut self) -> io::Result<u64> {
        let (all, size) = (std::mem::take(&mut self.waiting), self.size);
        let pictures: Vec<_> = std::thread::scope(|s| {
            let work: Vec<_> = { all.iter() }
                .map(|rgb| s.spawn(move || packed(rgb, size)))
                .collect();
            let done = work.into_iter().map(|w| {
                w.join()
                    .unwrap_or_else(|_| Err(io::Error::other("a picture failed")))
            });
            done.collect()
        });
        let mut written = 0;
        for picture in pictures {
            let picture = picture?;
            if self.part.size + picture.len() + self.part.index.len() > LARGEST {
                self.part.end(size)?;
                self.parts += 1;
                let stem = self.path.with_extension("");
                let next = format!("{} part {}.avi", stem.display(), self.parts);
                self.part = Part::new(Path::new(&next), size)?;
            }
            written += self.part.add(&picture)?;
        }
        Ok(written)
    }
    fn end(&mut self) -> io::Result<()> {
        if std::mem::replace(&mut self.ended, true) {
            return Ok(());
        }
        let last = self.pack();
        self.part.end(self.size)?;
        last.map(|_| ())
    }
}
impl FrameSink for Avi {
    fn write(&mut self, _: u32, size: [u32; 2], rgb: &[u8]) -> io::Result<u64> {
        if size != self.size {
            return Err(io::Error::other("the picture has another size"));
        }
        self.waiting.push(rgb.to_vec());
        if self.waiting.len() < TOGETHER {
            return Ok(0);
        }
        self.pack()
    }
    fn finish(mut self: Box<Self>) -> io::Result<()> {
        self.end()
    }
}
/// Whatever is there by now can be watched, also after a problem.
impl Drop for Avi {
    fn drop(&mut self) {
        if let Err(problem) = self.end() {
            log::warn!("The end of a video couldn't be written. {problem}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_video_says_how_large_it_is_and_where_its_pictures_are() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.avi");
        let mut avi = Box::new(Avi::new(path.clone(), [16, 16]).unwrap());
        for i in 0..5u8 {
            avi.write(i.into(), [16, 16], &[i * 40; 16 * 16 * 3]).unwrap();
        }
        avi.finish().unwrap();
        let all = std::fs::read(&path).unwrap();
        let int = |at: usize| u32::from_le_bytes(all[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!((&all[..4], int(4)), (&b"RIFF"[..], all.len() - 8));
        assert_eq!(&all[220..224], b"movi");
        assert_eq!(int(48), 5);
        // The last entry of the index leads to a picture.
        let last = all.len() - 16;
        assert_eq!(&all[last..last + 4], b"00dc");
        let at = 220 + int(last + 8);
        assert_eq!(&all[at..at + 4], b"00dc");
        assert_eq!(all[at + 8..at + 10], [0xff, 0xd8]);
        assert_eq!(int(at + 4), int(last + 12));
    }
}
