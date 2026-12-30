fn main() {
    #[cfg(all(feature = "gui", windows))]
    {
        // A 32-bit DIB with a white play mark, stored as a single-size ICO.
        let mut ico = vec![
            0, 0, 1, 0, 1, 0, 32, 32, 0, 0, 1, 0, 32, 0, 168, 16, 0, 0, 22, 0, 0, 0,
        ];
        for v in [40u32, 32, 64, 0x200001, 0, 4096, 0, 0, 0, 0] {
            ico.extend(v.to_le_bytes());
        }
        for y in 0i32..32 {
            for x in 0..32 {
                ico.extend(if x >= 10 && x + 2 * (y - 16).abs() < 26 {
                    [255u8; 4]
                } else {
                    [180, 91, 45, 255]
                });
            }
        }
        ico.extend([0u8; 128]);
        std::fs::create_dir_all("icons").unwrap();
        std::fs::write("icons/icon.ico", ico).unwrap();
        tauri_build::build()
    }
}
