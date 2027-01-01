use super::*;
impl Calc {
    pub(super) fn tool_table(&self, cx: &mut Context<Self>) -> Div {
        let mut tools = col().gap(px(7.)).child(
            row().child(
                Button::new("add-tool")
                    .small()
                    .h(px(26.))
                    .icon(
                        gpui_component::Icon::new(IconName::Plus)
                            .relative()
                            .top(px(1.)),
                    )
                    .with_variant(gpui_component::button::ButtonVariant::Link)
                    .label("Добавить фрезу")
                    .on_click(cx.listener(|s, _, w, cx| {
                        let tool = s.tables[1].first().cloned().unwrap_or(Preset {
                            name: "".into(),
                            value: "0".into(),
                            ..Default::default()
                        });
                        s.tools.push(editors(
                            Fields::from([
                                ("name".into(), tool.name),
                                ("price".into(), tool.value),
                                ("minutes".into(), "".into()),
                            ]),
                            w,
                            cx,
                        ));
                        s.notice.clear();
                        cx.notify()
                    })),
            ),
        );

        if self.tools.is_empty() {
            tools = tools.child(label("Добавьте инструмент, чтобы учесть его износ."))
        }
        if !self.tools.is_empty() {
            let mut grid = col()
                .gap_0()
                .flex_none()
                .border_1()
                .border_color(palette(LINE))
                .rounded_sm()
                .child(
                    row()
                        .gap_0()
                        .h(px(28.))
                        .bg(palette(PANEL))
                        .child(label("№").w(px(38.)).text_center())
                        .child(label("Инструмент").flex_1().pl_2())
                        .child(label("Мин / партия").w(px(96.)).pl_2())
                        .child(label("Цена, ₽").w(px(80.)).pl_2())
                        .child(div().w(px(34.))),
                );
            for (i, t) in self.tools.iter().enumerate() {
                let cell = |key: &str| {
                    div()
                        .min_w_0()
                        .border_l_1()
                        .border_color(palette(LINE))
                        .child(Input::new(&t[key]).appearance(false))
                };
                grid = grid.child(
                    row()
                        .gap_0()
                        .border_t_1()
                        .border_color(palette(LINE))
                        .bg(palette(if i % 2 == 0 { 0x15181e } else { 0x181b21 }))
                        .hover(|d| d.bg(palette(0x252930)))
                        .child(label((i + 1).to_string()).text_center().w(px(38.)))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .border_l_1()
                                .border_color(palette(LINE))
                                .child(preset_input(
                                    format!("tool-{i}"),
                                    &self.tables[1],
                                    PresetField::Tool(t),
                                )),
                        )
                        .child(cell("minutes").w(px(96.)))
                        .child(cell("price").w(px(80.)))
                        .child(
                            div()
                                .w(px(34.))
                                .flex()
                                .justify_end()
                                .pr(px(4.))
                                .py(px(4.))
                                .child(
                                    Button::new(("remove", i))
                                        .small()
                                        .size(px(20.))
                                        .ghost()
                                        .icon(
                                            gpui_component::Icon::new(IconName::Close)
                                                .relative()
                                                .top(px(1.)),
                                        )
                                        .on_click(cx.listener(move |s, _, _, cx| {
                                            s.tools.remove(i);
                                            s.notice.clear();
                                            cx.notify()
                                        })),
                                ),
                        ),
                );
            }
            tools = tools.child(
                div()
                    .id("tools-grid-scroll")
                    .w_full()
                    .overflow_x_scrollbar()
                    .h_auto()
                    .flex_none()
                    .pb_2()
                    .child(grid.min_w(px(380.))),
            );
        }
        tools
    }
}
