use super::*;
use Placement::*;
impl BatchView {
    pub(super) fn crop_options(&self, r: Rect, (w, h): (u32, u32), cx: &mut Cx) -> Div {
        let mode = self.plan.crop.map(|c| c.mode);
        let desc = match mode {
            None => trf!("样图裁剪框  {} × {} px  ·  暂不使用", r.w, r.h),
            Some(Relative) => trf!("按样图 {w} × {h} 的相对位置与宽高比例裁剪。"),
            Some(Fixed) => trf!("固定在 ({}, {})，保留 {} × {} px。", r.x, r.y, r.w, r.h),
            Some(Insets) => trf!(
                "裁去左 {}、右 {}、上 {}、下 {} px。",
                r.x,
                w - r.x - r.w,
                r.y,
                h - r.y - r.h
            ),
        };
        col()
            .gap(px(9.))
            .child(label(tr!("复用裁剪框")))
            .child(tabs(
                [
                    (tr!("关闭"), None),
                    (tr!("按比例"), Some(Relative)),
                    (tr!("固定框"), Some(Fixed)),
                    (tr!("裁四边"), Some(Insets)),
                ]
                .map(|(title, m)| (title, A::Batch(BatchCommand::Crop(m)), mode == m)),
                cx,
            ))
            .child(hint(desc))
            .when(mode.is_some(), |d| {
                d.child(hint(tr!(
                    "先执行勾选步骤，再按位图裁剪。请逐张预览，尺寸不足的文件会跳过。"
                )))
            })
    }
}
