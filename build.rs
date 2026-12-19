fn main() {
    #[cfg(windows)]
    {
        let out_dir = std::env::var("OUT_DIR").unwrap();
        let ico_path = format!("{}/screener.ico", out_dir);
        let mut ico = Vec::new();
        let w = 32u32;
        let h = 32u32;
        let and_mask_size = (w * h) / 8;
        let header_size = 6 + 16 + 40;
        let pixel_bytes = (w * h * 4) as usize;
        ico.extend_from_slice(&0u16.to_le_bytes());
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&1u8.to_le_bytes());
        ico.extend_from_slice(&w.to_le_bytes()[..1]);
        ico.extend_from_slice(&h.to_le_bytes()[..1]);
        ico.extend_from_slice(&0u8.to_le_bytes());
        ico.extend_from_slice(&0u8.to_le_bytes());
        ico.extend_from_slice(&0u16.to_le_bytes());
        ico.extend_from_slice(&0u16.to_le_bytes());
        ico.extend_from_slice(&(40u32).to_le_bytes());
        ico.extend_from_slice(&w.to_le_bytes());
        ico.extend_from_slice(&h.to_le_bytes());
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&32u16.to_le_bytes());
        ico.extend_from_slice(&0u32.to_le_bytes());
        ico.extend_from_slice(&((pixel_bytes as u32) + and_mask_size).to_le_bytes());
        ico.extend_from_slice(&0u32.to_le_bytes());
        ico.extend_from_slice(&0u32.to_le_bytes());
        for y in 0..h as usize {
            for x in 0..w as usize {
                let border = x == 0 || x == (w as usize - 1) || y == 0 || y == (h as usize - 1);
                let inner = x >= 10 && x <= 21 && y >= 10 && y <= 21;
                let (b, g, r) = if border {
                    (0x1f, 0x1f, 0x1f)
                } else if inner {
                    (0xff, 0x86, 0x2e)
                } else {
                    (0xff, 0xff, 0xff)
                };
                ico.push(b);
                ico.push(g);
                ico.push(r);
                ico.push(0xff);
            }
        }
        ico.resize(ico.len() + and_mask_size as usize, 0);
        std::fs::write(&ico_path, &ico).unwrap();
        winres::WindowsResource::new().set_icon(&ico_path).compile().unwrap();
    }
}
