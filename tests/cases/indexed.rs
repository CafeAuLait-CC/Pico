use image::{Rgba, RgbaImage};
use pico::indexed::{PngMode, encode};
use std::collections::HashSet;

#[test]
fn exact_palette_packs_odd_scanlines_and_alpha() {
    for (n, depth) in [
        (1, 1),
        (2, 1),
        (3, 2),
        (4, 2),
        (9, 4),
        (16, 4),
        (17, 8),
        (256, 8),
    ] {
        let src = RgbaImage::from_fn(39, 23, |x, y| {
            let k = ((x + 39 * y) % n) as u8;
            Rgba([k, 255 - k, k / 2, k])
        });
        let data = encode(&src, PngMode::Indexed, 256).unwrap();
        assert_eq!(data[24], depth);
        assert_eq!(data[25], 3);
        assert_eq!(image::load_from_memory(&data).unwrap().into_rgba8(), src);
    }
}

#[test]
fn optimized_is_lossless_even_for_invisible_rgb() {
    for (mono, opaque) in [(false, false), (true, false), (false, true), (true, true)] {
        let src = RgbaImage::from_fn(321, 45, |x, y| {
            let r = x as u8;
            let g = if mono { r } else { y as u8 };
            let a = if opaque { 255 } else { (x * y) as u8 };
            Rgba([r, g, g, a])
        });
        let data = encode(&src, PngMode::Optimize, 256).unwrap();
        assert_eq!(image::load_from_memory(&data).unwrap().into_rgba8(), src);
    }
}

#[test]
fn palette_is_bounded_and_keeps_fully_transparent_background() {
    let src = RgbaImage::from_fn(240, 30, |x, y| {
        Rgba([
            x as u8,
            y as u8,
            (x * y) as u8,
            if y == 0 { 0 } else { 255 },
        ])
    });
    for n in [2, 8, 23, 256] {
        let data = encode(&src, PngMode::Indexed, n).unwrap();
        let out = image::load_from_memory(&data).unwrap().into_rgba8();
        assert!(out.pixels().copied().collect::<HashSet<_>>().len() <= n);
        assert!(out.rows().next().unwrap().all(|p| p[3] == 0));
        assert!(out.rows().skip(1).flatten().all(|p| p[3] == 255));
    }
    assert!(encode(&src, PngMode::Indexed, 257).is_err());
    let clear = RgbaImage::from_fn(512, 1, |x, _| Rgba([x as u8, 120, 100, 0]));
    let data = encode(&clear, PngMode::Indexed, 2).unwrap();
    assert!(
        image::load_from_memory(&data)
            .unwrap()
            .into_rgba8()
            .pixels()
            .all(|p| p[3] == 0)
    );
}

#[test]
fn compare_png_sizes_on_sample() {
    let src = pico::files::raster(include_bytes!("../../assets/cape.svg"), None).unwrap();
    for (mode, n) in [
        (PngMode::Fast, 256),
        (PngMode::Optimize, 256),
        (PngMode::Indexed, 256),
        (PngMode::Indexed, 64),
    ] {
        let bytes = encode(&src, mode, n).unwrap();
        let out = image::load_from_memory(&bytes).unwrap().into_rgba8();
        println!("{mode:?} {n}, {} bytes", bytes.len());
        if mode != PngMode::Indexed {
            assert_eq!(src, out);
        }
        assert_eq!(src.dimensions(), out.dimensions());
    }
}

use pico::{
    compress::Setting,
    files::{Export, Format, Source},
};

fn sample() -> RgbaImage {
    let mut seed = 0x34b23e3u32;
    RgbaImage::from_fn(201, 111, |x, _| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let [_, r, g, b] = seed.to_le_bytes();
        Rgba([r, g, b, if x < 10 { 0 } else { 255 }])
    })
}
fn indexed_cap(kib: u32) -> Export {
    Export {
        png: PngMode::Indexed,
        png_limit_kib: Some(kib),
        dpi: Some(300),
        ..Default::default()
    }
}

#[test]
fn capped_png_returns_real_palette_and_exact_preview_with_density() {
    let src = Source {
        pixels: sample().into(),
        svg: None,
    };
    let cfg = indexed_cap(15);
    let (encoded, preview) = cfg.preview(&src).unwrap();
    let info = encoded.compression.unwrap();
    assert_eq!(info.size, src.pixels.dimensions());
    assert!(encoded.data.len() <= 15 * 1024);
    let Setting::Palette(n) = info.setting else {
        panic!()
    };
    assert!((16..256).contains(&n));
    let reader = png::Decoder::new(std::io::Cursor::new(&encoded.data))
        .read_info()
        .unwrap();
    assert_eq!(reader.info().pixel_dims.unwrap().xppu, 11811);
    assert_eq!(
        reader.info().palette.as_ref().unwrap().len(),
        n as usize * 3
    );
    assert_eq!(preview.pixels[(0, 50)][3], 0);
    assert_eq!(preview.pixels[(200, 50)][3], 255);
    assert_eq!(cfg.encode(&src.pixels).unwrap(), encoded.data);
    assert!(encoded.summary().contains(&format!("{n} 色")));
}

#[test]
fn capped_png_only_downsizes_with_permission_and_preserves_ratio() {
    let img = sample();
    let mut cfg = indexed_cap(1);
    let min = Export {
        palette_size: 16,
        png_limit_kib: None,
        ..cfg
    }
    .encode(&img)
    .unwrap()
    .len()
    .div_ceil(1024);
    assert!(
        cfg.encode(&img)
            .unwrap_err()
            .to_string()
            .contains(&format!("{min} KB"))
    );
    cfg.toggle_shrink();
    let encoded = cfg.encode_detailed(&img).unwrap();
    assert!(encoded.data.len() <= 1024);
    let info = encoded.compression.unwrap();
    assert!(matches!(info.setting, Setting::Palette(16..=256)));
    let (w, h) = info.size;
    assert!(w < img.width() && h < img.height());
    assert!((w * img.height()).abs_diff(h * img.width()) <= img.width() / 2);
    assert_eq!(
        image::load_from_memory(&encoded.data)
            .unwrap()
            .to_rgba8()
            .dimensions(),
        info.size
    );
    cfg.set_limit(Some(0));
    assert!(cfg.encode(&img).is_err());
}

#[test]
fn exact_palette_keeps_or_clears_hidden_rgb_before_measuring_bytes() {
    let mut img = RgbaImage::from_pixel(45, 77, Rgba([200, 110, 223, 0]));
    for i in 0..45 {
        img[(i, i)] = Rgba([50, 75, 122, 118]);
    }
    let cfg = indexed_cap(1);
    let file = cfg.encode_detailed(&img).unwrap();
    assert_eq!(file.compression.unwrap().setting, Setting::Palette(2));
    assert_eq!(
        image::load_from_memory(&file.data).unwrap().into_rgba8(),
        img
    );
    let clean = Export {
        clear_hidden: true,
        ..cfg
    };
    let bytes = clean.encode_detailed(&img).unwrap().data;
    assert_eq!(clean.encode(&img).unwrap(), bytes);
    let out = image::load_from_memory(&bytes).unwrap().into_rgba8();
    assert_eq!(out[(0, 1)], Rgba([0; 4]));
    assert_eq!(out[(0, 0)], img[(0, 0)]);
}

#[test]
fn previous_recipe_and_lossless_png_ignore_dormant_caps() {
    use pico::batch::Recipe;
    let mut recipe = Recipe::default();
    recipe.plan.export = Export {
        limit_kib: Some(1),
        allow_shrink: true,
        ..indexed_cap(5)
    };
    recipe.plan.export.toggle_shrink();
    let mut json = serde_json::to_value(&recipe).unwrap();
    let cfg = json["plan"]["export"].as_object_mut().unwrap();
    cfg.remove("png_limit_kib");
    cfg.remove("png_allow_shrink");
    let parsed: Recipe = serde_json::from_value(json).unwrap();
    let mut export = parsed.plan.export;
    assert!(!export.may_shrink() && export.limit().is_none());
    assert!(!export.quality_control());
    export.format = Format::Jpeg;
    assert!(export.may_shrink() && export.quality_control());
    for mode in [PngMode::Fast, PngMode::Optimize] {
        recipe.plan.export.png = mode;
        let export = recipe.plan.export;
        assert!(!export.may_shrink() && !export.supports_limit());
        let img = sample();
        let file = export.encode(&img).unwrap();
        assert_eq!(image::load_from_memory(&file).unwrap().into_rgba8(), img);
    }
    recipe.plan.export.png_limit_kib = Some(0);
    assert!(recipe.encode().is_err());
}
