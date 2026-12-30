// SPDX-License-Identifier: MPL-2.0
//! Fixed-size requests. Only the host chooses the size of a frame.
use std::io;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    pub width: u16,
    pub height: u16,
    pub action: u8,
    pub x: u16,
    pub y: u16,
}

pub const POLL: u8 = 0;
pub const MOVE: u8 = 1;
pub const CLICK: u8 = 2;
pub const WHEEL_UP: u8 = 3;
pub const WHEEL_DOWN: u8 = 4;
pub const UP: u8 = 5;
pub const DOWN: u8 = 6;
pub const TAB: u8 = 7;
pub const ENTER: u8 = 8;
pub const MAX_WIDTH: u16 = 1920;
pub const MAX_HEIGHT: u16 = 1200;

impl Request {
    pub fn decode([action, a, b, c, d, e, f, g, h]: [u8; 9]) -> io::Result<Self> {
        let width = u16::from_be_bytes([a, b]);
        let height = u16::from_be_bytes([c, d]);
        let x = u16::from_be_bytes([e, f]);
        let y = u16::from_be_bytes([g, h]);
        let valid = match action {
            MOVE..=WHEEL_DOWN => x < width && y < height,
            POLL | UP..=ENTER => x == 0 && y == 0,
            _ => false,
        };
        if !valid || !(1..=MAX_WIDTH).contains(&width) || !(1..=MAX_HEIGHT).contains(&height) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Invalid viewport request",
            ));
        }
        Ok(Self {
            width,
            height,
            action,
            x,
            y,
        })
    }
}
