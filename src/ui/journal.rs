use super::*;
impl Calc {
    pub(super) fn journal(&self, width: Pixels, cx: &mut Context<Self>) -> impl IntoElement {
        let compact = width < px(650.);
        let query = self.history_search.read(cx).value().trim().to_lowercase();
        let mut body = col()
            .id("history")
            .size_full()
            .overflow_y_scrollbar()
            .px_4()
            .pb_4()
            .pt_3()
            .gap_1p5()
            .child(
                (if width < px(520.) {
                    col()
                } else {
                    row().justify_between()
                })
                .flex_none()
                .mb_2()
                .child(heading("Сохранённые заказы"))
                .child(
                    div()
                        .w(px(320.))
                        .when(width < px(520.), |d| d.w_full())
                        .max_w_full()
                        .border_b_1()
                        .border_color(palette(LINE))
                        .child(
                            Input::new(&self.history_search)
                                .small()
                                .appearance(false)
                                .prefix(
                                    gpui_component::Icon::new(IconName::Search)
                                        .small()
                                        .text_color(palette(MUTED)),
                                )
                                .cleanable(true),
                        ),
                ),
            );
        if self.history.is_empty() {
            body = body.child(label("Сохраните первый расчёт в разделе «Заказ»."))
        }
        let mut matched = 0;
        for (i, saved) in self.history.iter().enumerate() {
            let o = &saved.order;
            if !query.is_empty()
                && !o.title().to_lowercase().contains(&query)
                && !o.fields["material"].to_lowercase().contains(&query)
            {
                continue;
            }
            matched += 1;
            body = body.child(
                row()
                    .bg(palette(PANEL).opacity(0.5))
                    .rounded_md()
                    .p_3()
                    .flex_none()
                    .when(width >= px(850.), |d| {
                        d.child(
                            label(saved.date.split('.').next().unwrap_or("").to_string())
                                .w(px(155.)),
                        )
                    })
                    .child(div().flex_1().min_w_0().truncate().child(o.title()))
                    .when(!compact, |d| {
                        d.child(
                            label(o.fields["material"].clone())
                                .flex_1()
                                .min_w_0()
                                .truncate(),
                        )
                    })
                    .child(div().w(px(80.)).child(format!("{} шт.", o.fields["qty"])))
                    .child(
                        div()
                            .text_color(palette(MINT))
                            .w(px(if compact { 85. } else { 135. }))
                            .child(format!("{} ₽", saved.total)),
                    )
                    .child(
                        Button::new(("open", i))
                            .small()
                            .h(px(26.))
                            .when(compact, |b| b.w(px(26.)).p_0())
                            .when(!compact, |b| b.label("Открыть"))
                            .tooltip("Открыть")
                            .icon(
                                gpui_component::Icon::new(IconName::ArrowRight)
                                    .relative()
                                    .top(px(1.)),
                            )
                            .on_click(cx.listener(move |s, _, w, cx| {
                                s.open(s.history[i].order.clone(), w, cx)
                            })),
                    )
                    .child(
                        Button::new(("delete-order", i))
                            .small()
                            .h(px(26.))
                            .when(compact, |b| b.w(px(26.)).p_0())
                            .when(!compact, |b| b.label("Удалить"))
                            .tooltip("Удалить")
                            .icon(
                                gpui_component::Icon::new(IconName::Close)
                                    .relative()
                                    .top(px(1.)),
                            )
                            .with_variant(gpui_component::button::ButtonVariant::Secondary)
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.delete_order = Some(s.history[i].path.clone());
                                cx.notify();
                            })),
                    ),
            );
        }
        if matched == 0 && !query.is_empty() {
            body = body.child(label("Ничего не найдено."));
        }
        body
    }
}
