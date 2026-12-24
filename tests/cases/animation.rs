use image::{Rgba, RgbaImage};
use pico::{
    animation::{Animation, Format, Play},
    frames::{self, Input},
};
use std::path::{Path, PathBuf};
fn images(root: &Path) -> Vec<PathBuf> {
    [
        (80, 40, [255, 40, 20, 255]),
        (40, 40, [22, 30, 50, 127]),
        (80, 80, [50, 66, 87, 255]),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (w, h, c))| {
        let path = root.join(format!("{i}.png"));
        RgbaImage::from_pixel(w, h, Rgba(c)).save(&path).unwrap();
        path
    })
    .collect()
}

#[test]
fn gif_webp_and_apng_keep_order_timing_and_transparent_borders() {
    let dir = tempfile::tempdir().unwrap();
    let paths = images(dir.path());
    for format in [Format::Gif, Format::Apng, Format::WebP] {
        let cfg = Animation {
            format,
            play: Play::Bounce,
            delay_ms: 237,
            ..Default::default()
        };
        let out = dir.path().join(format!("out.{}", format.ext()));
        let mut seen = vec![];
        cfg.save(&paths, &out, false, |n| {
            seen.push(n);
            true
        })
        .unwrap();
        assert_eq!(seen, [0, 1, 2, 3, 4]);
        let Input::Frames(seq) = frames::open(&out).unwrap() else {
            panic!()
        };
        assert_eq!(seq.count(), 4);
        let first = seq.get(1).unwrap();
        let second = seq.get(2).unwrap();
        assert_eq!(first.image.dimensions(), (80, 40));
        assert_eq!(first.image[(30, 20)].0, [255, 40, 20, 255]);
        assert_eq!(seq.get(4).unwrap().image, second.image);
        assert_eq!(seq.get(3).unwrap().image[(40, 20)].0, [50, 66, 87, 255]);
        if format == Format::Gif {
            assert_eq!(second.image[(1, 15)].0, [255; 4]);
            assert_eq!(second.milliseconds, 240.);
        } else {
            assert_eq!(second.image[(1, 15)].0, [0; 4]);
            assert_eq!(second.image[(40, 20)].0, [22, 30, 50, 127]);
            assert_eq!(second.milliseconds, 237.);
        }
    }
}

#[test]
fn cancel_and_source_failure_never_replace_an_existing_output() {
    let dir = tempfile::tempdir().unwrap();
    let mut paths = images(dir.path());
    let plan = Animation {
        edge: Some(30),
        cover: true,
        play: Play::Once,
        ..Default::default()
    };
    let path = dir.path().join("keep.gif");
    std::fs::write(&path, b"ok").unwrap();
    for stop in 0..=paths.len() {
        assert!(plan.save(&paths, &path, true, |n| n != stop).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"ok");
    }
    assert!(plan.save(&paths, &path, false, |_| true).is_err());
    assert!(
        plan.save(&paths, &path.with_extension("png"), true, |_| true)
            .is_err()
    );
    assert_eq!(std::fs::read(&path).unwrap(), b"ok");
    plan.save(&paths, &path, true, |_| true).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    assert!(!bytes.windows(11).any(|v| v == b"NETSCAPE2.0"));
    let Input::Frames(seq) = frames::open(&path).unwrap() else {
        panic!()
    };
    assert_eq!(seq.count(), 3);
    assert_eq!(seq.get(1).unwrap().image.dimensions(), (30, 15));
    assert_ne!(seq.get(2).unwrap().image[(0, 0)].0, [255; 4]);
    paths.push(path.clone());
    assert!(plan.save(&paths, &path, true, |_| true).is_err());
    paths.pop();
    paths.push(dir.path().join("missing.png"));
    assert!(plan.save(&paths, &path, true, |_| true).is_err());
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    assert_eq!(dir.path().read_dir().unwrap().count(), 4);
}

fn variable_file(root: &Path) -> frames::Sequence {
    let path = root.join("timing.apng");
    let mut png = png::Encoder::new(std::fs::File::create(&path).unwrap(), 48, 24);
    png.set_color(png::ColorType::Rgba);
    png.set_animated(6, 0).unwrap();
    let mut writer = png.write_header().unwrap();
    for (i, ms) in [75, 60, 80, 120, 240, 100].into_iter().enumerate() {
        writer.set_frame_delay(ms, 1000).unwrap();
        writer
            .write_image_data(&[i as u8 * 25, 0, 0, 128].repeat(48 * 24))
            .unwrap();
    }
    writer.finish().unwrap();
    let Input::Frames(seq) = frames::open(&path).unwrap() else {
        panic!()
    };
    seq
}

#[test]
fn clip_preserves_group_time_and_uses_first_frame_of_each_group() {
    let dir = tempfile::tempdir().unwrap();
    let seq = variable_file(dir.path());
    for format in [
        Format::Gif,
        Format::Apng,
        Format::WebP,
        Format::TransparentGif,
    ] {
        let clip = frames::Clip {
            order: frames::Order::Forward,
            format,
            speed_percent: 200,
            edge: Some(24),
            looping: false,
            matte: [0; 3],
        };
        let dest = dir
            .path()
            .join(format!("short-{format:?}.{}", format.ext()));
        seq.save_clip(2..=6, 2, clip, &dest, false, |_| true)
            .unwrap();
        let Input::Frames(short) = frames::open(&dest).unwrap() else {
            panic!()
        };
        assert_eq!(short.count(), 3);
        for (n, ms) in [70., 180., 50.].into_iter().enumerate() {
            let still = short.get(n + 1).unwrap();
            assert_eq!(still.milliseconds, ms);
            assert_eq!(still.image.dimensions(), (24, 12));
            let red = 25 + 50 * n as u8;
            let expected = match format {
                Format::TransparentGif => [red, 0, 0, 255],
                Format::Apng | Format::WebP => [red, 0, 0, 128],
                Format::Gif => [red.div_ceil(2), 0, 0, 255],
            };
            assert_eq!(still.image[(0, 0)].0, expected);
        }
    }
}

#[test]
fn clip_rejects_one_frame_bad_ranges_and_overwriting_the_source() {
    let dir = tempfile::tempdir().unwrap();
    let seq = variable_file(dir.path());
    let clip = frames::Clip::default();
    let dest = dir.path().join("keep.apng");
    std::fs::write(&dest, b"ok").unwrap();
    for (range, stride) in [(1..=6, 0), (0..=3, 1), (2..=7, 1), (2..=6, 5), (1..=1, 1)] {
        assert!(
            seq.save_clip(range, stride, clip, &dest, true, |_| true)
                .is_err()
        );
    }
    let bytes = std::fs::read(seq.path()).unwrap();
    assert!(
        seq.save_clip(2..=6, 1, clip, seq.path(), true, |_| true)
            .is_err()
    );
    assert_eq!(std::fs::read(seq.path()).unwrap(), bytes);
    for at in 0..=2 {
        assert!(
            seq.save_clip(3..=6, 2, clip, &dest, true, |i| i != at)
                .is_err()
        );
    }
    assert_eq!(std::fs::read(dest).unwrap(), b"ok");
    assert_eq!(dir.path().read_dir().unwrap().count(), 2);
}

#[test]
fn player_caches_durations_without_reusing_the_wrong_frame() {
    let dir = tempfile::tempdir().unwrap();
    let seq = variable_file(dir.path());
    let nav = frames::Navigator::new(seq).unwrap();
    for (i, j, t) in [
        (1, 1, 75.),
        (1, 2, 135.),
        (3, 5, 440.),
        (1, 5, 575.),
        (1, 6, 675.),
        (4, 4, 120.),
        (3, 6, 540.),
    ] {
        let (still, ms) = nav.group(i, j, Default::default()).unwrap();
        assert_eq!(ms, t);
        assert_eq!(still.image[(8, 10)].0[0], (i as u8 - 1) * 25);
    }
    assert!(nav.group(0, 2, Default::default()).is_err());
    assert!(nav.group(1, 7, Default::default()).is_err());
}

#[test]
fn delta_frames_clear_pixels_preserve_duplicates_and_return_to_full_canvas() {
    let dir = tempfile::tempdir().unwrap();
    let mut original = RgbaImage::from_fn(160, 100, |x, y| {
        let v = ((x * 191 + y * 263 + x * y * 23) % 127) as u8;
        Rgba([v, 255 - v, 40, 255])
    });
    let mut paths = Vec::new();
    let mut expected = Vec::new();
    for i in 0..6 {
        match i {
            1 => original[(140, 90)] = Rgba([0; 4]),
            3 => original[(139, 89)] = Rgba([51, 0, 4, 128]),
            4 => {
                original[(0, 0)] = Rgba([0, 0, 0, 255]);
                original[(159, 99)] = Rgba([0, 0, 0, 255]);
            }
            5 => {
                for x in 0..160 {
                    original[(x, 70)] = Rgba([0; 4]);
                }
            }
            _ => {}
        }
        expected.push(original.clone());
        let p = dir.path().join(format!("test-{i}.png"));
        original.save(&p).unwrap();
        paths.push(p);
    }
    for format in [Format::Apng, Format::Gif] {
        let cfg = Animation {
            format,
            ..Default::default()
        };
        let dest = dir.path().join(format!("delta.{}", format.ext()));
        let bytes = cfg.save(&paths, &dest, false, |_| true).unwrap();
        let Input::Frames(seq) = frames::open(&dest).unwrap() else {
            panic!()
        };
        assert_eq!(seq.count(), 6);
        for (i, img) in expected.iter().enumerate() {
            let still = seq.get(i + 1).unwrap();
            assert_eq!(still.milliseconds, 250.);
            if format == Format::Apng {
                assert!(still.image == *img, "APNG frame {i}");
            } else {
                let rgb = pico::edit::flatten(img, cfg.matte);
                assert!(
                    still
                        .image
                        .pixels()
                        .zip(rgb.pixels())
                        .all(|(a, b)| a.0[..3] == b.0 && a[3] == 255),
                    "GIF frame {i}"
                );
            }
        }
        let raw = std::fs::read(&dest).unwrap();
        let dims: Vec<_> = if format == Format::Apng {
            raw.windows(16)
                .filter(|s| &s[..4] == b"fcTL")
                .map(|s| {
                    (
                        u32::from_be_bytes(s[8..12].try_into().unwrap()),
                        u32::from_be_bytes(s[12..16].try_into().unwrap()),
                    )
                })
                .collect()
        } else {
            let mut decoder = gif::DecodeOptions::new().read_info(&raw[..]).unwrap();
            let mut result = vec![];
            while let Some(f) = decoder.read_next_frame().unwrap() {
                result.push((u32::from(f.width), u32::from(f.height)));
            }
            result
        };
        eprintln!("{format:?} {bytes} bytes {dims:?}");
        assert_eq!(
            dims,
            [(160, 100), (1, 1), (1, 1), (1, 1), (160, 100), (160, 1)]
        );
    }
}

#[test]
fn transparent_gif_disposes_sparse_frames_keeps_blank_intervals_and_opaque_black() {
    let dir = tempfile::tempdir().unwrap();
    let mut originals = vec![];
    let mut paths = vec![];
    for i in 0..6 {
        let image = RgbaImage::from_fn(128, 100, |x, y| {
            if i == 1 {
                return Rgba([0, 0, 0, 255]);
            }
            if i == 2 {
                return Rgba([0, 0, 0, 127]);
            }
            if (i * 15..i * 15 + 20).contains(&x) && (22..40).contains(&y) {
                if x % 3 == 1 && i >= 4 {
                    Rgba([10, 12, 14, 77])
                } else if x % 2 == 0 {
                    Rgba([0, 0, 0, 128])
                } else {
                    Rgba([229, 66, 11, 171])
                }
            } else {
                Rgba([100, 80, 0, 0])
            }
        });
        let path = dir.path().join(format!("{i}.png"));
        image.save(&path).unwrap();
        paths.push(path);
        originals.push(image);
    }
    let spec = Animation {
        format: Format::TransparentGif,
        play: Play::Bounce,
        delay_ms: 103,
        ..Default::default()
    };
    let dest = dir.path().join("result.gif");
    spec.save(&paths, &dest, false, |_| true).unwrap();
    let Input::Frames(seq) = frames::open(&dest).unwrap() else {
        panic!()
    };
    assert_eq!(seq.count(), 10);
    for i in 0..seq.count() {
        let frame = seq.get(i + 1).unwrap();
        let original = &originals[spec.index(i, 6).unwrap()];
        assert_eq!(frame.image.dimensions(), original.dimensions());
        assert_eq!(frame.milliseconds, 100.);
        for (p, q) in frame.image.pixels().zip(original.pixels()) {
            if q[3] < 128 {
                assert_eq!(p[3], 0, "frame {i}");
            } else {
                assert_eq!(p.0, [q[0], q[1], q[2], 255], "frame {i}");
            }
        }
    }
    let mut decoder = gif::DecodeOptions::new()
        .read_info(std::fs::File::open(&dest).unwrap())
        .unwrap();
    for i in 0..6 {
        let frame = decoder.read_next_frame().unwrap().unwrap();
        assert_eq!(frame.transparent, Some(0));
        assert_eq!(frame.dispose, gif::DisposalMethod::Background);
        if i == 2 {
            assert_eq!((frame.width, frame.height), (1, 1))
        }
        if i == 3 {
            assert_eq!(
                (frame.left, frame.top, frame.width, frame.height),
                (45, 22, 20, 18)
            )
        }
    }
}
#[test]
fn transparent_gif_reserves_slot_for_alpha_with_more_than_256_colors() {
    let dir = tempfile::tempdir().unwrap();
    let mut paths = vec![];
    for i in 0..2 {
        let path = dir.path().join(format!("{i}.png"));
        RgbaImage::from_fn(256, 64, |x, y| {
            Rgba([
                x as u8,
                (y * 4) as u8,
                88,
                if i == 0 || x % 5 != 3 { 255 } else { 1 },
            ])
        })
        .save(&path)
        .unwrap();
        paths.push(path);
    }
    let dest = dir.path().join("quantized.gif");
    Animation {
        format: Format::TransparentGif,
        ..Default::default()
    }
    .save(&paths, &dest, false, |_| true)
    .unwrap();
    let Input::Frames(seq) = frames::open(&dest).unwrap() else {
        panic!()
    };
    for i in 1..=2 {
        for (x, _, p) in seq.get(i).unwrap().image.enumerate_pixels() {
            assert_eq!(p[3] == 0, i == 2 && x % 5 == 3);
        }
    }
}

#[test]
fn reverse_and_bounce_preserve_variable_frame_delays() {
    use frames::{Clip, Navigator, Order::*, Player};
    let dir = tempfile::tempdir().unwrap();
    let seq = variable_file(dir.path());
    for (order, looping, groups) in [
        (Reverse, false, vec![2, 1, 0]),
        (Bounce, true, vec![0, 1, 2, 1]),
        (Bounce, false, vec![0, 1, 2, 1, 0]),
    ] {
        let spec = Clip {
            order,
            looping,
            speed_percent: 200,
            ..Default::default()
        };
        assert_eq!(spec.steps(3), groups.len());
        let dest = dir.path().join(format!("{order:?}-{looping}.apng"));
        seq.save_clip(2..=6, 2, spec, &dest, false, |_| true)
            .unwrap();
        let Input::Frames(out) = frames::open(&dest).unwrap() else {
            panic!()
        };
        assert_eq!(out.count(), groups.len());
        let mut player = Player::new(Navigator::new(seq.clone()).unwrap(), 2..=6, 2, order);
        for (i, g) in groups.into_iter().enumerate() {
            assert_eq!(spec.group(i, 3), Some(g));
            let output = out.get(i + 1).unwrap();
            let (preview, ms) = player.get(g, Default::default()).unwrap();
            assert_eq!(output.image[(0, 0)][0], 25 + 50 * g as u8);
            assert_eq!(preview.image[(0, 0)], output.image[(0, 0)]);
            assert_eq!(preview.milliseconds, [60., 120., 100.][g]);
            assert_eq!(output.milliseconds, [70., 180., 50.][g]);
            assert_eq!(ms, output.milliseconds * 2.);
        }
    }
}

#[test]
fn webp_odd_origins_repeated_frames_and_erasure_survive_libwebp() {
    let dir = tempfile::tempdir().unwrap();
    let mut inputs = Vec::new();
    let mut expected = vec![];
    let mut image = RgbaImage::new(17, 13);
    image[(0, 0)] = Rgba([8, 207, 187, 61]);
    image[(4, 6)] = Rgba([118, 40, 17, 81]);
    for (n, a) in [0, 87, 87, 255, 0].into_iter().enumerate() {
        image[(5, 7)] = Rgba([30, 222, 178, a]);
        let src = dir.path().join(format!("{n}.png"));
        image.save(&src).unwrap();
        inputs.push(src);
        if a == 0 {
            image[(5, 7)] = Rgba([0; 4]);
        }
        expected.push(image.clone());
    }
    let out = dir.path().join("motion.webp");
    let plan = Animation {
        format: Format::WebP,
        play: Play::Once,
        delay_ms: 53,
        ..Default::default()
    };
    plan.save(&inputs, &out, false, |_| true).unwrap();
    let bytes = std::fs::read(&out).unwrap();
    assert_eq!(
        bytes.len() - 8,
        u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize
    );
    let decoded = webp::AnimDecoder::new(&bytes).decode().unwrap();
    assert_eq!(decoded.loop_count, 1);
    assert_eq!(decoded.len(), expected.len());
    let Input::Frames(seq) = frames::open(&out).unwrap() else {
        panic!()
    };
    for (i, want) in expected.iter().enumerate() {
        let got = decoded.get_frame(i).unwrap();
        assert_eq!(got.get_time_ms(), 53 * (i as i32 + 1));
        assert_eq!(got.get_image(), want.as_raw());
        assert_eq!(seq.get(i + 1).unwrap().image, *want);
    }
    assert!(plan.save(&inputs, &out, true, |n| n != 2).is_err());
    assert_eq!(bytes, std::fs::read(&out).unwrap());
}

#[test]
fn sheet_reuses_clip_framing_and_writes_final_slots_in_one_pass() {
    use frames::{AdjustedClip, Clip, Order, Sheet};
    let dir = tempfile::tempdir().unwrap();
    let seq = variable_file(dir.path());
    for (order, looping, values) in [
        (Order::Forward, true, vec![25, 75, 125]),
        (Order::Reverse, true, vec![125, 75, 25]),
        (Order::Bounce, true, vec![25, 75, 125, 75]),
        (Order::Bounce, false, vec![25, 75, 125, 75, 25]),
    ] {
        let mut calls = vec![];
        let img = seq
            .sheet(
                2..=6,
                2,
                AdjustedClip {
                    clip: Clip {
                        order,
                        looping,
                        edge: Some(8),
                        ..Default::default()
                    },
                    effect: None,
                    crop: Some(pico::edit::Rect {
                        x: 5,
                        y: 3,
                        w: 16,
                        h: 16,
                    }),
                },
                Sheet { columns: 2, gap: 3 },
                |done| {
                    calls.push(done);
                    true
                },
            )
            .unwrap();
        assert_eq!(calls.len(), 7);
        assert_eq!(calls.last(), Some(&values.len()));
        assert_eq!(
            img.dimensions(),
            (19, 11 * (values.len() as u32).div_ceil(2) - 3)
        );
        assert_eq!(img[(9, 1)].0, [0; 4]);
        if values.len() % 2 == 1 {
            assert_eq!(img[(12, img.height() - 1)].0, [0; 4]);
        }
        for (i, r) in values.into_iter().enumerate() {
            assert_eq!(
                img[(11 * (i as u32 % 2), 11 * (i as u32 / 2))].0,
                [r, 0, 0, 128]
            );
        }
    }
}

#[test]
fn sheet_bounds_incomplete_groups_and_cancellation() {
    use frames::{Clip, Sheet};
    let dir = tempfile::tempdir().unwrap();
    let seq = variable_file(dir.path());
    let s = Sheet::default();
    let clip = Clip::default();
    assert!(s.grid((1200, 1600), 64).is_err());
    assert_eq!(s.grid((200, 100), 8).unwrap().size, (400, 400));
    assert!(s.grid((1, 1), 0).is_err());
    assert!(seq.sheet(1..=6, 2, clip, s, |i| i < 2).is_err());
    assert!(seq.sheet(1..=7, 1, clip, s, |_| true).is_err());
    assert!(seq.sheet(1..=6, 0, clip, s, |_| true).is_err());
    assert_eq!(
        seq.sheet(2..=5, usize::MAX, clip, s, |_| true).unwrap(),
        seq.get(2).unwrap().image
    );
    let strip = seq
        .sheet(
            2..=5,
            2,
            clip,
            Sheet {
                columns: u32::MAX,
                gap: 0,
            },
            |_| true,
        )
        .unwrap();
    assert_eq!(strip.dimensions(), (96, 24));
    assert_eq!(strip[(95, 0)].0, [75, 0, 0, 128]);
}

#[test]
fn sheet_splits_back_into_the_same_frames_with_no_gutter_or_padding_frames() {
    use pico::slices::Slices;
    let dir = tempfile::tempdir().unwrap();
    let seq = variable_file(dir.path());
    let sheet = seq
        .sheet(
            1..=5,
            1,
            frames::Clip::default(),
            frames::Sheet { columns: 3, gap: 7 },
            |_| true,
        )
        .unwrap();
    let plan = Slices {
        cols: 3,
        rows: 2,
        gap: 7,
        skipped: [5].into(),
        ..Default::default()
    };
    let cfg = Animation {
        format: Format::WebP,
        delay_ms: 112,
        ..Default::default()
    };
    let strip = plan.strip(sheet.dimensions(), cfg, true).unwrap();
    assert_eq!(strip.size(), (48, 24));
    assert_eq!(strip.count(), 5);
    let path = dir.path().join("restored.webp");
    strip.save(&sheet, None, &path, false, |_| true).unwrap();
    let Input::Frames(other) = frames::open(&path).unwrap() else {
        panic!()
    };
    assert_eq!(other.count(), 5);
    for i in 1..=5 {
        let still = other.get(i).unwrap();
        assert_eq!(still.image, seq.get(6 - i).unwrap().image);
        assert_eq!(still.milliseconds, 112.);
    }
}

#[test]
fn sheet_timing_follows_skips_reversed_frames_and_partial_last_groups() {
    let dir = tempfile::tempdir().unwrap();
    let seq = variable_file(dir.path());
    let pack = seq
        .timed_sheet(
            2..=6,
            2,
            frames::Clip {
                order: frames::Order::Reverse,
                speed_percent: 200,
                ..Default::default()
            },
            frames::Sheet { columns: 2, gap: 5 },
            |_| true,
        )
        .unwrap();
    let size = pack.image.dimensions();
    assert_eq!(pack.layout.delays, [50., 180., 70.]);
    let mut plan = pack.layout.slices(size).unwrap();
    assert!(pack.layout.matches(size, &plan));
    plan.skipped.clear();
    assert!(!pack.layout.matches(size, &plan));
    plan.skipped = [1, 3].into();
    assert!(pack.layout.matches(size, &plan));
    assert!(!pack.layout.matches((105, 52), &plan));
    let strip = plan
        .strip(
            size,
            Animation {
                format: Format::Apng,
                ..Default::default()
            },
            true,
        )
        .unwrap()
        .timed(&pack.layout.delays)
        .unwrap();
    let dest = dir.path().join("rebuilt.apng");
    strip
        .save(&pack.image, None, &dest, false, |_| true)
        .unwrap();
    let Input::Frames(output) = frames::open(&dest).unwrap() else {
        panic!()
    };
    assert_eq!(output.get(1).unwrap().milliseconds, 70.);
    assert_eq!(output.get(2).unwrap().milliseconds, 50.);
    assert_eq!(output.get(1).unwrap().image, seq.get(2).unwrap().image);
}

fn textured_inputs(root: &Path) -> Vec<PathBuf> {
    (0..3u32)
        .map(|k| {
            let path = root.join(format!("photo-{k}.png"));
            let mut value = 1337 + k * 13;
            RgbaImage::from_fn(180, 120, |x, y| {
                value = value.wrapping_mul(1664525).wrapping_add(1013904223);
                let [a, b, c, _] = value.to_le_bytes();
                Rgba([a, b, c, if x < 12 && y < 12 { 0 } else { 255 }])
            })
            .save(&path)
            .unwrap();
            path
        })
        .collect()
}

#[test]
fn cap_retries_from_the_original_frames_and_measures_real_encodings() {
    use pico::animation::Target;
    let d = tempfile::tempdir().unwrap();
    let paths = textured_inputs(d.path());
    for format in [
        Format::Apng,
        Format::WebP,
        Format::Gif,
        Format::TransparentGif,
    ] {
        let spec = Animation {
            format,
            play: Play::Bounce,
            delay_ms: 110,
            ..Default::default()
        };
        let path = d.path().join(format!("trial-{format:?}.{}", format.ext()));
        let mut seen = vec![];
        let report = spec
            .save_to(
                &paths,
                Target {
                    path: &path,
                    overwrite: false,
                    limit_kib: Some(12),
                },
                |n| {
                    seen.push(n);
                    true
                },
            )
            .unwrap();
        assert!(report.bytes <= 12 * 1024 && report.size.0 < 180 && report.size.0 > 8);
        assert_eq!(report.bytes, path.metadata().unwrap().len());
        assert_eq!(*seen.last().unwrap(), 4 * report.passes);
        assert!(seen.is_sorted());
        let Input::Frames(seq) = frames::open(&path).unwrap() else {
            panic!()
        };
        assert_eq!(seq.count(), 4);
        for i in 1..=4 {
            let f = seq.get(i).unwrap();
            assert_eq!(f.image.dimensions(), report.size);
            assert_eq!(f.milliseconds, 110.);
        }
        println!("{format:?} {report:?}");
    }
}

#[test]
fn budget_cancellation_and_impossible_limits_keep_destination_and_inputs() {
    use pico::animation::Target;
    let d = tempfile::tempdir().unwrap();
    let paths = textured_inputs(d.path());
    let path = d.path().join("out.apng");
    let before = b"keep existing";
    std::fs::write(&path, before).unwrap();
    let spec = Animation {
        format: Format::Apng,
        ..Default::default()
    };
    let target = Target {
        path: &path,
        overwrite: true,
        limit_kib: Some(4),
    };
    let mut stopped_at = 0;
    assert!(
        spec.save_to(&paths, target, |n| {
            stopped_at = n;
            n < 5
        })
        .is_err()
    );
    assert_eq!(stopped_at, 5);
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert!(
        spec.save_to(
            &paths,
            Target {
                overwrite: false,
                ..target
            },
            |_| true
        )
        .is_err()
    );
    let many = vec![paths[0].clone(); 24];
    let result = spec.save_to(
        &many,
        Target {
            limit_kib: Some(1),
            ..target
        },
        |_| true,
    );
    assert!(result.is_err());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 4);
    let report = spec
        .save_to(
            &paths,
            Target {
                limit_kib: Some(1024),
                ..target
            },
            |_| true,
        )
        .unwrap();
    assert_eq!(report.size, (180, 120));
    assert_eq!(report.passes, 1);
    let Input::Frames(seq) = frames::open(&path).unwrap() else {
        panic!()
    };
    let original = std::fs::read(&path).unwrap();
    assert!(
        seq.save_clip_to(1..=3, 1, frames::Clip::default(), target, |_| true)
            .is_err()
    );
    assert_eq!(original, std::fs::read(&path).unwrap());
}

#[test]
fn capped_clips_keep_variable_delays_and_resample_only_once() {
    use pico::animation::Target;
    let d = tempfile::tempdir().unwrap();
    let paths = textured_inputs(d.path());
    let path = d.path().join("source.apng");
    let mut encoder = png::Encoder::new(std::fs::File::create(&path).unwrap(), 180, 120);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_animated(3, 0).unwrap();
    let mut writer = encoder.write_header().unwrap();
    for (p, ms) in paths.iter().zip([72, 134, 250]) {
        writer.set_frame_delay(ms, 1000).unwrap();
        writer
            .write_image_data(&image::open(p).unwrap().into_rgba8())
            .unwrap();
    }
    writer.finish().unwrap();
    let Input::Frames(seq) = frames::open(&path).unwrap() else {
        panic!()
    };
    let out = d.path().join("reverse.apng");
    let spec = frames::Clip {
        order: frames::Order::Reverse,
        ..Default::default()
    };
    let report = seq
        .save_clip_to(
            1..=3,
            1,
            spec,
            Target {
                path: &out,
                overwrite: false,
                limit_kib: Some(7),
            },
            |_| true,
        )
        .unwrap();
    assert!(report.bytes <= 7 * 1024 && report.passes > 1);
    let Input::Frames(encoded) = frames::open(&out).unwrap() else {
        panic!()
    };
    for i in 1..=3 {
        let a = seq.get(4 - i).unwrap();
        let b = encoded.get(i).unwrap();
        assert_eq!(a.milliseconds, b.milliseconds);
        let expected = pico::edit::resize(&a.image, report.size, false).unwrap();
        for (p, q) in expected.pixels().zip(b.image.pixels()) {
            if p[3] == 0 {
                assert_eq!(q.0, [0; 4]);
            } else {
                assert_eq!(p, q)
            }
        }
    }
}

#[test]
fn timed_bounce_inherits_delay_and_keeps_each_override_after_recompression() {
    use pico::animation::Target;
    let dir = tempfile::tempdir().unwrap();
    let paths = textured_inputs(dir.path());
    for format in [
        Format::Apng,
        Format::WebP,
        Format::Gif,
        Format::TransparentGif,
    ] {
        let spec = Animation {
            format,
            play: Play::Bounce,
            delay_ms: 113,
            ..Default::default()
        };
        let out = dir
            .path()
            .join(format!("timed-{format:?}.{}", format.ext()));
        let target = Target {
            path: &out,
            overwrite: false,
            limit_kib: Some(12),
        };
        assert!(
            spec.save_timed_to(&paths, &[Some(30)], target, |_| true)
                .is_err()
        );
        assert!(!out.exists());
        let report = spec
            .save_timed_to(&paths, &[None, Some(626), Some(1615)], target, |_| true)
            .unwrap();
        assert!(report.passes > 1 && report.bytes <= 12 * 1024);
        let Input::Frames(seq) = frames::open(&out).unwrap() else {
            panic!()
        };
        let times = if matches!(format, Format::Gif | Format::TransparentGif) {
            [110., 630., 1620., 630.]
        } else {
            [113., 626., 1615., 626.]
        };
        assert_eq!(seq.count(), 4);
        for (i, ms) in times.into_iter().enumerate() {
            assert_eq!(seq.get(i + 1).unwrap().milliseconds, ms, "{format:?} {i}");
        }
    }
}
