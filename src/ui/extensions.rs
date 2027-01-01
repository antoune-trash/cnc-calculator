use super::*;
mod codes;
pub(super) use codes::Codes;
pub(super) struct Extension {
    pub id: &'static str,
    pub title: &'static str,
    pub render: fn(&Calc, Pixels, &mut Context<Calc>) -> AnyElement,
}
pub(super) const EXTENSIONS: &[Extension] = &[
    Extension {
        id: "codes",
        title: "G/M-коды и ошибки",
        render: codes::render,
    },
    Extension {
        id: "viewer",
        title: "Просмотрщик 2D/3D",
        render: viewer::render,
    },
];

impl Calc {
    pub(super) fn extension_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity().downgrade();
        gpui_component::popover::Popover::new("extensions-popup")
            .trigger(
                Button::new("extensions")
                    .small()
                    .ghost()
                    .size(px(26.))
                    .p_0()
                    .child(div().text_size(px(19.)).child("⋮"))
                    .tooltip("Расширения"),
            )
            .content(move |_, window, cx| {
                let height = (window.viewport_size().height * 0.65)
                    .min(px(420.))
                    .min(px(34. * EXTENSIONS.len() as f32 + 2.));
                let mut list = col()
                    .id("extensions-list")
                    .w(px(235.))
                    .h(height)
                    .overflow_y_scrollbar()
                    .gap_0()
                    .pr_3();
                for (index, ext) in EXTENSIONS.iter().enumerate() {
                    let entity = entity.clone();
                    let enabled = entity
                        .upgrade()
                        .is_some_and(|s| !s.read(cx).hidden.iter().any(|id| id == ext.id));
                    list = list.child(
                        row()
                            .h(px(34.))
                            .flex_none()
                            .justify_between()
                            .child(ext.title)
                            .child(
                                gpui_component::switch::Switch::new(("switch", index))
                                    .small()
                                    .checked(enabled)
                                    .color(palette(BLUE))
                                    .accessibility_label(ext.title)
                                    .on_click(move |on, _, cx| {
                                        let _ = entity.update(cx, |s, cx| {
                                            let mut hidden = s.hidden.clone();
                                            hidden.retain(|id| id != ext.id);
                                            if !on {
                                                hidden.push(ext.id.into())
                                            }
                                            match storage::save_hidden(
                                                &storage::directory(),
                                                hidden.clone(),
                                            ) {
                                                Ok(()) => {
                                                    s.hidden = hidden;
                                                    s.motion.extension =
                                                        Some((index, std::time::Instant::now()));
                                                    if !on && s.page == Page::Extension(index) {
                                                        s.page = Page::Order;
                                                        s.details = false;
                                                    }
                                                    cx.notify()
                                                }
                                                Err(e) => s.show_notice(
                                                    format!("Не удалось сохранить выбор · {e}"),
                                                    cx,
                                                ),
                                            }
                                        });
                                    }),
                            ),
                    );
                }
                col().gap_1().child(label("Расширения")).child(list)
            })
    }
}
