// Wire protocol for the 3.5" USB screen.
//
// Frame = 6-byte header + optional payload.
// Header packs four 10-bit fields and one 8-bit command:
//   b0 = a1 >> 2
//   b1 = ((a1 & 3) << 6) | (a2 >> 4)
//   b2 = ((a2 & 0x0F) << 4) | (a3 >> 6)
//   b3 = ((a3 & 0x3F) << 2) | (a4 >> 8)
//   b4 = a4 & 0xFF
//   b5 = cmd

pub fn header(cmd: u8, a1: u16, a2: u16, a3: u16, a4: u16) -> [u8; 6] {
    let a1 = a1 & 0x3FF;
    let a2 = a2 & 0x3FF;
    let a3 = a3 & 0x3FF;
    let a4 = a4 & 0x3FF;
    [
        (a1 >> 2) as u8,
        ((((a1 & 3) << 6) | (a2 >> 4)) & 0xFF) as u8,
        ((((a2 & 0x0F) << 4) | (a3 >> 6)) & 0xFF) as u8,
        ((((a3 & 0x3F) << 2) | (a4 >> 8)) & 0xFF) as u8,
        (a4 & 0xFF) as u8,
        cmd,
    ]
}

// Commands seen in the original app.
pub const CMD_SET_MODE_W_H: u8 = 121; // payload: [rot+100, w_hi, w_lo, h_hi, h_lo]
pub const CMD_MIRROR: u8 = 122; // payload: [on]
pub const CMD_BRIGHTNESS: u8 = 110; // value in a1 slot
pub const CMD_108: u8 = 108;
pub const CMD_103: u8 = 103;
pub const CMD_109: u8 = 109;
pub const CMD_RESET_255: u8 = 255;
pub const CMD_101: u8 = 101;
pub const CMD_BEEP: u8 = 212;
pub const CMD_IMG_197: u8 = 197; // header(x1,y1,x2,y2) then raw RGB565
pub const CMD_IMG_198: u8 = 198; // header(x1,y1,x2,y2) then raw RGB565

/// Build the payload for the rotation/size command (121).
pub fn rotation_payload(rotation: u16, w: u16, h: u16) -> Vec<u8> {
    vec![
        (rotation + 100) as u8,
        (w >> 8) as u8,
        (w & 0xFF) as u8,
        (h >> 8) as u8,
        (h & 0xFF) as u8,
        0, 0, 0, 0, 0,
    ]
}
