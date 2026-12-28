//! Render just the editor scene to an offscreen target. No display capture,
//! clipboard, native dialogs or user files are involved.
use super::*;
// Keep the lighthouse for existing editing scenarios with fixed sample points.
const CAPE: &[u8] = include_bytes!("../assets/cape.svg");
use std::time::Duration;

#[cfg(target_os = "macos")]
pub(super) fn swatch_frames(path: &std::path::Path) -> anyhow::Result<()> {
    let mut png = png::Encoder::new(std::fs::File::create(path)?, 256, 192);
    png.set_color(png::ColorType::Rgba);
    png.set_animated(5, 0)?;
    png.set_frame_delay(1, 8)?;
    let mut writer = png.write_header()?;
    let colors = [
        [28, 41, 66, 255],
        [90, 121, 153, 255],
        [166, 196, 212, 255],
        [249, 231, 202, 255],
        [224, 82, 42, 255],
    ];
    for i in 0..5 {
        writer.write_image_data(&RgbaImage::from_fn(256, 192, |x, _| {
            image::Rgba(colors[(x as usize * 5 / 256 + i) % 5])
        }))?;
    }
    writer.finish()?;
    Ok(())
}

#[cfg(target_os = "macos")]
pub(super) fn beacon_frames(path: &std::path::Path) -> anyhow::Result<()> {
    let mut png = png::Encoder::new(std::fs::File::create(path)?, 400, 320);
    png.set_color(png::ColorType::Rgba);
    png.set_animated(5, 0)?;
    png.set_frame_delay(1, 5)?;
    let art = files::raster(include_bytes!("../assets/beacon.svg"), Some((260, 260)))?;
    let mut writer = png.write_header()?;
    for i in 0..5 {
        let mut image = RgbaImage::from_pixel(400, 320, image::Rgba([255; 4]));
        if i != 3 {
            image::imageops::overlay(&mut image, &art, 70 + i * 10, 30);
        }
        writer.write_image_data(&image)?;
    }
    writer.finish()?;
    Ok(())
}

pub(super) fn ramp_example() -> Source {
    let art = files::decode(include_bytes!("../assets/beacon.svg").to_vec(), true).unwrap();
    let ramp = pico::mask::Ramp([
        [230, 221, 248],
        [155, 181, 230],
        [252, 205, 155],
        [229, 157, 174],
    ]);
    let mut pixels = RgbaImage::from_fn(980, 820, |x, y| {
        let [r, g, b] = ramp.color(x as f32 / 979., y as f32 / 819.);
        image::Rgba([r, g, b, 255])
    });
    image::imageops::overlay(&mut pixels, art.pixels.as_ref(), 90, 30);
    Source {
        pixels: Arc::new(pixels),
        svg: None,
    }
}

pub(super) fn transparent_sheet() -> Source {
    let sheet = include_str!("../tests/data/sheet.svg")
        .lines()
        .enumerate()
        .filter_map(|(i, s)| (i != 1).then_some(s))
        .collect::<String>();
    files::decode(sheet.into_bytes(), true).unwrap()
}
fn click(window: &mut Window, cx: &mut App, position: Point<Pixels>, modifiers: Modifiers) {
    window.dispatch_event(
        MouseDownEvent {
            position,
            modifiers,
            button: MouseButton::Left,
            click_count: 1,
            first_mouse: false,
        }
        .to_platform_input(),
        cx,
    );
    window.dispatch_event(
        MouseUpEvent {
            position,
            modifiers,
            button: MouseButton::Left,
            click_count: 1,
        }
        .to_platform_input(),
        cx,
    );
}
pub(super) fn render() -> anyhow::Result<()> {
    let platform = gpui_platform::current_platform(true);
    let mut cx = HeadlessAppContext::with_platform(
        platform.text_system(),
        Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    std::fs::create_dir_all("target/fixtures")?;
    #[cfg(target_os = "macos")]
    std::fs::create_dir_all("tmp/pdfs")?;
    #[cfg(target_os = "macos")]
    let dir = tempfile::tempdir_in("tmp/pdfs")?;
    let sample = files::decode(CAPE.to_vec(), true)?;
    let tex = tasks::texture(&sample.pixels);
    let names: Vec<_> = std::env::args().skip(2).collect();
    let english = names.iter().any(|n| n == "--en");
    pico::i18n::set_english(english);
    let dark = names.iter().any(|n| n == "--dark");
    let increased = names.iter().any(|n| n == "--increase-contrast");
    let names: Vec<_> = names
        .into_iter()
        .filter(|n| n != "--en" && n != "--dark" && n != "--increase-contrast")
        .collect();
    for (name, width, height, tool) in [
        #[cfg(target_os = "macos")]
        ("inputpdf", 1020., 740., None),
        #[cfg(target_os = "macos")]
        ("pdfcrop", 1020., 740., None),
        #[cfg(target_os = "macos")]
        ("frames", 960., 660., None),
        #[cfg(target_os = "macos")]
        ("framekey", 1020., 800., None),
        ("framesteps", 1120., 902., None),
        ("clipcrop", 930., 680., None),
        ("clip", 1020., 800., None),
        ("sheet", 1020., 800., None),
        #[cfg(target_os = "macos")]
        ("spotlight", 1070., 820., Some(Tool::Read)),
        ("private", 1100., 833., Some(Tool::Read)),
        ("table", 1050., 816., Some(Tool::Read)),
        ("tableedit", 1050., 816., Some(Tool::Read)),
        ("lineedit", 960., 680., Some(Tool::Read)),
        ("reading", 960., 680., Some(Tool::Read)),
        ("remap", 1050., 810., Some(Tool::Remap)),
        ("dominant", 1010., 760., Some(Tool::Key)),
        ("swatches", 980., 700., Some(Tool::Key)),
        ("faded", 1050., 770., Some(Tool::Key)),
        ("singlepaint", 1050., 770., Some(Tool::Key)),
        ("gaps", 1070., 852., Some(Tool::Slices)),
        ("free", 1010., 720., Some(Tool::Slices)),
        ("tileclip", 1100., 1010., Some(Tool::Slices)),
        ("paginated", 1010., 800., Some(Tool::Slices)),
        ("scrolling", 1030., 892., Some(Tool::Slices)),
        ("slices", 980., 710., Some(Tool::Slices)),
        ("backplate", 1050., 760., Some(Tool::Key)),
        ("replacebg", 1030., 913., Some(Tool::Key)),
        ("fringe", 1040., 955., Some(Tool::Key)),
        ("stops", 1050., 855., Some(Tool::Key)),
        ("vectorbatch", 1020., 764., Some(Tool::Key)),
        ("vector", 960., 680., Some(Tool::Export)),
        #[cfg(target_os = "macos")]
        ("parts", 1100., 895., Some(Tool::Key)),
        ("group", 1100., 815., Some(Tool::Key)),
        ("people", 1080., 810., Some(Tool::Crop)),
        ("pixelcrop", 1050., 795., Some(Tool::Crop)),
        ("curve", 1024., 815., Some(Tool::Tone)),
        ("crop", 1040., 755., Some(Tool::Crop)),
        ("trim", 950., 750., Some(Tool::Crop)),
        ("copies", 1120., 850., Some(Tool::Size)),
        ("print", 980., 710., Some(Tool::Size)),
        ("padding", 1060., 832., Some(Tool::Size)),
        ("info", 970., 710., Some(Tool::Key)),
        ("density", 890., 640., Some(Tool::Export)),
        ("clipavatar", 1080., 832., Some(Tool::Size)),
        ("clipframe", 1080., 840., Some(Tool::Frame)),
        ("avatar", 960., 700., Some(Tool::Size)),
        ("outline", 980., 724., Some(Tool::Outline)),
        ("pair", 1080., 826., Some(Tool::Compare)),
        ("aligned", 1050., 938., Some(Tool::Compare)),
        ("diff", 1050., 810., Some(Tool::Compare)),
        ("gradient", 1010., 865., Some(Tool::Frame)),
        ("captionarea", 1030., 790., Some(Tool::Frame)),
        ("shadow", 1100., 790., Some(Tool::Frame)),
        ("clone", 1000., 795., Some(Tool::Local)),
        ("marquee", 1024., 826., Some(Tool::Local)),
        ("localtone", 1060., 848., Some(Tool::Local)),
        ("brush", 986., 740., Some(Tool::Local)),
        ("coverbatch", 1020., 760., Some(Tool::Region)),
        ("redact", 960., 680., Some(Tool::Region)),
        ("qr", 856., 623., None),
        ("贴码", 960., 728., Some(Tool::Overlay)),
        ("qrform", 850., 620., Some(Tool::Overlay)),
        ("decoded", 920., 690., Some(Tool::Read)),
        ("blank", 850., 620., None),
        ("welcome", 960., 650., None),
        ("recent", 850., 620., None),
        ("welcomehelp", 850., 620., None),
        ("batchcompact", 850., 620., Some(Tool::Key)),
        ("notice", 850., 620., Some(Tool::Key)),
        ("stencil", 1010., 770., Some(Tool::Alpha)),
        ("guide", 1040., 810., Some(Tool::Key)),
        ("quick", 850., 620., Some(Tool::Key)),
        ("popup", 1000., 725., Some(Tool::Key)),
        ("popupcorner", 850., 610., Some(Tool::Key)),
        ("direct", 1000., 725., Some(Tool::Key)),
        ("search", 1000., 725., Some(Tool::Key)),
        ("pins", 1000., 725., Some(Tool::Key)),
        ("pieces", 1020., 730., Some(Tool::Alpha)),
        ("alpha", 1040., 805., Some(Tool::Alpha)),
        ("extract", 1000., 700., Some(Tool::Extract)),
        ("unmatte", 1010., 710., Some(Tool::Extract)),
        ("defocus", 1130., 870., Some(Tool::Key)),
        ("cleared", 1040., 850., Some(Tool::Key)),
        ("backing", 1040., 780., Some(Tool::Key)),
        ("mask", 1080., 850., Some(Tool::Key)),
        ("browse", 1160., 780., Some(Tool::Browse)),
        ("browsecompact", 850., 620., Some(Tool::Browse)),
        ("editmenu", 850., 620., Some(Tool::Browse)),
        ("key", 1160., 780., Some(Tool::Key)),
        ("ramp", 1120., 850., Some(Tool::Key)),
        ("callout", 1130., 868., Some(Tool::Mark)),
        ("caption", 1030., 796., Some(Tool::Mark)),
        ("lens", 1100., 850., Some(Tool::Mark)),
        ("handles", 980., 736., Some(Tool::Mark)),
        ("mark", 980., 740., Some(Tool::Mark)),
        ("fontlist", 1030., 800., Some(Tool::Mark)),
        ("revise", 1040., 880., Some(Tool::Mark)),
        ("arrows", 1020., 826., Some(Tool::Mark)),
        ("project", 1140., 846., Some(Tool::Overlay)),
        ("overlay", 990., 760., Some(Tool::Overlay)),
        ("ink", 1090., 886., Some(Tool::Overlay)),
        ("stamp", 1100., 780., Some(Tool::Stamp)),
        ("history", 1040., 700., Some(Tool::History)),
        ("searchable", 1050., 805., Some(Tool::Export)),
        ("pdf", 880., 665., Some(Tool::Export)),
        ("rename", 860., 630., Some(Tool::Key)),
        ("motion", 1050., 700., None),
        ("motiongif", 900., 680., None),
        ("motiontiny", 850., 620., None),
        ("index", 1190., 812., None),
        ("rounded", 1190., 948., None),
        ("rows", 1190., 868., None),
        ("across", 1080., 810., None),
        ("seam", 1040., 750., None),
        ("album", 1100., 720., Some(Tool::Key)),
        ("steps", 960., 720., Some(Tool::Filter)),
        ("proof", 960., 700., Some(Tool::Filter)),
        ("recipe", 850., 640., Some(Tool::Key)),
        ("margins", 1010., 780., Some(Tool::Crop)),
        ("batchcrop", 1010., 754., Some(Tool::Crop)),
        ("bookdoc", 1040., 730., Some(Tool::Key)),
        ("cleanup", 940., 668., Some(Tool::Key)),
        ("orient", 950., 718., Some(Tool::Key)),
        ("batchdoc", 980., 730., Some(Tool::Key)),
        ("fixed", 1040., 970., Some(Tool::Key)),
        ("width", 1040., 828., Some(Tool::Key)),
        ("similar", 920., 620., Some(Tool::Key)),
        ("duplicates", 850., 610., Some(Tool::Key)),
        ("watermark", 982., 752., Some(Tool::Key)),
        ("folders", 850., 640., Some(Tool::Key)),
        ("batch", 960., 660., Some(Tool::Key)),
        ("detail", 1100., 824., Some(Tool::Export)),
        ("pnglimit", 1024., 840., Some(Tool::Export)),
        ("live", 995., 798., Some(Tool::Export)),
        ("sizes", 1040., 870., Some(Tool::Export)),
        ("loss", 1080., 840., Some(Tool::Export)),
        ("jpeg", 960., 680., Some(Tool::Export)),
        ("poster", 1050., 820., Some(Tool::Filter)),
        ("grade", 1050., 820., Some(Tool::Filter)),
        ("duo", 1020., 735., Some(Tool::Filter)),
        ("solo", 1060., 828., Some(Tool::Tone)),
        ("mixer", 1050., 810., Some(Tool::Tone)),
        ("balance", 1040., 780., Some(Tool::Tone)),
        ("lift", 1080., 920., Some(Tool::Key)),
        ("wand", 980., 820., Some(Tool::Key)),
        ("viewer", 850., 620., Some(Tool::Key)),
        ("strip", 850., 620., Some(Tool::Key)),
        ("fill", 1100., 940., Some(Tool::Key)),
        ("polygon", 1024., 795., Some(Tool::Key)),
        ("lasso", 1060., 800., Some(Tool::Key)),
        ("tinted", 1030., 840., Some(Tool::Key)),
        ("limited", 1010., 840., Some(Tool::Key)),
        ("levels", 1000., 820., Some(Tool::Tone)),
        ("tone", 1160., 780., Some(Tool::Tone)),
        ("sample", 850., 620., Some(Tool::Key)),
        ("tolerance", 1080., 860., Some(Tool::Key)),
        ("protected", 1180., 972., Some(Tool::Key)),
        ("huekey", 1080., 928., Some(Tool::Key)),
        ("contrast", 1010., 824., Some(Tool::Key)),
        ("folder", 850., 620., Some(Tool::Key)),
        ("compact", 850., 620., Some(Tool::Correct)),
        ("turn", 1040., 725., Some(Tool::Correct)),
        ("svgz", 940., 780., Some(Tool::Export)),
        ("layered", 1050., 834., Some(Tool::Export)),
        ("coverage", 1060., 900., Some(Tool::Export)),
        ("traced", 1050., 838., Some(Tool::Export)),
        ("current", 1000., 760., Some(Tool::Export)),
        ("silhouette", 1080., 900., Some(Tool::Export)),
        ("sharp", 910., 700., Some(Tool::Key)),
        ("block", 910., 700., Some(Tool::Key)),
        ("tiny", 980., 720., Some(Tool::Variants)),
        ("variants", 960., 720., Some(Tool::Variants)),
        ("icns", 890., 695., Some(Tool::Export)),
        ("formats", 920., 660., Some(Tool::Export)),
        ("export", 850., 620., Some(Tool::Export)),
    ] {
        if !names.is_empty() && !names.iter().any(|s| s == name) {
            continue;
        }
        let temp = matches!(
            name,
            "folders" | "seam" | "across" | "info" | "folder" | "strip"
        )
        .then(|| tempfile::tempdir().unwrap());
        let handle = cx.open_window(size(px(width), px(height)), |window, cx| {
            cx.new(|cx| {
                cx.set_global(ui::theme::FixtureContrast(increased));
                cx.set_global(if dark{ui::theme::Theme::Dark}else{ui::theme::Theme::Light});
                let mut app = Pico::new(window, cx);
                if matches!(name, "welcome" | "recent" | "welcomehelp") {
                    menu::recent::clear(cx);
                    if name == "recent" {
                        for path in ["assets/cape.svg", "assets/beacon.svg", "tests/data/tide.svg"] {
                            menu::recent::remember(std::path::Path::new(path), cx);
                        }
                    }
                }
                #[cfg(target_os = "macos")]
                if matches!(name,"frames"|"clip"|"framekey"|"framesteps"|"clipcrop"|"sheet") {
                    let path = dir.path().join(if matches!(name,"framekey"|"framesteps"|"clipcrop"|"sheet"){"灯塔.apng"}else{"海岸色卡.apng"});
                    if matches!(name,"framekey"|"framesteps"|"clipcrop"|"sheet"){beacon_frames(&path).unwrap()}else{swatch_frames(&path).unwrap()};
                    app.open(path, cx);
                }
                #[cfg(target_os = "macos")]
                if matches!(name,"inputpdf"|"pdfcrop") {
                    let path = dir.path().join(if name=="inputpdf" {"海岬图集.pdf"}else{"海岬画册.pdf"});
                    pico::pdf::Book {
                        paper: pico::pdf::Paper::Auto,
                        margin_mm: 10,
                        ..Default::default()
                    }
                    .save(
                        &[
                            PathBuf::from("assets/cape.svg"),
                            PathBuf::from("macos/icon.svg"),
                        ],
                        &path,
                        false,
                        |_| true,
                    )
                    .unwrap();
                    app.open(path, cx);
                }
                if name=="folders" {
                    let root=temp.as_ref().unwrap().path().join("旅行手记");
                    for (i,(folder,path)) in [("封面","assets/cape.svg"),("海边","assets/beacon.svg"),("海边","tests/data/tide.svg"),("手绘","tests/data/portrait.svg")].iter().enumerate(){
                       std::fs::create_dir_all(root.join(folder)).unwrap();
                       std::fs::copy(path,root.join(folder).join(format!("插画 0{}.svg",i+1))).unwrap();
                    }
                    app.add_batch(vec![],cx);
                    app.add_folders(vec![root],cx);
                }
                if matches!(name,"rounded"|"index"|"rows"|"motion"|"motiontiny"|"motiongif") {
                    app.add_batch(["assets/cape.svg","assets/beacon.svg","macos/icon.svg","tests/data/portrait.svg"].map(PathBuf::from).to_vec(),cx);
                }
                if matches!(name,"seam"|"across") {
                    let shots = temp.as_ref().unwrap();
                    let inputs = (0..3)
                        .map(|i| {
                            let path = shots.path().join(format!("截图 0{}.png", i + 1));
                            image::imageops::crop_imm(
                                sample.pixels.as_ref(),
                                if name=="across"{400*i}else{380},
                                if name=="across"{242}else{300*i},
                                if name=="across"{620}else{680},
                                480,
                            )
                            .to_image()
                            .save(&path)
                            .unwrap();
                            path
                        })
                        .collect();
                    app.add_batch(inputs, cx);
                }
                if name=="qr"{
                    app.dispatch(Command::MakeQr,window,cx);
                    app.entry.insert("https://example.org/pico");app.refresh_qr(cx);
                    app.dispatch(Command::QrInk([26,49,80]),window,cx);
                }
                if name == "blank" {
                    app.dispatch(Command::Blank, window, cx);
                }
                if let Some(tool) = tool {
                    if matches!(name,"browse"|"browsecompact"|"editmenu"|"key") {
                        let image = files::decode(EXAMPLE.to_vec(),true).unwrap();
                        let preview = tasks::texture(&image.pixels);
                        app.install_file(None, tr!("雪山 · 示例.svg").into(),image,preview,cx);
                    } else {
                        app.doc = Some(Document::new(None, (if english {"Cape · Sample.svg"} else {"海岬 · 示例.svg"}).into(), sample.clone()));
                        app.set_base_and_original(tex.clone(), cx);
                    }
                    app.enter_tool(tool);
                    if name == "browse" && english {
                        ui::search::pins::clear_fixture(cx);
                        app.dispatch(Command::Language(Language::Chinese), window, cx);
                        assert_eq!(tr!("语言"), "语言");
                        app.dispatch(Command::Language(Language::English), window, cx);
                        assert_eq!(tr!("语言"), "Language");
                        assert!(app.doc.is_some());
                    }
                    if matches!(name, "outline"|"gradient") {
                        let shape=files::decode(include_bytes!("../assets/beacon.svg").to_vec(),true).unwrap();
                        app.doc=Some(Document::new(None,"灯塔.svg".into(),shape.clone()));
                        app.set_base_and_original(tasks::texture(&shape.pixels),cx);
                        app.switch_tool(tool,cx);
                        if name=="gradient" {app.settings.pad=[48;4];app.dispatch(Command::Gradient(false),window,cx);}
                    }
                    #[cfg(target_os="macos")]
                    if name=="defocus"{
                        app.dispatch(Command::Subject,window,cx);
                    }
                    if matches!(name,"mask"|"backing"|"cleared"){
                        app.dispatch(Command::AutoBackground,window,cx);
                    }
                    if matches!(name,"paginated"|"scrolling"){
                        let text=r##"<svg xmlns="http://www.w3.org/2000/svg" width="640" height="1670" viewBox="0 0 640 1670">
                        <rect width="100%" height="100%" fill="#fff"/>
                        <g font-family="Helvetica Neue, PingFang SC" fill="#20242c">
                        <text x="46" y="103" font-size="49" font-weight="bold">海岬散步</text>
                        <text x="48" y="154" font-size="23" fill="#6a727b">周末路线    /    约 3.5 公里</text>
                        <g font-size="32" font-weight="bold">
                        <text x="48" y="694">01    码头到松林</text>
                        <text x="48" y="933">02    海岸步道</text>
                        <text x="48" y="1390">03    旧灯塔</text>
                        </g>
                        <g font-size="25">
                        <text x="48" y="754">沿着防波堤向北走，穿过小片松林。</text>
                        <text x="48" y="802">回头能看见渔船从港口出发。</text>
                        <text x="48" y="996">转过弯，海面从树梢间露出来。</text>
                        <text x="48" y="1454">坐在台阶上，看日落把海面染成橙色。</text>
                        <text x="48" y="1500">从灯塔后的小路回到车站。</text>
                        </g>
                        <path stroke="#d8d9db" d="M48 1568H590"/>
                        <text x="48" y="1620" font-size="21">海边手记     /     第 4 期</text></g></svg>"##;
                        let mut pixels=files::raster(text.as_bytes(),None).unwrap();
                        let cape=files::raster(CAPE,Some((640,480))).unwrap();
                        let light=files::raster(include_bytes!("../assets/beacon.svg"),Some((300,285))).unwrap();
                        image::imageops::overlay(&mut pixels,&cape,0,164);
                        image::imageops::overlay(&mut pixels,&light,170,1034);
                        if name=="scrolling"{
                            let path=std::path::PathBuf::from("target/fixtures/长图来源.png");
                            pixels.save(&path).unwrap();
                            let png=Arc::new(files::LongPng::open(&path).unwrap());
                            let page=Source{pixels:png.preview().clone(),svg:None};
                            let tex=tasks::texture(&page.pixels);
                            app.install_file(None,"海岬散步 · 分页预览.png".into(),page,tex,cx);
                            app.begin_pagination(png,cx);
                            app.read_at(canvas::ViewFit::Width);
                            return app;
                        }
                        let tex=tasks::texture(&pixels);
                        app.doc=Some(Document::generated("海岬散步.png".into(),Source{pixels:Arc::new(pixels),svg:None}));
                        app.set_base_and_original(tex,cx);
                        app.enter_tool(tool);
                        app.slices_action(ui::slices::SliceCommand::Pages(ui::slices::PageAction::Paginate),cx);
                    }
                    if name=="tileclip"{
                        use ui::slices::SliceCommand as S;
                        let mut pixels=RgbaImage::from_pixel(736,488,image::Rgba([249,249,248,255]));
                        let art=files::raster(include_bytes!("../assets/beacon.svg"),Some((178,178))).unwrap();
                        for (i,y) in [45,29,15,8,15,29].into_iter().enumerate(){
                            image::imageops::overlay(&mut pixels,&art,(i as i64%3)*248+31,(i as i64/3)*248+y);
                        }
                        let source=Source{pixels:Arc::new(pixels),svg:None};
                        let tex=tasks::texture(&source.pixels);
                        app.doc=Some(Document::new(None,"灯塔-帧图.png".into(),source));
                        app.set_base_and_original(tex,cx);
                        app.enter_tool(tool);
                        app.slices_action(S::Grid(3,2),cx);
                        app.settings.slices.gap=8;
                        app.slices_action(S::Output(true),cx);
                    }
                    if name=="gaps"{
                        use ui::slices::SliceCommand as S;
                        let icons=files::decode(include_bytes!("../tests/data/sheet.svg").to_vec(),true).unwrap();
                        app.doc=Some(Document::new(None,"海边 · 图标集.svg".into(),icons.clone()));
                        app.set_base_and_original(tasks::texture(&icons.pixels),cx);
                        app.enter_tool(tool);
                        app.slices_action(S::Method(pico::slices::Method::Free),cx);
                        app.slices_action(S::Gaps,cx);
                        app.slices_action(S::Solid(true),cx);
                        app.settings.cuts.gaps.gap=22;
                        app.slices_action(S::Detect,cx);
                    }
                    if name=="free"{
                        app.start_cuts(Rect{x:308,y:175,w:440,h:424});
                        app.start_cuts(Rect{x:922,y:185,w:355,h:385});
                        app.start_cuts(Rect{x:148,y:562,w:230,h:190});
                    }
                    if name=="pair"{
                        let gray=sample.edited(Edit::Duotone(Default::default())).unwrap();
                        app.settings.compare.sharing=true;
                        app.settings.compare.pair.split=true;
                        app.settings.compare.pair.position=41;
                        app.compare_with("海岬 · 双色调.png".into(),move||Ok(gray),cx);
                    }
                    if name=="aligned"{
                        let mut colors=pico::vector::Repaint::new(&sample).unwrap();
                        colors.change([237,87,53],[193,88,52]);
                        let part=colors.render().unwrap().edited(Edit::Crop(Rect{x:54,y:80,w:1290,h:940})).unwrap();
                        app.compare_with("海岬 · 裁剪.png".into(),move||Ok(part),cx);
                    }
                    if name=="diff"{
                        let mut colors=pico::vector::Repaint::new(&sample).unwrap();
                        colors.change([237,87,53],[193,88,52]);
                        colors.change([218,66,46],[232,43,53]);
                        app.compare_with("海岬 · 旧稿.svg".into(),move||colors.render(),cx);
                    }
                    if name=="clone" {
                        let s=&mut app.settings;
                        s.diameter=92;
                        s.softness=24;
                        s.refine.strokes.push(Arc::new(Stroke{shape:Footprint::Brush,limit:None,diameter:s.diameter,softness:s.softness,add:true,points:vec![(902,287)]}));
                        s.paint=Treatment::Sample;
                        s.donor=Some((758,230));
                        app.changed(cx);
                    }
                    if name=="marquee"{
                        let s=&mut app.settings;
                        s.brush=1;
                        s.stroke_tool=StrokeTool::Marquee(true);
                        s.shape_softness=26;
                        s.refine.strokes.push(Arc::new(Stroke{shape:Footprint::Marquee{oval:true},limit:None,diameter:1,softness:s.shape_softness,add:true,points:vec![(755,126),(1263,634)]}));
                        s.spotlight();
                        app.changed(cx);
                    }
                    if name=="localtone" {
                        let s=&mut app.settings;
                        s.diameter=278;
                        s.softness=64;
                        s.refine.strokes.push(Arc::new(Stroke{shape:Footprint::Brush,limit:None,diameter:s.diameter,softness:s.softness,add:true,points:vec![(990,242),(999,477)]}));
                        s.paint=Treatment::Adjust;
                        s.tone.ev=8;
                        s.tone.shadows=20;
                        app.changed(cx);
                    }
                    if name=="polygon"{
                        app.dispatch(Command::StrokeTool(StrokeTool::Polygon),window,cx);
                        app.zoom=1.45;
                        app.pan=point(px(-435.),px(238.));
                        app.settings.polygon.points=vec![(938,531),(958,335),(947,314),(937,314),(936,285),(959,285),(959,265),(951,264),(994,232),(1040,264),(1031,265),(1031,285),(1053,285),(1053,314),(1043,314),(1036,335),(1049,432),(1137,431),(1154,459),(1135,459),(1135,482)];
                    }
                    if name=="lasso"{
                        let s=&mut app.settings;
                        s.stroke_tool=StrokeTool::Lasso;
                        s.brush=1;
                        s.key.target=None;
                        s.key.invert=true;
                        s.refine.seed=Seed::Blank;
                        s.refine.strokes.push(Arc::new(Stroke{shape:Footprint::Lasso,limit:None,diameter:1,softness:0,add:true,points:vec![(126,290),(306,189),(687,150),(988,201),(1217,380),(1185,624),(842,834),(525,887),(261,742),(153,630)]}));
                        app.changed(cx);
                    }
                    if matches!(name,"limited"|"tinted"){
                        let s=&mut app.settings;
                        s.limit_brush=true;
                        s.brush=1;
                        s.diameter=450;
                        s.softness=0;
                        s.brush_tol=16;
                        if name=="tinted"{
                            app.mask=true;
                            s.mask_view=MaskView::Blue;
                        }
                        s.key.target=Some([246,174,60]);
                        s.target=[246,174,60];
                        s.refine.seed=Seed::Blank;
                        s.refine.strokes.push(Arc::new(Stroke{shape:Footprint::Brush,limit:Some(([237,87,53],16)),diameter:s.diameter,softness:0,add:true,points:vec![(525,373)]}));
                        app.changed(cx);
                    }
                    if name == "brush" {
                        app.settings.diameter = 166;
                        app.settings.strength = 36;
                        app.settings.refine.strokes.push(Arc::new(Stroke {shape:Footprint::Brush,limit:None,
                            diameter: 166,
                            softness: 0,
                            add: true,
                            points: vec![(1014, 314), (1014, 538)],
                        }));
                        app.changed(cx);
                    }
                    if name=="stencil" {
                        let markup=br##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300"><rect width="400" height="300" fill="black"/><rect x="42" y="23" width="316" height="254" rx="65" fill="white"/><path d="M142 0v300M258 0v300" stroke="black" stroke-width="8"/></svg>"##;
                        let stencil=files::decode(markup.to_vec(),true).unwrap();
                        app.settings.stencil=Some(pico::alpha::Stencil::new(&stencil,"三联画.svg".into(),app.size()).unwrap());
                        app.changed(cx);
                    }
                    if name=="guide"{
                        app.dispatch(Command::Guide,window,cx);
                        app.entry.load(if english {"background"} else {"抠图"});
                        app.entry.active=true;
                    }
                    if name=="pins"{
                        app.dispatch(Command::Find,window,cx);
                        for title in ["比较体积","轮廓描边","底色抠图"] {
                            app.entry.text=title.into();
                            app.search_key(&Keystroke{key:"p".into(), modifiers:Modifiers{platform:true,..Default::default()},..Default::default()},window,cx);
                        }
                        app.entry.text.clear();
                    }
                    if matches!(name,"search"|"quick"|"direct"){app.dispatch(Command::Find,window,cx);if name=="quick"{app.entry.insert(if english {"cutout"} else {"抠图"});}else if name=="direct"{app.entry.insert("800 × 600");}}
                    #[cfg(target_os="macos")]
                    if matches!(name,"people"|"group"|"parts") {
                        let portrait=files::raster(include_bytes!("../tests/data/portrait.svg"),None).unwrap();
                        let mut group=RgbaImage::from_pixel(1120,780,image::Rgba([200,214,225,255]));
                        for x in [65,615]{image::imageops::replace(&mut group,&portrait,x,240);}
                        let page=Source{pixels:Arc::new(group),svg:None};
                        app.doc=Some(Document::new(None,"人物构图.png".into(),page.clone()));
                        app.set_base_and_original(tasks::texture(&page.pixels),cx);
                        app.dispatch(if name!="people"{Command::Subject}else{Command::FindFaces},window,cx);
                    }
                    if matches!(name,"sharp"|"block") {
                        let page=files::decode(include_bytes!("../assets/beacon.svg").to_vec(),true).unwrap().edited(Edit::Resize((32,32),false)).unwrap();
                        app.doc=Some(Document::new(None,"灯塔 · 32.svg".into(),page.clone()));
                        app.set_base_and_original(tasks::texture(&page.pixels),cx);
                        app.enter_tool(tool);
                        if name=="block"{app.dispatch(Command::VectorView,window,cx)}
                    }
                    if name=="tiny" {
                        app.pixel_grid=true;
                        app.variants_action(ui::variants::Action::Preview(0),cx);
                    }
                    if name=="pieces"{
                        let page=transparent_sheet();
                        app.doc=Some(Document::new(None,"海边 · 图标集.svg".into(),page.clone()));
                        app.set_base_and_original(tasks::texture(&page.pixels),cx);
                        app.switch_tool(tool,cx);
                        let mut sheet=ui::pieces::Sheet::new(pico::alpha::Pieces::scan(page.pixels).unwrap());
                        for ((x,y),shift) in [((780,376),false),((726,404),true),((838,412),true),((780,464),true),((474,180),false),((520,163),true),((490,248),true)]{
                            sheet.pick(sheet.selection.items.hit(x,y).unwrap(),shift);
                            if y==464||y==248{sheet.merge();}
                        }
                        assert_eq!(sheet.selection.items.bounds().len(),6);
                        app.settings.pieces=Some(sheet);
                    }
                    if name == "alpha" {
                        let mut cfg = app.settings.sizing;
                        cfg.size = (600, 600);
                        cfg.circle = true;
                        cfg.mode = SizeMode::Cover;
                        let page = sample.edited(Edit::Fit(cfg)).unwrap();
                        app.doc = Some(Document::new(None, "海岬头像.png".into(), page.clone()));
                        app.set_base_and_original(tasks::texture(&page.pixels), cx);
                        app.settings.alpha.amount = 35;
                        app.set_color([255; 3], cx);
                    }
                    if name=="backplate" {
                        app.dispatch(Command::VectorBackground,window,cx);
                    }
                    if name=="replacebg"{
                        let portrait=files::raster(include_bytes!("../tests/data/portrait.svg"),None).unwrap();
                        let image=portrait;
                        let page=Source{pixels:Arc::new(image),svg:None};
                        app.doc=Some(Document::new(None,"海边.png".into(),page.clone()));
                        app.set_base_and_original(tasks::texture(&page.pixels),cx);
                        let seascape=files::decode(CAPE.to_vec(),true).unwrap();
                        let mut photo=Photo::new(Arc::new(image::imageops::crop_imm(&*seascape.pixels,92,92,1256,896).to_image()));
                        photo.blur=8;
                        photo.x=26;
                        app.settings.photo=Some(photo);
                        app.settings.refine.seed=Seed::Color;
                        app.settings.key=pico::mask::background(&page.pixels).unwrap();
                        app.settings.sample=[200,214,225];
                        app.settings.key.decontaminate=true;
                        app.settings.brush=2;
                        app.changed(cx);
                    }
                    if name=="fringe"{
                        let pixels=RgbaImage::from_fn(194,166,|x,y|{
                            let x=x as f32-97.;
                            let y=y as f32-83.;
                            let (d,a)=((x*x+y*y).sqrt(),y.atan2(x));
                            let distance=d-56.-9.*(a*9.).cos();
                            let t=((distance-1.)/3.+0.5).clamp(0.,1.);
                            let base=if d<29.{[255.,211.,128.]}else{[230.,75.,43.]};
                            let [r,g,b]=base.map(|c|(c*(1.-t)+255.*t).round() as u8);
                            image::Rgba([r,g,b,255])
                        });
                        let tex=tasks::texture(&pixels);
                        app.doc=Some(Document::new(None,"徽章.png".into(),Source{pixels:Arc::new(pixels),svg:None}));
                        app.set_base_and_original(tex,cx);
                        app.settings.expanded.insert(Section::Edges);
                        app.settings.key.mode=Match::White(255);
                        app.settings.key.target=None;
                        app.settings.key.decontaminate=true;
                        app.settings.key.fringe=3;
                        app.backdrop=Some(0x222a3a);
                        app.changed(cx);
                    }
                    if name=="stops"{
                        let source=files::decode(include_bytes!("../tests/data/tide.svg").to_vec(),true).unwrap();
                        app.doc=Some(Document::new(None,"暮潮.svg".into(),source.clone()));
                        app.set_base_and_original(tasks::texture(&source.pixels),cx);
                        app.settings.vector=Some(pico::vector::Repaint::new(&source).unwrap());
                        app.dispatch(Command::ColorStop(0,1),window,cx);
                        app.set_color([190,127,154],cx);
                        app.set_number(Param::PaintOffset,550,cx);
                    }
                    if name=="singlepaint" {
                        let colors=pico::vector::Repaint::new(&sample).unwrap();
                        let (i,slot)=colors.pick((0.61,0.5625)).unwrap();
                        app.settings.vector=Some(colors);
                        app.select_slot(i,Some(slot));
                        app.set_color([232,129,47],cx);
                    }
                    if name == "ramp" {
                        let page=ramp_example();
                        app.doc=Some(Document::new(None,"海岬 · 图标.png".into(),page.clone()));
                        app.set_base_and_original(tasks::texture(&page.pixels),cx);
                        app.dispatch(Command::AutoBackground,window,cx);
                    }
                    if name == "unmatte" {
                        app.switch_tool(Tool::Extract, cx);
                        app.dispatch(Command::ArtMatte(true),window,cx);
                        app.set_color([255;3],cx);
                    }
                    if name == "extract" {
                        let page =
                            files::decode(include_bytes!("../assets/reading.svg").to_vec(), true)
                                .unwrap();
                        app.doc = Some(Document::new(None, "文稿.svg".into(), page.clone()));
                        app.set_base_and_original(tasks::texture(&page.pixels), cx);
                        app.switch_tool(Tool::Extract, cx);
                        app.set_color([39, 60, 92], cx);
                    }
                    if name=="decoded"{
                        let value="https://example.org/pico";
                        let code=pico::qr::Matrix::encode(value,false).unwrap();
                        let src=code.render(12,[26,49,80]).unwrap();
                        app.doc=Some(Document::new(None,"示例码.png".into(),src.clone()));
                        app.set_base_and_original(tasks::texture(&src.pixels),cx);
                        app.enter_tool(Tool::Read);
                        app.settings.reading.codes=true;
                        let side=12*(code.side()-8);
                        app.settings.reading.lines=Arc::new(vec![pico::ocr::Line{area:Rect{x:48,y:48,w:side,h:side},text:value.into()}]);
                    }
                    if matches!(name,"lineedit"|"reading"|"private"|"spotlight"|"table"|"tableedit") {
                        let page =
                            files::decode(if name.starts_with("table"){include_bytes!("../tests/data/inventory.svg").to_vec()}else if !matches!(name,"reading"|"lineedit"){include_bytes!("../tests/data/receipt.svg").to_vec()}else{include_bytes!("../assets/reading.svg").to_vec()}, true)
                                .unwrap();
                        app.set_base_and_original(tasks::texture(&page.pixels), cx);
                        app.doc = Some(Document::new(None, "文字识别.svg".into(), page));
                        app.settings.rect = Rect::full(app.size());
                        if name.starts_with("table") {
                            app.reading_action(ui::read::ReadCommand::Language(pico::ocr::Language::Chinese),cx);
                            app.reading_action(ui::read::ReadCommand::Correction,cx);
                        }
                        app.reading_action(ui::read::ReadCommand::Recognize, cx);
                    }
                    if name == "remap" {
                        for (from,to) in [([245,232,207],[229,215,230]),([40,56,88],[60,38,74]),([237,87,53],[247,164,49])] {
                            app.select_mapping(from,cx);
                            app.set_color(to,cx);
                        }
                    }
                    if name == "dominant" {
                        if let Some(i) =
                            app.dominant().iter().position(|p| p.color == [237, 87, 53])
                        {
                            app.dispatch(Command::Dominant(i, false), window, cx);
                        }
                        app.settings.key.falloff = 24;
                        app.set_color([239, 172, 62], cx);
                    }
                    if matches!(name,"swatches"|"faded") {
                        let colors = pico::vector::Repaint::new(&sample).unwrap();
                        let sun = colors.nearest([237, 87, 53]);
                        app.settings.vector = Some(colors);
                        app.select_paint(sun);
                        app.set_color([236, 174, 65], cx);
                        if name=="faded" {
                            let paper=app.settings.vector.as_ref().unwrap().nearest([255;3]);
                            app.select_paint(paper);
                            app.set_number(Param::PaintOpacity,0,cx);
                        }
                    }
                    if name=="vectorbatch"{
                        let mut paints=pico::vector::Repaint::new(&sample).unwrap();
                        paints.change([237,87,53],[244,171,63]);
                        paints.assign([40,56,88],None,[65,38,82],85);
                        app.pending=Some(Edit::Repaint(paints));
                        app.batch_command(ui::batch::BatchCommand::Vector,cx);
                        app.add_batch(["assets/cape.svg","assets/beacon.svg"].map(PathBuf::from).to_vec(),cx);
                    }
                    if name == "vector" {
                        app.export.format = Format::Svg;
                        app.preview_file(cx);
                    }
                    if name=="pixelcrop" {
                        app.dispatch(Command::CropPixels(512,512),window,cx);
                        app.settings.rect=Rect{x:792,y:118,w:588,h:588};
                        app.changed(cx);
                    }
                    if name == "crop" {
                        app.dispatch(Command::Ratio(4, 5), window, cx);
                        app.dispatch(Command::CustomRatio, window, cx);
                    }
                    if name == "trim" {
                        app.dispatch(Command::AutoTrim(true), window, cx);
                    }
                    if name=="protected" {
                        let s=&mut app.settings;
                        s.sample=[98,138,185];
                        s.tol=22;
                        s.target=[115,97,189];
                        s.key.mode=Match::Sample(s.sample,s.tol);
                        s.key.target=Some(s.target);
                        s.key.falloff=5;
                        app.protect_color([99,125,168],cx);
                        app.protect_color([125,132,161],cx);
                    }
                    if matches!(name,"huekey"|"tolerance"){
                        let s=&mut app.settings;
                        s.expanded.insert(Section::Selection);
                        s.key.metric=pico::mask::Metric::Hue;
                        s.key.preserve_tones=true;
                        s.tol=12;
                        s.sample=[237,87,53];
                        s.target=[98,89,197];
                        s.key.mode=Match::Sample(s.sample,s.tol);
                        s.key.target=Some(s.target);
                        s.key.falloff=6;
                        app.changed(cx);
                    }
                    if name=="padding" {
                        app.settings.sizing=Sizing{mode:SizeMode::Contain,padding:pico::sizing::Padding::SOFT,..Sizing::new((1080,1920))};
                        app.changed(cx);
                    }
                    if name == "print" || name == "copies" {
                        app.dispatch(Command::Print(true), window, cx);
                        app.dispatch(Command::SheetSize(250, 350), window, cx);
                        if name == "copies" {
                            app.dispatch(
                                Command::Stock(Some(pico::sizing::sheet::Stock::SixInch)),
                                window,
                                cx,
                            );
                        }
                    }
                    if name=="strip"{
                        let root=temp.as_ref().unwrap().path();
                        let title="03 海岬.svg";
                        std::fs::write(root.join(title),CAPE).unwrap();
                        for (n,file) in [(1,"assets/beacon.svg"),(2,"tests/data/portrait.svg"),(4,"macos/icon.svg"),(5,"assets/cape.svg"),(6,"assets/beacon.svg"),(7,"tests/data/portrait.svg"),(8,"macos/icon.svg"),(9,"assets/cape.svg"),(10,"assets/beacon.svg")]{
                            std::fs::copy(file,root.join(format!("{n:02}.svg"))).unwrap();
                        }
                        app.install_file(Some(root.join(title)),title.into(),sample.clone(),tex.clone(),cx);
                    }
                    if name=="folder"{
                        let root=temp.as_ref().unwrap().path();
                        let title="海岬之旅 · 2026 年冬季 · 观景台与灯塔 第 012 张（处理前备份）.svg";
                        for file in ["01.svg",title,"落日.svg"]{std::fs::write(root.join(file),CAPE).unwrap();}
                        app.install_file(Some(root.join(title)),title.into(),sample.clone(),tex.clone(),cx);
                        app.dispatch(Command::RefreshFolder,window,cx);
                    }
                    if name == "info" {
                        let path = temp.as_ref().unwrap().path().join("海岬.jpg");
                        let data = Export {
                            format: Format::Jpeg,
                            dpi: Some(300),
                            ..Default::default()
                        }
                        .encode(&sample.pixels)
                        .unwrap();
                        std::fs::write(&path, data).unwrap();
                        let img = files::open(&path).unwrap();
                        app.set_base_and_original(tasks::texture(&img.pixels), cx);
                        app.doc = Some(Document::new(Some(path), "海岬.jpg".into(), img));
                        app.dispatch(Command::Info, window, cx);
                    }
                    if name == "density" {
                        app.dispatch(Command::Density(Some(300)), window, cx);
                    }
                    if name=="clipframe"{
                        app.set_number(Param::Pad,60,cx);
                        app.set_number(Param::Round,280,cx);
                        app.dispatch(Command::VectorCrop,window,cx);
                    }
                    if name=="clipavatar"{
                        app.dispatch(Command::Preset(512,512,true),window,cx);
                        app.dispatch(Command::VectorCrop,window,cx);
                    }
                    if name == "avatar" {
                        app.dispatch(Command::Preset(512, 512, true), window, cx);
                    }
                    if name=="captionarea" {app.dispatch(Command::CaptionSpace,window,cx);}
                    if name == "shadow" {
                        app.dispatch(Command::Screenshot, window, cx);
                    }
                    if matches!(name,"redact"|"coverbatch"){
                        app.settings.paint = Treatment::Cover;
                        app.settings.new_region(Rect {
                            x: 901,
                            y: 130,
                            w: 220,
                            h: 138,
                        });
                        app.settings.new_region(Rect {
                            x: 392,
                            y: 612,
                            w: 440,
                            h: 95,
                        });
                        app.changed(cx);
                        if name=="coverbatch"{
                            app.batch_command(ui::batch::BatchCommand::FixedCover,cx);
                            app.add_batch(["assets/cape.svg","assets/beacon.svg"].map(PathBuf::from).to_vec(),cx);
                        }
                    }
                    if name=="callout"{
                        let s=&mut app.settings;
                        s.vector_marks=true;
                        s.mark.shape=Shape::Text;
                        s.mark.caption_style(3,app.doc.as_ref().unwrap().current.image.pixels.dimensions());
                        s.mark.color=[31,44,64];
                        s.mark.label="岬角灯塔".into();
                        s.mark.size=42;
                        s.mark.points=vec![(1115,150),(995,278)];
                        app.entry.load(&s.mark.label);
                        app.entry.multiline=true;
                        app.changed(cx);
                    }
                    if name=="caption"{
                        let s=&mut app.settings;
                        s.mark.points=vec![(161,808)];
                        s.mark.shape=Shape::Text;
                        s.mark.color=[27,44,69];
                        s.mark.label="日落之前\nCape No. 02".into();
                        s.mark.size=53;
                        s.mark.boxed=true;
                        s.mark.align=pico::markup::Align::Center;
                        assert!(s.mark.place_caption((1440,1080),true));
                        app.entry.load(&s.mark.label);
                        app.entry.multiline=true;
                        app.entry.active=true;
                        app.changed(cx);
                    }
                    if name=="lens"{
                        app.settings.vector_marks=true;
                        let m=&mut app.settings.mark;
                        m.points=vec![(994,284),(530,700)];
                        m.shape=Shape::Lens;
                        m.color=[29,44,69];
                        m.width=10;
                        m.lens.diameter=416;
                        m.lens.factor=3;
                        app.changed(cx);
                    }
                    if name=="handles"{
                        let s=&mut app.settings;
                        s.mark.points=vec![(550,550),(1020,290)];
                        s.mark.width=15;
                        s.vector_marks=true;
                        s.moving_mark=true;
                        app.changed(cx)
                    }
                    if name=="arrows"{
                        use pico::markup::{Pattern,Ends};
                        let s=&mut app.settings;
                        s.mark.shape=Shape::Box;
                        s.mark.width=9;
                        s.mark.color=[33,42,63];
                        s.mark.pattern=Pattern::Dot;
                        s.mark.points=vec![(315,145),(750,572)];
                        s.ink.finish(&mut s.mark);
                        s.mark.width=11;
                        s.mark.shape=Shape::Arrow;
                        s.mark.ends=Ends::Both; s.mark.measure=Some((1440,1080));
                        s.mark.pattern=Pattern::Dash;
                        s.mark.color=[255;3];
                        s.mark.points=vec![(137,842),(828,842)];
                        app.changed(cx);
                    }
                    if matches!(name,"mark"|"revise"|"fontlist") {
                        let s = &mut app.settings;
                        s.mark.points = vec![(709, 386), (1040, 273)];
                        s.mark.width = 14;
                        s.ink.finish(&mut s.mark);
                        s.mark.points = vec![(687, 384)];
                        s.mark.shape = Shape::Number;
                        s.mark.size = 80;
                        s.ink.finish(&mut s.mark);
                        s.mark.points = vec![(90, 902)];
                        s.mark.shape = Shape::Text;
                        s.mark.color = [255, 255, 255];
                        s.mark.label = "海岬  /  01".into();
                        app.entry.load(&s.mark.label);
                        s.moving_mark = true;
                        app.changed(cx);
                        if name=="revise"{app.apply(None,cx);}
                    }
                    if name=="贴码" {
                        let value="https://example.org/pico";
                        let code=pico::qr::Matrix::encode(value,false).unwrap();
                        let mut config=pico::stamp::Stamp::qr(app.size(),&code,[26,49,80],9).unwrap();
                        config.anchor=(930_000,890_000);
                        app.settings.stamp=config;
                        app.changed(cx);
                    }
                    if name=="qrform"{
                        app.dispatch(Command::MakeQr,window,cx);
                        app.entry.insert("第一行\n第二行\n第三行\n第四行");
                        app.refresh_qr(cx);
                    }
                    if matches!(name,"wand"|"lift"|"fill"){
                        let src=app.doc.as_ref().unwrap().current.image.pixels.clone();
                        app.dispatch(Command::StrokeTool(StrokeTool::Wand),window,cx);
                        let s=&mut app.settings;
                        s.refine.strokes.push(Arc::new(Stroke::wand(&src,(523,372),28,true).unwrap()));
                        s.key.target=Some([255,182,61]);s.target=[255,182,61];
                        if name=="fill"{
                            s.blend_bg=true;
                            s.gradient.start=[255,219,120];
                            s.gradient.end=[216,53,33];
                        }
                        app.changed(cx);
                    }
                    if name=="ink" {
                        let written=files::decode(include_bytes!("../tests/data/ink.svg").to_vec(),true).unwrap();
                        let mut stamp=pico::stamp::Stamp::from_source(app.size(),written);
                        stamp.width_px=Some(282);
                        stamp.anchor=(111_000,127_000);
                        app.settings.stamp=stamp;
                        app.dispatch(Command::PrepareOverlay(pico::stamp::Cutout::Ink,true),window,cx);
                    }
                    if name=="project"{
                        let card=files::raster(include_bytes!("../tests/data/postcard.svg"),None).unwrap();
                        let page=Source{pixels:Arc::new(card),svg:None};
                        app.doc=Some(Document::new(None,"明信片.png".into(),page.clone()));
                        app.set_base_and_original(tasks::texture(&page.pixels),cx);
                        let artwork=files::decode(include_bytes!("../assets/cape.svg").to_vec(),true).unwrap();
                        let mut stamp=pico::stamp::Stamp::from_source(app.size(),artwork);
                        stamp.quad=Some([(229,233),(1072,100),(1303,692),(366,953)]);
                        stamp.opacity=97;
                        app.settings.stamp=stamp;
                        app.changed(cx);
                    }
                    if name == "overlay" {
                        let icon =
                            files::raster(include_bytes!("../macos/icon.svg"), Some((260, 260)))
                                .unwrap();
                        let mut config = pico::stamp::Stamp::overlay(app.size(), Arc::new(icon));
                        config.anchor = (860_000, 790_000);
                        config.angle = -12;
                        app.settings.stamp = config;
                        app.changed(cx);
                    }
                    if name == "stamp" {
                        app.entry.text = "Pico 样张".into();
                        app.settings.stamp.tile = true;
                        app.settings.stamp.angle = -30;
                        app.settings.stamp.opacity = 25;
                        app.changed(cx);
                    }
                    if matches!(name, "steps" | "proof") {
                        let d = app.doc.as_mut().unwrap();
                        for op in [Edit::Transform(Transform::FlipH), Edit::Sharpen(35)] {
                            d.apply_edit(d.current.image.edited(op.clone()).unwrap(), &op);
                        }
                        app.pending = Some(Edit::Duotone(Default::default()));
                    }
                    if name=="cleanup" {
                        let mut inputs=vec![];
                        for (n,format) in [("海岬",Format::Jpeg),("落日",Format::Png),("灯塔",Format::WebP)] {
                            let path=dir.path().join(format!("{n}.{}",format.ext()));
                            let img=files::raster(CAPE,Some((800,600))).unwrap();
                            let bytes=Export{format,..Default::default()}.encode(&img).unwrap();
                            std::fs::write(&path,bytes).unwrap();
                            inputs.push(path);
                        }
                        app.add_batch(inputs,cx);
                        app.batch_command(ui::batch::BatchCommand::Clean(true),cx);
                    }
                    if name=="orient"{
                        use ui::batch::BatchCommand as B;
                        use pico::scan::{Direction,Turn,Aspect};
                        app.add_batch(["assets/cape.svg","tests/data/portrait.svg","macos/icon.svg"].map(PathBuf::from).to_vec(),cx);
                        app.batch_command(B::Direction,cx);
                        app.batch_command(B::Orient(Direction{scope:Aspect::Landscape,turn:Turn::Right,..Default::default()}),cx);
                    }
                    if matches!(name,"batchdoc"|"bookdoc") {
                        use ui::batch::BatchCommand as B;
                        app.add_batch(vec![PathBuf::from("tests/data/receipt.svg"),PathBuf::from("assets/reading.svg")],cx);
                        if name=="bookdoc"{app.batch_command(B::Mode(ui::batch::Mode::Book),cx);}
                        app.batch_command(B::Document,cx);
                        app.batch_command(B::LevelText,cx);
                        app.batch_command(B::Paper(Paper::Mono),cx);
                    }
                    if name=="similar"{
                        let dir=PathBuf::from("target/fixtures/缩略版");
                        std::fs::create_dir_all(&dir).unwrap();
                        let mut inputs=vec![];
                        for (src,title,w,h) in [("cape","海岬",720,540),("beacon","灯塔",400,380)]{
                            let original=dir.join(format!("{title}.svg"));
                            std::fs::copy(format!("assets/{src}.svg"),&original).unwrap();
                            let out=dir.join(format!("{title} - 分享.png"));
                            let source=files::open(&original).unwrap();
                            pico::edit::resize(&source.pixels,(w,h),false).unwrap().save(&out).unwrap();
                            inputs.push(original);
                            inputs.push(out);
                        }
                        app.add_batch(inputs,cx);
                    }
                    if name=="duplicates"{
                        let dir=PathBuf::from("target/fixtures/样稿");
                        std::fs::create_dir_all(&dir).unwrap();
                        let mut inputs=vec![];
                        for (src,name) in [("cape","海岬"),("beacon","导航图标"),("cape","海岬 2"),("beacon","导航图标（副本）"),("cape","封面")]{
                            let out=dir.join(format!("{name}.svg"));
                            std::fs::copy(format!("assets/{src}.svg"),&out).unwrap();
                            inputs.push(out);
                        }
                        app.add_batch(inputs,cx);
                    }
                    if name=="batchcrop"{
                        app.settings.rect=Rect{x:90,y:90,w:1260,h:900};
                        app.changed(cx);
                    }
                    if matches!(name, "watermark" | "recipe" | "album" | "batchcrop" | "fixed" | "width" | "batch" | "batchcompact" | "steps" | "proof" | "rename") {
                        app.add_batch(
                            vec![
                                PathBuf::from("assets/cape.svg"),
                                PathBuf::from("macos/icon.svg"),
                            ],
                            cx,
                        );
                    }
                    if name=="fixed"{
                        use ui::batch::BatchCommand as B;
                        app.batch_command(B::Fit(Some(Sizing{mode:SizeMode::Contain,..Sizing::new((1080,1080))})),cx);
                        app.batch_command(B::Matte(Some([241,242,245])),cx);
                    }
                    if name=="width"{
                        use ui::batch::BatchCommand as B;
                        app.batch_command(B::Axis(pico::batch::Axis::Width),cx);
                        app.batch_command(B::Side(Some(960)),cx);
                        app.batch_command(B::Enlarge,cx);
                    }
                    if name=="margins"{
                        use ui::batch::{BatchCommand as B, Number};
                        app.batch_command(B::Trim(Some(true)),cx);
                        app.batch.as_mut().unwrap().set_number(Number::TrimMargin,16);
                        app.add_batch(["assets/cape.svg","assets/reading.svg","tests/data/receipt.svg"].map(PathBuf::from).to_vec(),cx);
                    }
                    if name=="batchcrop"{app.batch_command(ui::batch::BatchCommand::Crop(Some(pico::batch::Placement::Insets)),cx);}
                    if name == "history" {
                        let mut d = Document::new(None, (if english {"Cape · Sample.svg"} else {"海岬 · 示例.svg"}).into(), sample.clone());
                        for op in [
                            Edit::Crop(Rect {
                                x: 90,
                                y: 90,
                                w: 1260,
                                h: 900,
                            }),
                            Edit::Resize((630, 450), false),
                            Edit::Transform(Transform::FlipH),
                            Edit::Sharpen(36),
                        ] {
                            let image = d.current.image.edited(op.clone()).unwrap();
                            d.apply_edit(image,&op);
                            if d.past.len() == 2 {
                                d.saved()
                            }
                        }
                        d.undo();
                        let current = tasks::texture(&d.current.image.pixels);
                        app.doc = Some(d);
                        app.set_base(current, cx);
                        app.dispatch(Command::CopyAdjustment(Some(4)),window,cx);
                    }
                    if name=="searchable"{
                        let src=files::open(std::path::Path::new("tests/data/receipt.svg")).unwrap();
                        app.doc=Some(Document::new(None,"订单截图.png".into(),src.clone()));
                        app.set_base_and_original(tasks::texture(&src.pixels),cx);
                        app.enter_tool(Tool::Export);
                        app.export.format=Format::Pdf;
                        app.export.pdf.paper=pico::pdf::Paper::Auto;
                        app.export.pdf.margin_mm=10;
                        app.export.pdf.quality=None;
                        app.export.pdf.searchable=Some(pico::ocr::Language::Chinese);
                        app.preview_file(cx);
                    }
                    if name == "pdf" {
                        app.export.format = Format::Pdf;
                        app.export.pdf.paper = pico::pdf::Paper::Auto;
                        app.export.pdf.margin_mm = 10;
                        app.preview_file(cx);
                    }
                    if name == "album" {
                        app.batch_command(ui::batch::BatchCommand::Mode(ui::batch::Mode::Book), cx);
                        app.batch_command(
                            ui::batch::BatchCommand::Book(pico::pdf::Book {
                                paper: pico::pdf::Paper::Auto,
                                margin_mm: 10,
                                ..Default::default()
                            }),
                            cx,
                        );
                    }
                    if name=="svgz" { app.export.format=Format::Svgz; app.preview_file(cx); }
                    if matches!(name,"layered"|"coverage"){
                        let pixels=files::raster(br##"<svg xmlns="http://www.w3.org/2000/svg" width="520" height="400">
                          <circle cx="204" cy="222" r="124" fill="#28416e" opacity=".88"/>
                          <circle cx="318" cy="226" r="124" fill="#ed5735" opacity=".62"/>
                          <circle cx="260" cy="144" r="124" fill="#f9c86d" opacity=".46"/>
                        </svg>"##,None).unwrap();
                        let shape=Source{pixels:Arc::new(pixels),svg:None};
                        app.doc=Some(Document::new(None,"三色叠印.png".into(),shape.clone()));
                        app.set_base_and_original(tasks::texture(&shape.pixels),cx);
                        app.enter_tool(tool);
                        app.export.format=Format::Svgz;
                        if name=="coverage" {
                            app.export.trace.mode=TraceMode::Mono;
                            app.export.trace.source=MonoSource::Coverage;
                            app.export.trace.ink=[40,56,88];
                        }else{
                            app.export.trace.layered=true;
                        }
                        app.preview_file(cx);
                    }
                    if name=="traced"{
                        let pixels=files::raster(include_bytes!("../assets/beacon.svg"),Some((360,360))).unwrap();
                        let shape=Source{pixels:Arc::new(pixels),svg:None};
                        app.doc=Some(Document::new(None,"灯塔图标.png".into(),shape.clone()));
                        app.set_base_and_original(tasks::texture(&shape.pixels),cx);
                        app.enter_tool(tool);
                        app.export.format=Format::Svg;
                        app.export.trace.contour=files::Contour::Compact;
                        app.dispatch(Command::LiveExport,window,cx);
                    }
                    if name=="current"{
                        let shape=files::decode(include_bytes!("../tests/data/white-icon.svg").to_vec(),true).unwrap();
                        app.doc=Some(Document::new(None,"帆船.svg".into(),shape.clone()));
                        app.set_base_and_original(tasks::texture(&shape.pixels),cx);
                        app.enter_tool(tool);
                        app.export.format=Format::Svg;
                        app.dispatch(Command::CurrentColor,window,cx);
                        app.preview_file(cx);
                    }
                    if name=="silhouette"{
                        let pixels=files::raster(include_bytes!("../tests/data/white-icon.svg"),Some((320,320))).unwrap();
                        let shape=Source{pixels:Arc::new(pixels),svg:None};
                        app.doc=Some(Document::new(None,"帆船.png".into(),shape.clone()));
                        app.set_base_and_original(tasks::texture(&shape.pixels),cx);
                        app.enter_tool(tool);
                        app.export.format=Format::Svg;
                        app.export.trace.mode=TraceMode::Mono;
                        app.export.trace.source=MonoSource::Alpha;
                        app.export.trace.ink=[29,47,83];
                        app.preview_file(cx);
                    }
                    if name=="detail"{
                        app.settings.proof.center=(0.69,0.265);
                        app.settings.proof.scale=2;
                        app.export.format=Format::Jpeg;
                        app.export.quality=12;
                        app.preview_file(cx);
                    }
                    if name=="icns"{
                        let icon=files::decode(include_bytes!("../assets/beacon.svg").to_vec(),true).unwrap();
                        app.doc=Some(Document::new(None,"海岬图标.svg".into(),icon.clone()));
                        app.set_base_and_original(tasks::texture(&icon.pixels),cx);
                        app.export.format=Format::Icns;
                        app.preview_file(cx);
                    }
                    if name=="pnglimit"{
                        app.export.png=pico::indexed::PngMode::Indexed;
                        app.export.png_limit_kib=Some(24);
                        app.preview_file(cx);
                    }
                    if matches!(name,"sizes"|"loss"){
                        if name=="loss"{app.export.quality=55;}
                        app.dispatch(Command::CompareSizes,window,cx);
                    }
                    if name=="live"{
                        app.export.format=Format::Jpeg;
                        app.export.limit_kib=Some(70);
                        app.dispatch(Command::LiveExport,window,cx);
                    }
                    if name == "jpeg" {
                        app.export.format = Format::Jpeg;
                        app.export.limit_kib = Some(35);
                        app.export.allow_shrink = true;
                        app.preview_file(cx);
                    }
                    if name=="turn" {
                        app.dispatch(Command::Rotate,window,cx);
                        app.dispatch(Command::Turn(-137),window,cx);
                    }else if tool == Tool::Correct {
                        app.settings.correct.perspective = true;
                    }
                    if name=="poster" {
                        app.settings.poster.dither=60;
                        app.settings.poster.grain=3;
                        app.dispatch(Command::Effect(Effect::Poster),window,cx);
                    }
                    if name=="grade" {
                        app.dispatch(Command::Effect(Effect::Grade), window,cx);
                        app.load_grade(||files::decode(include_bytes!("../tests/data/tide.svg").to_vec(),true),cx);
                    }
                    if name == "duo" {
                        app.dispatch(Command::Effect(Effect::Duotone), window, cx);
                    }
                    if name=="solo"{
                        app.settings.tone_tab=ToneTab::Mixer;
                        app.dispatch(Command::Solo,window,cx);
                    }else if name=="mixer"{
                        app.settings.tone_tab=ToneTab::Mixer;
                        app.settings.band=5;
                        app.settings.tone.mixer.bands[5]=pico::tone::Shift{hue:20,saturation:35,light:12};
                        app.settings.tone.mixer.bands[0].saturation=12;
                        app.changed(cx);
                    }else if name == "balance" {
                        app.settings.tone_tab = ToneTab::Color;
                        app.settings.tone.balance = Some([232, 221, 189]);
                        app.changed(cx);
                    }else if name=="curve"{
                        app.settings.tone_tab=ToneTab::Curve;
                        app.settings.curve_point=1;
                        app.settings.tone.curves.0[0]=pico::tone::Curve::CONTRAST;
                        app.changed(cx);
                    }else if name=="levels"{
                        app.settings.level_controls=true;
                        app.settings.tone.set_points(27,232);
                        app.changed(cx);
                    } else if tool == Tool::Tone {
                        app.settings.tone.warmth = 10;
                        app.settings.tone.shadows = 15;
                        app.changed(cx);
                    }
                }
                app
            })
        })?;
        cx.simulate_window_scale_factor_change(*handle, 1.);
        cx.run_until_parked();
        cx.advance_clock(Duration::from_millis(150));
        cx.run_until_parked();
        if name == "strip" {
            handle.update(&mut cx, |app, w, cx| {
                app.dispatch(Command::Viewer, w, cx);
                app.dispatch(Command::Filmstrip, w, cx);
            })?;
            for _ in 0..12 {
                cx.run_until_parked();
                cx.update_window(*handle, |_, w, cx| w.draw(cx).clear(cx))?;
            }
        }
        if name == "viewer" {
            handle.update(&mut cx, |app, w, cx| app.dispatch(Command::Viewer, w, cx))?;
            cx.run_until_parked();
        }
        if name == "aligned" {
            handle.update(&mut cx, |app, _, cx| {
                app.compare_action(ui::compare::Action::AutoAlign, cx)
            })?;
            cx.run_until_parked();
            cx.advance_clock(Duration::from_millis(150));
            cx.run_until_parked();
        }
        if matches!(name, "ramp" | "fringe" | "replacebg") {
            handle.update(&mut cx, |app, window, cx| {
                app.dispatch(Command::Split, window, cx)
            })?;
            cx.run_until_parked();
        }
        if name == "loss" {
            handle.update(&mut cx, |app, window, cx| {
                app.dispatch(Command::UseEncoding(3), window, cx)
            })?;
            cx.run_until_parked();
            handle.update(&mut cx, |app, window, cx| {
                app.dispatch(Command::CheckLoss(false), window, cx)
            })?;
            cx.run_until_parked();
        }
        if name == "sizes" {
            handle.update(&mut cx, |app, window, cx| {
                app.dispatch(Command::UseEncoding(2), window, cx)
            })?;
            cx.run_until_parked();
        }
        if matches!(name, "live" | "traced") {
            cx.advance_clock(Duration::from_millis(240));
            cx.run_until_parked();
        }
        #[cfg(target_os = "macos")]
        if name == "pdfcrop" {
            use crate::ui::pages::{Action as D, CropCmd as C};
            handle.update(&mut cx, |app, window, cx| {
                app.pages_action(Command::Pages(D::Crop(C::Center(16, 9))), window, cx);
            })?;
            cx.run_until_parked();
        }
        #[cfg(target_os = "macos")]
        if matches!(
            name,
            "clip" | "framekey" | "framesteps" | "clipcrop" | "sheet"
        ) {
            use crate::ui::pages::{Action as D, FieldName, Setting};
            handle.update(&mut cx, |app, window, cx| {
                app.pages_action(
                    Command::Pages(D::Mode(crate::ui::pages::Mode::Motion)),
                    window,
                    cx,
                );
                if name == "sheet" {
                    app.pages_action(
                        Command::Pages(D::Mode(crate::ui::pages::Mode::Sheet)),
                        window,
                        cx,
                    );
                    app.page_number(FieldName::Columns, 3, cx);
                    app.page_number(FieldName::Gap, 8, cx);
                    app.page_number(FieldName::Edge, 160, cx);
                    return;
                }
                if name == "clipcrop" {
                    app.pages_action(
                        Command::Pages(D::Crop(ui::pages::CropCmd::Center(1, 1))),
                        window,
                        cx,
                    );
                }
                if matches!(name, "framekey" | "framesteps") {
                    app.pages_action(
                        Command::Pages(D::Set(Setting::Format(pico::animation::Format::WebP))),
                        window,
                        cx,
                    );
                    app.pages_action(Command::Pages(D::Cutout), window, cx);
                    return;
                }
                app.pages_action(Command::Pages(D::Set(Setting::Speed(150))), window, cx);
                app.page_number(FieldName::Stride, 2, cx);
            })?;
            cx.run_until_parked();
        }
        #[cfg(target_os = "macos")]
        if name == "framesteps" {
            handle.update(&mut cx, |app, window, cx| {
                let op = Edit::Outline(pico::outline::Outline {
                    width: 8,
                    color: [255; 3],
                    ..Default::default()
                });
                cx.set_global(crate::actions::Copied(
                    pico::batch::Adjustment::capture(&op, (400, 320)).unwrap(),
                ));
                app.pages_action(Command::PasteAdjustment, window, cx);
            })?;
            cx.run_until_parked();
        }
        #[cfg(target_os = "macos")]
        if name == "group" {
            cx.update_window(*handle, |_, window, cx| window.draw(cx).clear(cx))?;
            let layout = handle.update(&mut cx, |app, _, _| app.layout.get())?;
            for (x, platform, shift) in [
                (835., true, false),
                (285., true, true),
                (835., true, false),
                (285., false, false),
            ] {
                let position =
                    layout.image.origin + point(px(x * layout.scale), px(500. * layout.scale));
                let modifiers = Modifiers {
                    platform,
                    shift,
                    ..Default::default()
                };
                cx.update_window(*handle, |_, window, cx| {
                    click(window, cx, position, modifiers)
                })?;
                cx.run_until_parked();
                cx.advance_clock(Duration::from_millis(100));
                cx.run_until_parked();
                handle.update(&mut cx, |app, _, _| {
                    if let Some((_, selected)) = &app.settings.subjects {
                        assert_eq!(*selected, if shift { 3 } else { 2 });
                        let p = &app.preview.as_ref().unwrap().image.pixels;
                        assert_eq!(p[(285, 500)][3] > 128, shift || !platform);
                        assert!(p[(835, 500)][3] > 128);
                    }
                })?;
            }
            handle.update(&mut cx, |app, window, cx| {
                app.dispatch(Command::Undo, window, cx)
            })?;
            cx.advance_clock(Duration::from_millis(100));
            cx.run_until_parked();
        }
        if name == "cleared" {
            handle.update(&mut cx, |app, window, cx| {
                app.dispatch(Command::Tool(Tool::Export), window, cx);
            })?;
            cx.advance_clock(Duration::from_millis(150));
            cx.run_until_parked();
            handle.update(&mut cx, |app, window, cx| {
                assert!(app.base.as_ref().unwrap().histogram.hidden_rgb() > 0);
                app.dispatch(Command::ClearHidden, window, cx);
                app.dispatch(Command::PreviewFile, window, cx);
            })?;
            cx.advance_clock(Duration::from_millis(150));
            cx.run_until_parked();
        }
        if name == "backing" {
            handle.update(&mut cx, |app, window, cx| {
                app.dispatch(Command::PreviewOn(Some(0x243352)), window, cx);
                app.dispatch(Command::BackdropMenu, window, cx);
            })?;
        }
        if name == "lift" {
            handle.update(&mut cx, |app, w, cx| {
                app.dispatch(Command::Mask, w, cx);
                app.dispatch(Command::TransferMask(Tool::Overlay), w, cx);
            })?;
            cx.run_until_parked();
            handle.update(&mut cx, |app, _, cx| {
                app.set_number(Param::OverlayWidth, 160, cx);
                app.set_number(Param::StampX, 156, cx);
                app.set_number(Param::StampY, 185, cx);
            })?;
            cx.advance_clock(Duration::from_millis(90));
            cx.run_until_parked();
        }
        if name == "mask" {
            handle.update(&mut cx, |app, window, cx| {
                app.dispatch(Command::Mask, window, cx)
            })?;
            cx.advance_clock(Duration::from_millis(160));
            cx.run_until_parked();
            handle.update(&mut cx, |app, _, _| {
                assert!(
                    app.mask
                        && app
                            .preview
                            .as_ref()
                            .is_some_and(|p| p.revision == app.revision)
                )
            })?;
        }
        if name == "defocus" {
            handle.update(&mut cx, |app, window, cx| {
                app.dispatch(Command::Defocus, window, cx);
                app.set_number(Param::BgBlur, 18, cx);
                app.set_number(Param::BgDesaturate, 58, cx);
                app.set_number(Param::BgEv, -4, cx);
            })?;
            cx.advance_clock(Duration::from_millis(200));
            cx.run_until_parked();
        }
        if name == "spotlight" {
            use ui::read::ReadCommand as R;
            handle.update(&mut cx, |app, window, cx| {
                for a in [R::Toggle(4), R::Spotlight] {
                    app.dispatch(Command::Read(a), window, cx);
                }
            })?;
            cx.advance_clock(Duration::from_millis(100));
            cx.run_until_parked();
        }
        if name == "lineedit" {
            handle.update(&mut cx, |app, _, cx| {
                app.reading_action(ui::read::ReadCommand::EditLine(0), cx)
            })?;
        }
        if name.starts_with("table") {
            handle.update(&mut cx, |app, _, cx| {
                app.reading_action(ui::read::ReadCommand::Table(true), cx);
                if name == "tableedit" {
                    app.reading_action(ui::read::ReadCommand::Cell(1, 2), cx);
                }
            })?;
        }
        if name == "private" {
            use pico::ocr::Find;
            use ui::read::ReadCommand as R;
            handle.update(&mut cx, |app, window, cx| {
                for a in [R::Search, R::Add(Find::At), R::Add(Find::Digits)] {
                    app.dispatch(Command::Read(a), window, cx);
                }
            })?;
            cx.run_until_parked();
        }
        if name == "recipe" {
            handle.update(&mut cx, |app, _, _| {
                let mut recipe = pico::batch::Recipe::default();
                recipe.plan.max_side = Some(1280);
                recipe.plan.export.format = Format::WebP;
                recipe.steps.push(
                    pico::batch::Adjustment::capture(&Edit::Sharpen(20), (100, 100)).unwrap(),
                );
                app.batch.as_mut().unwrap().load(
                    "商品主图 · 详情页批量处理方案.json".into(),
                    recipe,
                    &mut app.entry,
                );
            })?;
        }
        if name == "fontlist" {
            handle.update(&mut cx, |app, w, cx| app.dispatch(Command::Fonts, w, cx))?;
            cx.run_until_parked();
        }
        if name == "revise" {
            handle.update(&mut cx, |app, w, cx| {
                app.dispatch(Command::ReopenMarks, w, cx)
            })?;
        }
        if name == "similar" {
            handle.update(&mut cx, |app, _, cx| {
                use ui::batch::{BatchCommand as B, Duplicates as D};
                app.batch_command(B::Duplicates(D::Similar), cx)
            })?;
            cx.run_until_parked();
        }
        if name == "duplicates" {
            handle.update(&mut cx, |app, _, cx| {
                use ui::batch::{BatchCommand as B, Duplicates as D};
                app.batch_command(B::Duplicates(D::Scan), cx)
            })?;
            cx.run_until_parked();
        }
        if name == "watermark" {
            handle.update(&mut cx, |app, _, cx| {
                use ui::batch::{BatchCommand as B, Number as N, Watermark as W};
                app.batch_command(B::Watermark(W::Edit), cx);
                app.batch_command(B::Watermark(W::Fields), cx);
                app.entry.load("样图 {序号} · {原名}");
                app.batch.as_mut().unwrap().name_changed(&app.entry.text);
                app.set_number(Param::Batch(N::StampOpacity), 90, cx);
                app.set_number(Param::Batch(N::StampMargin), 14, cx);
                app.batch_command(B::Watermark(W::Color([255; 3])), cx);
            })?;
            cx.run_until_parked();
        }
        if name == "rename" {
            handle.update(&mut cx, |app, _, cx| {
                app.batch_command(ui::batch::BatchCommand::Rename, cx)
            })?;
            cx.run_until_parked();
        }
        if name.starts_with("motion") {
            handle.update(&mut cx, |app, _, cx| {
                use ui::batch::{BatchCommand as B, Mode, motion::Action};
                app.batch_command(B::Mode(Mode::Motion), cx);
                app.batch_command(B::Motion(Action::Play(pico::animation::Play::Bounce)), cx);
                if name == "motion" {
                    app.batch_command(B::Page(1), cx);
                    app.batch
                        .as_mut()
                        .unwrap()
                        .set_number(ui::batch::Number::FrameDelay, 1200);
                }
                if name == "motiongif" {
                    app.batch_command(
                        B::Motion(Action::Format(pico::animation::Format::TransparentGif)),
                        cx,
                    );
                    app.batch_command(B::Page(1), cx);
                }
                if name == "motiontiny" {
                    app.batch_command(B::Motion(Action::Format(pico::animation::Format::WebP)), cx);
                    app.batch_command(B::Page(1), cx);
                }
            })?;
            cx.run_until_parked();
        }
        if matches!(name, "index" | "rows" | "rounded") {
            use ui::batch::BatchCommand as B;
            for cmd in [
                B::Mode(ui::batch::Mode::Join),
                B::Layout(if name == "rows" {
                    pico::collage::Layout::Justified
                } else {
                    pico::collage::Layout::Grid
                }),
                B::Columns(2),
                B::Legend(pico::collage::Legend::Both),
                B::Edge(Some(if name == "rows" { 1080 } else { 320 })),
                B::Gap(16),
                B::Margin,
            ] {
                handle.update(&mut cx, |app, _, cx| app.batch_command(cmd, cx))?;
                cx.run_until_parked();
            }
        }
        if name == "rounded" {
            use ui::batch::BatchCommand as B;
            for cmd in [
                B::Legend(pico::collage::Legend::Number),
                B::Round(12),
                B::Fill(true),
                B::Canvas(Some([236, 227, 212])),
            ] {
                handle.update(&mut cx, |app, _, cx| app.batch_command(cmd, cx))?;
            }
        }
        if matches!(name, "seam" | "across") {
            use ui::batch::BatchCommand as B;
            for cmd in [
                B::Mode(ui::batch::Mode::Join),
                B::Stitch(true),
                B::Across(name == "across"),
                B::Detect,
                B::Inspect(true),
            ] {
                handle.update(&mut cx, |app, _, cx| app.batch_command(cmd, cx))?;
                cx.run_until_parked();
            }
        }
        if matches!(name, "steps" | "proof") {
            handle.update(&mut cx, |app, _, cx| {
                use ui::batch::BatchCommand as B;
                app.batch_command(B::Step(0), cx);
                if name == "proof" {
                    app.batch_command(B::Proof(0), cx)
                }
            })?;
            cx.run_until_parked();
            if name == "proof" {
                handle.update(&mut cx, |app, _, cx| {
                    app.batch_command(ui::batch::BatchCommand::View(ui::batch::View::Pair), cx)
                })?;
            }
        }
        cx.update_window(*handle, |_, window, cx| window.draw(cx).clear(cx))?;
        if matches!(name, "formats" | "editmenu") {
            cx.update_window(*handle, |_, w, cx| {
                click(
                    w,
                    cx,
                    if name == "editmenu" {
                        point(px(width - 119.), px(25.))
                    } else {
                        point(px(width - 136.), px(119.))
                    },
                    Modifiers::default(),
                )
            })?;
            cx.run_until_parked();
            handle.update(&mut cx, |app, _, _| assert!(app.popup.is_some()))?;
            cx.update_window(*handle, |_, w, cx| w.draw(cx).clear(cx))?;
        }
        if name == "tolerance" {
            handle.update(&mut cx, |app, _, cx| {
                let image = app.layout.get().image;
                let at = image.origin + point(image.size.width * 0.36, image.size.height * 0.36);
                app.drag = Some(Drag::Tolerance(Param::Tolerance, at, 20));
                cx.notify();
            })?;
        }
        if name.starts_with("popup") {
            handle.update(&mut cx, |app, w, cx| {
                let image = app.layout.get().image;
                let position = if name == "popup" {
                    image.origin + point(image.size.width * 0.36, image.size.height * 0.35)
                } else {
                    image.bottom_right() - point(px(8.), px(8.))
                };
                app.show_popup(
                    &MouseDownEvent {
                        position,
                        button: MouseButton::Right,
                        click_count: 1,
                        modifiers: Modifiers::default(),
                        first_mouse: false,
                    },
                    w,
                    cx,
                );
            })?;
            cx.run_until_parked();
            cx.update_window(*handle, |_, w, cx| w.draw(cx).clear(cx))?;
        }
        if matches!(name, "sample" | "contrast") {
            handle.update(&mut cx, |app, w, cx| {
                for c in [
                    [237, 87, 53, 255],
                    [22, 39, 63, 255],
                    [104, 138, 171, 230],
                    [255; 4],
                ] {
                    app.remember(c, cx)
                }
                app.dispatch(Command::Inspect, w, cx);
                app.sample_radius = 2;
                if name == "contrast" {
                    app.contrast.active = true;
                    app.contrast.values = [[237, 87, 53, 255], [255; 4]];
                }
            })?;
            cx.update_window(*handle, |_, w, cx| {
                w.dispatch_event(
                    MouseMoveEvent {
                        position: point(px(380.), px(340.)),
                        pressed_button: None,
                        modifiers: Modifiers::default(),
                    }
                    .to_platform_input(),
                    cx,
                );
            })?;
            cx.run_until_parked();
            cx.update_window(*handle, |_, window, cx| window.draw(cx).clear(cx))?;
        }
        if matches!(name, "sharp" | "watermark") {
            cx.run_until_parked();
            cx.advance_clock(Duration::from_millis(120));
            cx.run_until_parked();
            cx.update_window(*handle, |_, window, cx| window.draw(cx).clear(cx))?;
        }
        if name == "welcomehelp" {
            handle.update(&mut cx, |app, w, cx| app.dispatch(Command::Guide, w, cx))?;
            cx.run_until_parked();
        }
        if name == "notice" {
            handle.update(&mut cx, |app, _, cx| {
                app.message(tr!("请输入 3 或 6 位十六进制颜色"), true, cx)
            })?;
        }
        let image = cx.capture_screenshot(*handle)?;
        let suffix = match (english, dark) {
            (true, true) => "-en-dark",
            (true, false) => "-en",
            (false, true) => "-dark",
            _ => "",
        };
        let contrast = if increased { "-hc" } else { "" };
        image.save(format!("target/fixtures/{name}{suffix}{contrast}.png"))?;
        cx.update_window(*handle, |_, window, cx| {
            window.remove_window();
            if name == "pins" {
                ui::search::pins::clear_fixture(cx);
            }
        })?;
        cx.run_until_parked();
    }
    Ok(())
}
