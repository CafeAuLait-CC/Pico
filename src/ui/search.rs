//! Search and keyboard navigation for less frequently used tools. Keep
//! uncommitted captions in their own Entry while the query has focus.
mod direct;
pub(crate) mod fonts;
mod guide;
pub(crate) mod pins;
use super::batch::{BatchCommand as B, Mode};
use super::*;
use Tool as T;
pub(crate) use direct::Direct;

#[derive(Default)]
pub(crate) struct Search {
    parked: entry::Entry,
    pub(crate) guide: bool,
    pub(crate) fonts: Option<fonts::FontSearch>,
    pub scroll: ScrollHandle,
    selected: usize,
}
type Item = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    Command,
    &'static str,
    &'static str,
);
macro_rules! item {
    ($name:literal,$detail:literal,$key:literal,$terms:literal,$cmd:expr $(,)?) => {
        ($name, $detail, $key, $terms, $cmd, en!($name), en!($detail))
    };
}
// Name, visible description, shortcut, additional search terms, destination.
const ITEMS: &[Item] = &[
    item!(
        "换色抠图",
        "替换颜色、抠出主体",
        "1",
        "按色相 按亮度 保护色 排除颜色 透明 背景 白底 去底 选区 魔棒 相连 杂边 修边 贴合轮廓 边缘细调 残色 去白边 粘贴背景图 更换背景图 换背景 替换背景图 fringe wand kou tu 矢量换色 渐变色标 SVG 渐变颜色 背景虚化 背景黑白 背景调整 褪色 景深 defocus replace remove background",
        A::Tool(T::Key),
    ),
    item!(
        "裁剪旋转",
        "裁切与自动裁边",
        "2",
        "人脸 头像 证件照 人像 修剪 翻转 指定像素 定尺寸裁剪 固定输出 crop trim",
        A::Tool(T::Crop),
    ),
    item!(
        "调整尺寸",
        "缩放、头像、照片排版",
        "3",
        "横图转竖屏 虚化留边 大小 分辨率 打印 圆形 一寸 证件照 resize dpi",
        A::Tool(T::Size),
    ),
    item!(
        "色彩调整",
        "曝光、白平衡、明暗",
        "4",
        "亮度 对比度 饱和度 混色 分色 单色 留彩 只保留此色 HSL mixer 色温 阴影 色相 高光 灰度 黑白 反色 tone color",
        A::Tool(T::Tone),
    ),
    item!(
        "局部处理",
        "打码、模糊、修补",
        "5",
        "人脸 条码 二维码 face qr 突出选区 反选 聚光 背景模糊 矩形 隐私 马赛克 遮盖 擦除 blur mosaic redact",
        A::Tool(T::Region),
    ),
    item!(
        "画布背景",
        "边框、圆角、阴影",
        "6",
        "加白边 背景图 渐变 径向 线性 gradient 画布 扩展 frame background",
        A::Tool(T::Frame),
    ),
    item!(
        "滤镜",
        "锐化、降噪、双色调",
        "7",
        "暗角 模糊 马赛克 清晰 filter sharpen vignette",
        A::Tool(T::Filter),
    ),
    item!(
        "标注",
        "箭头、编号、文字",
        "8",
        "截图 引线 说明标注 框选 椭圆 双向 反向 测量 像素距离 标出尺寸 点线 虚线 画笔 荧光笔 直线 放大镜 标题 居中 特写 annotate text lens",
        A::Tool(T::Mark),
    ),
    item!(
        "校正",
        "旋转、拉直、透视、净化文稿",
        "9",
        "扫描 纸张 矫正 纠偏 自动拉直 倾斜 文稿 旋转 任意角度 rotate scan perspective",
        A::Tool(T::Correct),
    ),
    item!(
        "水印",
        "文字、图片、平铺",
        "0",
        "版权 watermark logo",
        A::Tool(T::Stamp),
    ),
    item!(
        "导出设置",
        "压缩、格式转换、描摹",
        "⌘S",
        "保存 转换 矢量 位图 转svg svgz png jpeg jpg webp heic pdf ico icns 图标 tiff bmp dpi data url export",
        A::Tool(T::Export),
    ),
    item!(
        "比较图片差异",
        "参考图、叠加和差异蒙版",
        "",
        "图片对比 前后对比 对比图 并排 分享 分割 变化 比较 差分 原始像素 自动对齐截图 定位差异 对齐参考图 diff compare",
        A::Tool(T::Compare),
    ),
    item!(
        "轮廓描边",
        "抠图贴纸、外圈白边",
        "",
        "轮廓线 边框 sticker outline stroke",
        A::Tool(T::Outline),
    ),
    item!(
        "多色替换",
        "同时换色、互换两色",
        "",
        "透明 位图 配色 palette remap",
        A::Tool(T::Remap),
    ),
    item!(
        "提取线稿",
        "签名、印章、颜色转透明",
        "",
        "透明 抠图 去纸色 去黑底 手绘图 光效 发光字 line art ink color to alpha",
        A::Tool(T::Extract),
    ),
    item!(
        "透明度",
        "蒙版、去黑边与白边",
        "",
        "去边 透明通道 图标集 分离图形 透明间隙 贴纸 分割 opacity mask alpha sprite",
        A::Tool(T::Alpha),
    ),
    item!(
        "局部画笔",
        "涂选打码、擦除、修补",
        "B",
        "遮盖 马赛克 模糊 局部调色 提亮 压暗 魔棒 相连 选区 选区局部处理 复制选区 brush",
        A::Tool(T::Local),
    ),
    item!(
        "切分图片",
        "自由框选、九宫格、长图切片",
        "",
        "分割 拆分 多选区 多区域 裁剪 留白 拆图 图标 贴纸 slice split sprite",
        A::Tool(T::Slices),
    ),
    item!(
        "贴图",
        "叠加另一张图片",
        "",
        "签名 抠图 贴图 合成 图层 四角透视 透视贴图 模型 屏幕 混合模式 滤色 正片叠底 multiply screen logo overlay sticker mockup 复制选区 移动选区 缩放贴图",
        A::Tool(T::Overlay),
    ),
    #[cfg(target_os = "macos")]
    item!(
        "提取文字",
        "文字、二维码与条码",
        "T",
        "截图转表格 表格 excel 文本 扫描 隐私 邮箱 网址 手机号 数字 查找 关键词 选行 ocr 读取条形码 barcode qr",
        A::Tool(T::Read),
    ),
    item!(
        "图片信息",
        "主色、相机和定位信息",
        "⌘I",
        "拍摄 色板 元数据 清理 大小 gps dpi exif meta info",
        A::Info,
    ),
    item!(
        "文字对比度",
        "检查文字和背景色",
        "",
        "WCAG AA AAA contrast 可读性",
        A::Swatches(swatches::Action::Contrast(true)),
    ),
    item!(
        "放大取色",
        "点击复制颜色值",
        "I",
        "吸管 色值 hex color picker",
        A::Inspect,
    ),
    item!(
        "像素网格",
        "放大后查看像素",
        "G",
        "pixel grid",
        A::PixelGrid,
    ),
    item!(
        "切换背景底色",
        "检查透明区域的边缘",
        "",
        "棋盘格 白底 黑底 自定义 预览 背景色",
        A::BackdropMenu,
    ),
    item!("对比", "查看调整前后效果", "", "分屏 compare", A::Split),
    item!(
        "看图模式",
        "隐藏面板查看图片",
        "F",
        "全屏 专注 浏览 viewer",
        A::Viewer,
    ),
    item!(
        "适应宽度",
        "纵向滚动查看长图",
        "⌘2",
        "截图 长图 fit width",
        A::ReadAt(canvas::ViewFit::Width),
    ),
    item!(
        "适应高度",
        "横向滚动查看全景图",
        "⌘3",
        "全景图 fit height",
        A::ReadAt(canvas::ViewFit::Height),
    ),
    item!("实际大小", "缩放至 100%", "⌘1", "zoom", A::Zoom(100)),
    item!("适应窗口", "显示整张图片", "⌘0", "缩放 fit", A::Zoom(0)),
    item!(
        "复制调整",
        "复制可复用的参数",
        "⌥⌘C",
        "复制设置 copy settings",
        A::CopyAdjustment(None),
    ),
    item!(
        "粘贴调整",
        "使用复制的参数",
        "⌥⌘V",
        "粘贴设置 paste settings",
        A::PasteAdjustment,
    ),
    item!(
        "编辑历史",
        "回到任意一步",
        "",
        "撤销 还原 history undo",
        A::Tool(T::History),
    ),
    item!(
        "快速导出副本",
        "使用当前格式，在原目录另存并编号",
        "⌥⌘S",
        "原文件夹 保存 quick save",
        A::QuickSave,
    ),
    item!("制作副本", "复制到新窗口", "⌘D", "duplicate", A::Duplicate),
    item!(
        "批量处理",
        "转换、缩放、重命名",
        "",
        "多图 文件夹 检查重复 查找相似 相似图片 重复文件 去重 批量预览 批量裁剪 批量方案 批量缩放 固定宽高 统一尺寸 统一宽度 统一高度 统一底色 文稿校正 batch resize",
        A::Batch(B::Open),
    ),
    item!(
        "批量自动裁边",
        "逐张识别白边、黑边或纯色留白",
        "",
        "批量裁边 批量去白边 透明边缘 批量裁剪 trim",
        A::Batch(B::Trim(Some(true))),
    ),
    item!(
        "添加文件夹及子目录",
        "批量导出时可保留原文件夹结构",
        "",
        "递归导入 目录树 子文件夹 recursive folders",
        A::Batch(B::Folders),
    ),
    item!(
        "批量清理标签",
        "保留原格式并另存副本",
        "",
        "去除定位 拍摄信息 隐私 GPS EXIF XMP metadata",
        A::Batch(B::Clean(true)),
    ),
    item!(
        "拼接图片",
        "长截图、网格、拼图",
        "",
        "等高分行 去重 合并 截屏 编号 索引 文件名 contact sheet stitch join",
        A::Batch(B::Mode(Mode::Join)),
    ),
    item!(
        "图片合成 PDF",
        "按页编排多张图片",
        "",
        "多页 转pdf book",
        A::Batch(B::Mode(Mode::Book)),
    ),
    item!(
        "制作动图",
        "多张图片合成 GIF、WebP 或 APNG",
        "",
        "动图压缩 帧时长 单帧时长 动画 循环 帧 序列 gif apng webp animation",
        A::Batch(B::Mode(Mode::Motion)),
    ),
    #[cfg(target_os = "macos")]
    item!(
        "可搜索 PDF",
        "识别文字，保留原始画面",
        "",
        "文字层 可复制 PDF 提取文档 ocr searchable 双层",
        A::Quick(T::Export, &A::SearchablePdf),
    ),
    item!(
        "长图转多页 PDF",
        "按 A4 分页，自动寻找留白",
        "",
        "切片转 PDF 截图 拆分 分页 长图打印 自动分页",
        A::Quick(
            T::Slices,
            &A::Slices(ui::slices::SliceCommand::Pages(
                ui::slices::PageAction::Paginate,
            )),
        ),
    ),
    item!(
        "切片转动图",
        "从一张图中选取多个画面",
        "",
        "帧图 精灵图 切图 动画 雪碧图 帧序列 图集 gif apng webp sprite sheet",
        A::Quick(
            T::Slices,
            &A::Slices(ui::slices::SliceCommand::Output(true)),
        ),
    ),
    item!(
        "生成二维码",
        "将文字或网址转为图片",
        "",
        "新建 qr qrcode",
        A::MakeQr,
    ),
    item!("新建画布", "透明底或纯色底", "⇧⌘N", "空白 blank", A::Blank),
    item!(
        "打开图片",
        "单图、动图取帧与拼帧图、PDF",
        "⌘O",
        "gif webp apng 转图片 文件夹 open",
        A::Open,
    ),
    item!(
        "缩小打开副本",
        "长边最多 2048 或 4096 像素",
        "",
        "超大图 JPEG HEIC 全景图 reduced panorama",
        A::OpenReduced,
    ),
    item!(
        "PNG 长图分页",
        "按原分辨率导出多页 PDF",
        "",
        "超长截图 打印 原图",
        A::OpenLongPng,
    ),
    item!(
        "粘贴为贴图",
        "从剪贴板叠加图片",
        "⇧⌘V",
        "paste",
        A::PasteOver,
    ),
    item!(
        "多尺寸导出",
        "图标、长边、倍率",
        "",
        "图像缩放 缩略图 icons @2x 3x",
        A::Tool(T::Variants),
    ),
    item!(
        "向左旋转",
        "逆时针 90°",
        "",
        "左转 rotate",
        A::Transform(Transform::Left),
    ),
    item!(
        "向右旋转",
        "顺时针 90°",
        "",
        "右转 rotate",
        A::Transform(Transform::Right),
    ),
    item!(
        "水平翻转",
        "左右镜像",
        "",
        "flip mirror",
        A::Transform(Transform::FlipH),
    ),
    item!(
        "垂直翻转",
        "上下镜像",
        "",
        "flip mirror",
        A::Transform(Transform::FlipV),
    ),
    item!(
        "魔棒选区",
        "点击选择相连色块",
        "W",
        "魔术棒 wand contiguous",
        A::Quick(T::Key, &A::StrokeTool(StrokeTool::Wand)),
    ),
    item!(
        "自由圈选",
        "画出闭合选区",
        "",
        "套索 lasso",
        A::Quick(T::Key, &A::StrokeTool(StrokeTool::Lasso)),
    ),
    item!(
        "椭圆与矩形选区",
        "拖动框选换色或局部处理范围",
        "",
        "形状 圆形 方形 羽化 oval rectangle",
        A::Quick(T::Key, &A::StrokeTool(StrokeTool::Marquee(true))),
    ),
    item!(
        "多边形选区",
        "逐点点击，按回车闭合",
        "",
        "直边 多边形套索 polygon",
        A::Quick(T::Key, &A::StrokeTool(StrokeTool::Polygon)),
    ),
    item!(
        "底色抠图",
        "自动识别边缘背景",
        "",
        "去底 去白底 去掉纯色背景 自动抠图 透明背景",
        A::Quick(T::Key, &A::AutoBackground),
    ),
    #[cfg(target_os = "macos")]
    item!(
        "主体抠图",
        "在本机识别并保留主体",
        "",
        "人物 人像 去背景 foreground",
        A::Quick(T::Key, &A::Subject),
    ),
    item!(
        "定尺寸裁剪",
        "拖动选区并指定输出像素",
        "",
        "固定输出 缩略图 头像 封面 crop resize",
        A::Quick(T::Crop, &A::CropPixels(512, 512)),
    ),
    item!(
        "裁去透明边缘",
        "按透明度收紧裁剪框",
        "",
        "去透明边 trim alpha",
        A::Quick(T::Crop, &A::AutoTrim(false)),
    ),
    item!(
        "裁去纯色边缘",
        "识别四周的留白",
        "",
        "去白边 去黑边 去留白 trim margins",
        A::Quick(T::Crop, &A::AutoTrim(true)),
    ),
    item!(
        "圆形头像",
        "居中铺满 512 × 512",
        "",
        "圆形裁剪 avatar",
        A::Quick(T::Size, &A::Preset(512, 512, true)),
    ),
    item!(
        "打印尺寸",
        "毫米与照片排版",
        "",
        "一寸 二寸 证件照 dpi 毫米 print",
        A::Quick(T::Size, &A::Print(true)),
    ),
    item!(
        "调色曲线",
        "拖动五个控制点调整明暗和颜色",
        "",
        "提亮 压高光 暗部 柔和 对比度 通道 RGB curves",
        A::Quick(T::Tone, &A::ToneTab(ToneTab::Curve)),
    ),
    item!(
        "分色调节",
        "分别调整八组颜色",
        "",
        "hsl mixer",
        A::Quick(T::Tone, &A::ToneTab(ToneTab::Mixer)),
    ),
    item!(
        "自动白平衡",
        "校正整体偏色",
        "",
        "white balance",
        A::Quick(T::Tone, &A::AutoNeutral),
    ),
    item!(
        "反色",
        "切换负片效果",
        "",
        "反相 invert negative",
        A::Quick(T::Tone, &A::Negative),
    ),
    item!(
        "局部调色",
        "涂选后调整曝光与颜色",
        "",
        "局部提亮 调亮",
        A::Quick(T::Local, &A::Paint(Treatment::Adjust)),
    ),
    item!(
        "修补画笔",
        "涂掉小污点",
        "",
        "修复 去污点 heal repair",
        A::Quick(T::Local, &A::Paint(Treatment::Repair)),
    ),
    item!(
        "取样修补",
        "从原图复制纹理到选区",
        "",
        "仿制图章 克隆 clone stamp",
        A::Quick(T::Local, &A::Paint(Treatment::Sample)),
    ),
    item!(
        "打马赛克",
        "框选需要隐藏的区域",
        "",
        "打码 隐私 mosaic",
        A::Quick(T::Region, &A::Paint(Treatment::Mosaic)),
    ),
    item!(
        "自由旋转",
        "按角度旋转图片",
        "",
        "任意角度 rotate",
        A::Quick(T::Correct, &A::Rotate),
    ),
    item!(
        "自动拉直文字",
        "按文稿文字行矫正倾斜",
        "",
        "文档 纠偏 deskew",
        A::Quick(T::Correct, &A::DetectSkew),
    ),
    item!(
        "参考调色",
        "匹配另一张图片的明暗与色彩",
        "",
        "色调迁移 色彩匹配 模仿 match color grade",
        A::Quick(T::Filter, &A::Effect(Effect::Grade)),
    ),
    item!(
        "限定色板",
        "用指定的几种颜色重绘整张图",
        "",
        "套色 色阶分离 海报 减色 双色 网点 抖动 像素画 palette poster dither",
        A::Quick(T::Filter, &A::Effect(Effect::Poster)),
    ),
    item!(
        "图片降噪",
        "减少颗粒与杂色",
        "",
        "去噪 denoise",
        A::Quick(T::Filter, &A::Effect(Effect::Denoise)),
    ),
    item!(
        "添加文字",
        "文字标注、字幕",
        "",
        "标题 caption text",
        A::Quick(T::Mark, &A::Shape(Shape::Text)),
    ),
    item!(
        "标注放大镜",
        "局部放大细节",
        "",
        "特写 lens",
        A::Quick(T::Mark, &A::Shape(Shape::Lens)),
    ),
    #[cfg(target_os = "macos")]
    item!(
        "读取二维码",
        "识别二维码和条形码",
        "",
        "扫描二维码 识别条码 barcode qr",
        A::Quick(T::Read, &A::Read(ui::read::ReadCommand::Codes(true))),
    ),
    item!(
        "去除矢量底色",
        "只隐藏 SVG 中铺满画布的底色",
        "",
        "去底色 透明背景 矢量去底 SVG 去白底 抠图",
        A::VectorBackground,
    ),
    item!(
        "转为 SVG",
        "矢量描摹与路径导出",
        "",
        "位图转svg 图片转svg currentColor 跟随文字颜色",
        A::Quick(T::Export, &A::Format(Format::Svg)),
    ),
    item!(
        "比较体积",
        "比较原尺寸图片的大小与偏差",
        "",
        "导出 文件大小 压缩 PNG JPG WebP",
        A::Quick(T::Export, &A::CompareSizes),
    ),
    item!(
        "转为 PNG",
        "透明位图导出",
        "",
        "svg转png",
        A::Quick(T::Export, &A::Format(Format::Png)),
    ),
    item!(
        "转为 WebP",
        "网页图片压缩",
        "",
        "webp压缩",
        A::Quick(T::Export, &A::Format(Format::WebP)),
    ),
    item!(
        "深色外观",
        "将界面切换为深灰色",
        "",
        "暗色 夜间 dark",
        A::Theme(theme::Theme::Dark),
    ),
    item!(
        "浅色外观",
        "将界面切换为浅灰色",
        "",
        "亮色 light",
        A::Theme(theme::Theme::Light),
    ),
    item!(
        "外观跟随系统",
        "使用系统明暗设置",
        "",
        "自动外观 theme",
        A::Theme(theme::Theme::System),
    ),
    item!(
        "切换到英文",
        "使用英文界面",
        "",
        "语言 language English",
        A::Language(Language::English)
    ),
    item!(
        "切换到简体中文",
        "使用简体中文界面",
        "",
        "语言 language Chinese",
        A::Language(Language::Chinese)
    ),
    item!(
        "语言跟随系统",
        "中文系统用中文，其他系统用英文",
        "",
        "language automatic",
        A::Language(Language::System)
    ),
];

fn results(text: &str) -> Vec<usize> {
    let text = text.trim().to_lowercase();
    let mut found = vec![];
    for (i, &(zh, detail, key, terms, _, en, description_en)) in ITEMS.iter().enumerate() {
        let (title, info) = if pico::i18n::english() {
            (en, description_en)
        } else {
            (zh, detail)
        };
        let name = title.to_lowercase();
        let full = format!("{zh} {detail} {en} {description_en} {terms} {key}").to_lowercase();
        if text.split_whitespace().all(|q| full.contains(q)) {
            let description = info.to_lowercase();
            let exact_term = terms
                .split_whitespace()
                .any(|alias| alias.eq_ignore_ascii_case(&text));
            let rank = if text.is_empty() || name == text || key.to_lowercase() == text {
                0
            } else if name.starts_with(&text) {
                1
            } else if name.contains(&text) {
                2
            } else if description.starts_with(&text) {
                3
            } else if description.contains(&text) {
                4
            } else if exact_term {
                5
            } else {
                6
            };
            found.push((rank, i))
        }
    }
    found.sort_unstable();
    found.into_iter().map(|(_, i)| i).collect()
}
type Choice = (
    SharedString,
    SharedString,
    &'static str,
    Command,
    Option<usize>,
);
fn options(query: &str, cx: &App) -> Vec<Choice> {
    let choices = direct::choices(query);
    if !choices.is_empty() {
        return choices
            .into_iter()
            .map(|item| {
                (
                    item.title.into(),
                    item.detail.into(),
                    tr!("预览"),
                    A::Direct(item.action),
                    None,
                )
            })
            .collect();
    }
    let order = if query.trim().is_empty() {
        let pins = pins::items(cx);
        pins.iter()
            .copied()
            .chain((0..ITEMS.len()).filter(|i| !pins.contains(i)))
            .collect()
    } else {
        results(query)
    };
    order
        .into_iter()
        .map(|i| {
            let (zh, info, key, _, cmd, en, description_en) = ITEMS[i];
            let (name, detail) = if pico::i18n::english() {
                (en, description_en)
            } else {
                (zh, info)
            };
            (name.into(), detail.into(), key, cmd, Some(i))
        })
        .collect()
}
impl Search {
    pub(crate) fn reset(&mut self) {
        self.selected = 0;
        if let Some(fonts) = &self.fonts {
            fonts.list.scroll_to_item(0, ScrollStrategy::Top);
        }
        self.scroll.set_offset(Point::default());
    }
}
impl Pico {
    pub(crate) fn find_tool(&mut self, guide: bool, cx: &mut Cx) {
        self.drag = None;
        self.finder = Some(Search {
            guide,
            parked: std::mem::take(&mut self.entry),
            ..Default::default()
        });
        self.entry.active = true;
        cx.notify();
    }
    pub(crate) fn close_search(&mut self, cx: &mut Cx) {
        if let Some(search) = self.finder.take() {
            self.entry = search.parked;
            cx.notify();
        }
    }
    fn pin_tool(&mut self, i: usize, cx: &mut Cx) {
        let Some(search) = self.finder.as_mut() else {
            return;
        };
        pins::toggle(i, cx);
        if self.entry.text.trim().is_empty() {
            search.reset();
        } else if let Some(index) = results(&self.entry.text).iter().position(|&v| v == i) {
            search.selected = index;
        }
        cx.notify();
    }
    pub(crate) fn search_key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Cx) -> bool {
        let Some(search) = &mut self.finder else {
            return false;
        };
        let (count, selected) = if search.fonts.is_some() {
            let list = fonts::results(&self.entry.text);
            (
                list.len(),
                list.get(search.selected).copied().map(A::FontPick),
            )
        } else if search.guide {
            (guide::matches(self.tool, &self.entry.text).len(), None)
        } else {
            let list = options(&self.entry.text, cx);
            if key.key == "p" && (key.modifiers.platform || key.modifiers.control) {
                if let Some(i) = list.get(search.selected).and_then(|e| e.4) {
                    self.pin_tool(i, cx);
                }
                cx.stop_propagation();
                return true;
            }
            (list.len(), list.get(search.selected).map(|e| e.3))
        };
        match key.key.as_str() {
            "escape" => self.close_search(cx),
            "k" if key.modifiers.platform || key.modifiers.control => self.close_search(cx),
            "/" if key.modifiers.platform || key.modifiers.control => {
                if search.fonts.is_some() || self.doc.is_none() {
                    self.close_search(cx);
                    return true;
                }
                search.guide = !search.guide;
                search.reset();
            }
            "enter" if search.guide => search.scroll.scroll_to_top_of_item(search.selected),
            "enter" => {
                if let Some(cmd) = selected {
                    self.dispatch(cmd, window, cx);
                }
            }
            "up" | "down" | "tab" => {
                let n = count.max(1);
                let prev = key.key == "up" || key.key == "tab" && key.modifiers.shift;
                search.selected = (search.selected + if prev { n - 1 } else { 1 }) % n;
                if let Some(fonts) = &search.fonts {
                    fonts
                        .list
                        .scroll_to_item(search.selected, ScrollStrategy::Center)
                } else if search.guide {
                    search.scroll.scroll_to_top_of_item(search.selected)
                } else {
                    search.scroll.scroll_to_item(search.selected)
                }
            }
            _ => return false,
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
    pub(super) fn search_panel(&self, search: &Search, cx: &mut Cx) -> Div {
        if let Some(fonts) = &search.fonts {
            return self.font_panel(search, fonts, cx);
        }
        let mut pin_label = tr!("↑ ↓ 选择    Return 预览    Esc 返回");
        let rows = if search.guide {
            guide::rows(self.tool, &self.entry.text, search.selected, cx)
        } else {
            let choices = options(&self.entry.text, cx);
            if let Some(i) = choices.get(search.selected).and_then(|e| e.4) {
                pin_label = if pins::items(cx).contains(&i) {
                    tr!("↑ ↓ 选择    ⌘P 取消置顶    Return 打开")
                } else {
                    tr!("↑ ↓ 选择    ⌘P 置顶    Return 打开")
                };
            } else if choices.is_empty() {
                pin_label = tr!("⌘/ 查看指南    Esc 返回")
            }
            choices
                .into_iter()
                .enumerate()
                .map(|(index, (name, description, key, action, item))| {
                    row()
                        .id(("result", index))
                        .role(Role::Button)
                        .aria_label(name.clone())
                        .aria_description(description.clone())
                        .aria_selected(index == search.selected)
                        .flex_none()
                        .h(px(52.))
                        .px(px(10.))
                        .rounded(px(5.))
                        .cursor_pointer()
                        .when(index == search.selected, |d| d.bg(rgb(theme::selected())))
                        .when(index != search.selected, |d| {
                            d.hover(|s| s.bg(rgb(theme::panel())))
                        })
                        .child(
                            col()
                                .gap(px(2.))
                                .flex_1()
                                .min_w_0()
                                .child(label(name).truncate())
                                .child(hint(description).truncate()),
                        )
                        .child(hint(key).ml(px(4.)).flex_none())
                        .when_some(item, |d, i| {
                            let pinned = pins::items(cx).contains(&i);
                            d.child(
                                row()
                                    .id(("pin", i))
                                    .when(index == search.selected, |d| {
                                        d.debug_selector(|| "pin-tool".to_string())
                                    })
                                    .role(Role::Button)
                                    .aria_label(if pinned {
                                        tr!("取消置顶  ⌘P")
                                    } else {
                                        tr!("置顶  ⌘P")
                                    })
                                    .aria_toggled(if pinned {
                                        Toggled::True
                                    } else {
                                        Toggled::False
                                    })
                                    .when(pinned, |d| d.bg(rgb(theme::selected())))
                                    .flex_none()
                                    .size(px(25.))
                                    .ml(px(3.))
                                    .rounded(px(4.))
                                    .justify_center()
                                    .hover(|d| d.bg(rgb(theme::active())))
                                    .child(glyph(
                                        "pin",
                                        15.,
                                        if pinned {
                                            theme::accent()
                                        } else {
                                            theme::muted()
                                        },
                                    ))
                                    .tooltip(move |_, cx| {
                                        cx.new(|_| {
                                            Tip(if pinned {
                                                tr!("取消置顶  ⌘P")
                                            } else {
                                                tr!("置顶  ⌘P")
                                            }
                                            .into())
                                        })
                                        .into()
                                    })
                                    .on_click(cx.listener(move |app, _, _, cx| {
                                        cx.stop_propagation();
                                        app.pin_tool(i, cx);
                                    })),
                            )
                        })
                        .on_click(
                            cx.listener(move |app, _, window, cx| app.dispatch(action, window, cx)),
                        )
                })
                .collect::<Vec<_>>()
        };
        col()
            .w(px(inspector_width()))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(rgb(theme::line()))
            .child(
                col()
                    .flex_none()
                    .p(px(14.))
                    .gap(px(8.))
                    .child(
                        row()
                            .when(self.doc.is_none(), |d| {
                                d.child(
                                    label(tr!("使用指南"))
                                        .text_size(px(16.))
                                        .font_weight(FontWeight::SEMIBOLD),
                                )
                            })
                            .when(self.doc.is_some(), |d| {
                                d.child(
                                    tabs(
                                        [
                                            (tr!("工具"), A::SearchMode(false), !search.guide),
                                            (tr!("指南"), A::SearchMode(true), search.guide),
                                        ],
                                        cx,
                                    )
                                    .w(px(166.)),
                                )
                            })
                            .child(spacer())
                            .child(
                                control_row("close-search")
                                    .role(Role::Button)
                                    .aria_label(tr!("关闭  Esc"))
                                    .h(px(32.))
                                    .px(px(9.))
                                    .rounded(px(4.))
                                    .cursor_pointer()
                                    .hover(|d| d.bg(rgb(theme::panel())))
                                    .active(|d| d.bg(rgb(theme::active())))
                                    .child(tr!("关闭  Esc"))
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        window.focus(&app.focus, cx);
                                        app.close_search(cx);
                                    })),
                            ),
                    )
                    .child(self.caption_field(cx)),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        col()
                            .id("search-results")
                            .size_full()
                            .px(px(10.))
                            .overflow_y_scroll()
                            .track_scroll(&search.scroll)
                            .when(rows.is_empty(), |d| {
                                let matches = if search.guide {
                                    0
                                } else {
                                    guide::matches(self.tool, &self.entry.text).len()
                                };
                                if matches > 0 {
                                    d.p(px(8.))
                                        .gap(px(12.))
                                        .child(hint(trf!(
                                            "没有同名工具，指南中有 {matches} 条相关内容。"
                                        )))
                                        .child(border_button(
                                            A::SearchMode(true),
                                            tr!("查看指南   ⌘/"),
                                            cx,
                                        ))
                                } else {
                                    d.child(hint(tr!("没有匹配结果，试试其他关键词。")).p(px(8.)))
                                }
                            })
                            .children(rows),
                    )
                    .child(self.scrollbar(cx)),
            )
            .child(line())
            .child(
                hint(if self.doc.is_none() {
                    tr!("↑ ↓ 阅读    Esc 返回")
                } else if search.guide {
                    tr!("↑ ↓ 阅读    ⌘/ 切换工具    Esc 返回")
                } else {
                    pin_label
                })
                .p(px(16.))
                .flex_none(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{A, ITEMS, T, results};
    #[test]
    fn search_prefers_titles_and_leading_terms() {
        for (query, tool) in [
            ("蒙版", T::Alpha),
            ("差异蒙版", T::Compare),
            ("压缩", T::Export),
            ("replace", T::Key),
            ("颜色 抠图", T::Key),
            ("矢量 换色", T::Key),
        ] {
            let list = results(query);
            assert_eq!(
                list.first().map(|&i| ITEMS[i].4),
                Some(A::Tool(tool)),
                "{query}"
            );
        }
    }
}
