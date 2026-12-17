use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Manifest z Common Controls 6 = nowoczesny wygląd okienek dialogowych.
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'");

    // Ikona pliku exe: plik .res składany ręcznie, linker MSVC przyjmuje go wprost.
    let res = PathBuf::from(env::var("OUT_DIR").unwrap()).join("icon.res");
    fs::write(&res, icon_resource()).unwrap();
    println!("cargo:rustc-link-arg-bins={}", res.display());
}

fn entry(out: &mut Vec<u8>, kind: u16, name: u16, data: &[u8]) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes()); // rozmiar nagłówka
    for v in [0xFFFF, kind, 0xFFFF, name] {
        out.extend(v.to_le_bytes());
    }
    out.extend([0u8; 4]); // wersja danych
    out.extend(0x1030u16.to_le_bytes()); // flagi pamięci
    out.extend(0x0409u16.to_le_bytes()); // język
    out.extend([0u8; 8]);
    out.extend(data);
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

fn icon_resource() -> Vec<u8> {
    const SIZES: [usize; 4] = [16, 32, 48, 256];
    // Pusty wpis oznaczający 32-bitowy plik .res.
    let mut out = vec![0, 0, 0, 0, 32, 0, 0, 0, 0xFF, 0xFF, 0, 0, 0xFF, 0xFF, 0, 0];
    out.resize(32, 0);

    let mut group = Vec::new();
    for v in [0u16, 1, SIZES.len() as u16] {
        group.extend(v.to_le_bytes());
    }
    for (i, &n) in SIZES.iter().enumerate() {
        let image = drop_bitmap(n);
        let id = i as u16 + 1;
        entry(&mut out, 3, id, &image); // RT_ICON
        group.extend([(n % 256) as u8, (n % 256) as u8, 0, 0]);
        group.extend(1u16.to_le_bytes());
        group.extend(32u16.to_le_bytes());
        group.extend((image.len() as u32).to_le_bytes());
        group.extend(id.to_le_bytes());
    }
    entry(&mut out, 14, 1, &group); // RT_GROUP_ICON
    out
}

/// Ta sama kropla co w oknie, z wygładzonymi krawędziami.
fn drop_bitmap(n: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for v in [40u32, n as u32, 2 * n as u32] {
        out.extend(v.to_le_bytes());
    }
    out.extend(1u16.to_le_bytes());
    out.extend(32u16.to_le_bytes());
    out.extend([0u8; 24]);
    let scale = 32.0 / n as f32;
    for y in (0..n).rev() {
        for x in 0..n {
            let (mut hit, mut shine) = (0, 0);
            for s in 0..16 {
                let px = (x as f32 + (s % 4) as f32 / 4.0 + 0.125) * scale - 16.0;
                let py = (y as f32 + (s / 4) as f32 / 4.0 + 0.125) * scale;
                let round = px * px + (py - 20.0).powi(2) <= 100.0;
                let tip = (2.0..=15.0).contains(&py) && px.abs() <= (py - 2.0) * 0.64;
                if round || tip {
                    hit += 1;
                    if (px + 4.0).powi(2) + (py - 18.0).powi(2) <= 7.0 {
                        shine += 1;
                    }
                }
            }
            let mix = if hit > 0 { shine as f32 / hit as f32 } else { 0.0 };
            let blend = |a: f32, b: f32| (a + (b - a) * mix) as u8;
            out.extend([blend(230.0, 255.0), blend(140.0, 240.0), blend(30.0, 215.0), (hit * 255 / 16) as u8]);
        }
    }
    // Maska AND (nieużywana przy kanale alfa), wiersze wyrównane do 4 bajtów.
    out.resize(out.len() + n.div_ceil(32) * 4 * n, 0);
    out
}
