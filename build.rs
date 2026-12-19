fn main() {
    #[cfg(windows)]
    {
        use std::fs;
        use std::path::PathBuf;

        let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
        let ico_path = out_dir.join("screener.ico");

        let w: u32 = 32;
        let h: u32 = 32;
        let pixel_bytes: u32 = w * h * 4;
        let and_mask_size: u32 = (w / 8) * h;
        let dib_size: u32 = 40 + pixel_bytes + and_mask_size;
        let image_offset: u32 = 6 + 16;

        let mut ico = Vec::with_capacity((image_offset + dib_size) as usize);

        ico.extend_from_slice(&0u16.to_le_bytes());
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&1u16.to_le_bytes());

        ico.push(w as u8);
        ico.push(h as u8);
        ico.push(0);
        ico.push(0);
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&32u16.to_le_bytes());
        ico.extend_from_slice(&dib_size.to_le_bytes());
        ico.extend_from_slice(&image_offset.to_le_bytes());

        ico.extend_from_slice(&40u32.to_le_bytes());
        ico.extend_from_slice(&(w as i32).to_le_bytes());
        ico.extend_from_slice(&((h * 2) as i32).to_le_bytes());
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&32u16.to_le_bytes());
        ico.extend_from_slice(&0u32.to_le_bytes());
        ico.extend_from_slice(&(pixel_bytes + and_mask_size).to_le_bytes());
        ico.extend_from_slice(&0i32.to_le_bytes());
        ico.extend_from_slice(&0i32.to_le_bytes());
        ico.extend_from_slice(&0u32.to_le_bytes());
        ico.extend_from_slice(&0u32.to_le_bytes());

        for y in 0..h {
            for x in 0..w {
                let border = x <= 1 || x >= w - 2 || y <= 1 || y >= h - 2;
                let inner = x >= 8 && x <= w - 9 && y >= 8 && y <= h - 9;
                let (r, g, b, a) = if border {
                    (0x1f, 0x1f, 0x1f, 0xff)
                } else if inner {
                    (0x2e, 0x86, 0xff, 0xff)
                } else {
                    (0xff, 0xff, 0xff, 0xff)
                };
                ico.extend_from_slice(&[b, g, r, a]);
            }
        }

        ico.resize(ico.len() + and_mask_size as usize, 0u8);

        fs::write(&ico_path, &ico).expect("Failed to write screener.ico");

        winres::WindowsResource::new()
            .set_icon(ico_path.to_str().unwrap())
            .compile()
            .expect("Failed to compile Windows resource");
    }
}
