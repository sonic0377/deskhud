use serialport::{DataBits, Parity, SerialPort, StopBits};
use std::io::Write;
use std::time::Duration;

use crate::proto;

pub struct Device {
    port: Box<dyn SerialPort>,
}

impl Device {
    pub fn open(name: &str) -> Result<Self, String> {
        let mut port = serialport::new(name, 115200)
            .data_bits(DataBits::Eight)
            .parity(Parity::None)
            .stop_bits(StopBits::One)
            .timeout(Duration::from_secs(30))
            .open()
            .map_err(|e| format!("open {name}: {e}"))?;
        let _ = port.write_data_terminal_ready(true);
        let _ = port.write_request_to_send(true);
        Ok(Device { port })
    }

    pub fn write_all(&mut self, data: &[u8]) -> Result<(), String> {
        self.port.write_all(data).map_err(|e| e.to_string())?;
        self.port.flush().map_err(|e| e.to_string())
    }

    /// Send header only (fields a1..a4 + cmd).
    pub fn cmd(&mut self, cmd: u8, a1: u16, a2: u16, a3: u16, a4: u16) -> Result<(), String> {
        self.write_all(&proto::header(cmd, a1, a2, a3, a4))
    }

    /// Header + payload (payload starts at byte offset 6).
    pub fn cmd_payload(
        &mut self,
        cmd: u8,
        a1: u16,
        a2: u16,
        a3: u16,
        a4: u16,
        payload: &[u8],
    ) -> Result<(), String> {
        let mut buf = Vec::with_capacity(6 + payload.len());
        buf.extend_from_slice(&proto::header(cmd, a1, a2, a3, a4));
        buf.extend_from_slice(payload);
        self.write_all(&buf)
    }

    pub fn set_brightness(&mut self, v: u16) -> Result<(), String> {
        self.cmd(proto::CMD_BRIGHTNESS, v, 0, 0, 0)
    }

    pub fn set_mirror(&mut self, on: bool) -> Result<(), String> {
        let payload = [on as u8, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        self.cmd_payload(proto::CMD_MIRROR, 0, 0, 0, 0, &payload)
    }

    pub fn set_rotation(&mut self, rot: u16, w: u16, h: u16) -> Result<(), String> {
        let payload = proto::rotation_payload(rot, w, h);
        self.cmd_payload(proto::CMD_SET_MODE_W_H, 0, 0, 0, 0, &payload)
    }

    /// Send an RGB565 rectangle. V2 firmware order: 197 header, then raw data.
    pub fn send_image(
        &mut self,
        x: u16,
        y: u16,
        w: u16,
        h: u16,
        data: &[u8],
    ) -> Result<(), String> {
        let x2 = x + w - 1;
        let y2 = y + h - 1;
        self.cmd(proto::CMD_IMG_197, x, y, x2, y2)?;
        self.write_all(data)
    }

    /// Initialise the screen as the original app does after connecting.
    pub fn init(&mut self, rot: u16, w: u16, h: u16, brightness: u16) -> Result<(), String> {
        self.set_brightness(brightness)?;
        self.set_mirror(false)?;
        self.set_rotation(rot, w, h)?;
        self.cmd(proto::CMD_108, 0, 0, 0, 0)?;
        self.cmd(proto::CMD_103, 0, 0, 0, 0)?;
        Ok(())
    }
}
