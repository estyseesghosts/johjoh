/// CRC-16/MODBUS (reflected 0x8005, init 0xFFFF): the NDS header and banner CRC.
pub fn crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &b in data {
        crc ^= b as u16;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xA001 } else { crc >> 1 };
        }
    }
    crc
}

#[cfg(test)]
mod tests {
    #[test]
    fn modbus_check_value() {
        assert_eq!(super::crc16(b"123456789"), 0x4B37);
    }
}
