// SPDX-License-Identifier: MPL-2.0
//! A fixed, one-way pixel input. No paths, codecs, URLs or window commands.
use std::io::{self, Read};

pub const WIDTH: usize = 480;
pub const HEIGHT: usize = 320;
const HEADER: &[u8] = b"P6\n480 320\n255\n";
const LENGTH: usize = HEADER.len() + WIDTH * HEIGHT * 3;

pub struct Frame(Vec<u32>);

impl Frame {
    pub fn read(input: impl Read) -> io::Result<Self> {
        let mut data = Vec::with_capacity(LENGTH + 1);
        input.take((LENGTH + 1) as u64).read_to_end(&mut data)?;
        if data.len() != LENGTH || !data.starts_with(HEADER) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Invalid offline frame",
            ));
        }
        let pixels: Vec<_> = data[HEADER.len()..]
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| u32::from_be_bytes([0, p[0], p[1], p[2]]))
            .collect();
        if pixels.iter().all(|p| *p == pixels[0]) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Blank offline frame",
            ));
        }
        Ok(Self(pixels))
    }

    // Preserve aspect ratio when moving between displays with different scales.
    pub fn paint(&self, out: &mut [u32], width: usize) {
        let height = out.len() / width;
        let w = width.min(height * WIDTH / HEIGHT).max(1);
        let h = height.min(width * HEIGHT / WIDTH).max(1);
        let left = (width - w) / 2;
        let top = (height - h) / 2;
        out.fill(0x090c20);
        for y in 0..h {
            let start = (top + y) * width + left;
            let row = y * HEIGHT / h * WIDTH;
            for (x, pixel) in out[start..start + w].iter_mut().enumerate() {
                *pixel = self.0[row + x * WIDTH / w];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        let mut data = HEADER.to_vec();
        data.resize(LENGTH, 0);
        data[HEADER.len()..HEADER.len() + 3].copy_from_slice(&[1, 2, 3]);
        data[LENGTH - 3..].copy_from_slice(&[4, 5, 6]);
        data
    }

    #[test]
    fn rejects_invalid_frames_and_bounds_reads() {
        let mut data = sample();
        assert!(Frame::read(&data[..LENGTH - 1]).is_err());
        data[0] = b'X';
        assert!(Frame::read(data.as_slice()).is_err());
        data[0] = b'P';
        data[HEADER.len()..].fill(0);
        assert!(Frame::read(data.as_slice()).is_err());
        let mut extra = sample();
        extra.extend([1, 2]);
        let mut stream = extra.as_slice();
        assert!(Frame::read(&mut stream).is_err());
        assert_eq!(stream, &[2]);
    }

    #[test]
    fn keeps_orientation_color_and_margins() {
        let frame = Frame::read(sample().as_slice()).unwrap();
        let mut out = vec![0; 962 * 640];
        frame.paint(&mut out, 962);
        assert_eq!(&out[..3], &[0x090c20, 0x010203, 0x010203]);
        assert_eq!(&out[out.len() - 3..], &[0x040506, 0x040506, 0x090c20]);
        frame.paint(&mut out[..1], 1);
        assert_eq!(out[0], 0x010203);
    }
}
