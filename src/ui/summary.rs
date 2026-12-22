use super::*;
const SUMMARY_MAX_WIDTH: f32 = 700.;

impl Calc {
    pub(super) fn summary(&self, compact: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let order = self.order(cx);
        let panel = col()
            .id("summary")
            .overflow_y_scrollbar()
            .flex_1()
            .min_w_0()
            .h_full()
            .px_4()
            .pb_4()
            .gap_0();
        let content = col()
            .w_full()
            .when(!compact, |d| d.max_w(px(SUMMARY_MAX_WIDTH)).mx_auto())
            .gap_0();
        let report = match order.calculate() {
            Ok(r) => r,
            Err(err) => {
                return panel.child(content.child(Self::incomplete_order(&order, err)));
            }
        };
        panel.child(
            content
                .child(self.total_block(section(), &order, &report, false, cx))
                .child(self.cost_details(&order, &report, cx))
                .child(Self::quote_table(&order, &report, cx)),
        )
    }

    fn incomplete_order(order: &Order, err: String) -> Div {
        let mut preview = section()
            .child(heading(if order.by_length {
                "Пороги по длине контура"
            } else {
                "Пороги по времени фрез"
            }))
            .child(label("Ступени до заполнения одного листа"))
            .child(
                cells(&[
                    if order.by_length {
                        "От, м"
                    } else {
                        "От, мин"
                    },
                    "Коэф.",
                    "Лист",
                    if order.by_length {
                        "Рез, м"
                    } else {
                        "Мин"
                    },
                    "За шт.",
                    "Партия",
                ])
                .text_color(rgb(MUTED)),
            );
        let mut tiers = order.tiers[usize::from(order.by_length)].clone();
        tiers.sort_by_key(|r| crate::model::number(&r.name, "Порог").unwrap_or_default());
        for tier in tiers {
            preview = preview.child(
                cells(&[&tier.name, &format!("×{}", tier.value), "—", "—", "—", "—"])
                    .text_color(rgb(MUTED)),
            );
        }
        col()
            .gap_0()
            .flex_none()
            .child(
                section()
                    .child(heading("Расчёт партии"))
                    .child(div().text_size(px(26.)).text_color(rgb(MUTED)).child("— ₽"))
                    .child(div().text_color(rgb(0xf1bd7b)).child(err)),
            )
            .child(
                div()
                    .id("preview-table-scroll")
                    .w_full()
                    .overflow_x_scrollbar()
                    .h_auto()
                    .flex_none()
                    .pb_2()
                    .child(preview.min_w(px(380.))),
            )
            .child(
                section()
                    .child(heading("Как заполнить заказ"))
                    .child(label("1. Укажите тираж и размеры куска на всю партию."))
                    .child(label(if order.by_length {
                        "2. Укажите длину контура и параметры резки."
                    } else {
                        "2. Для каждой фрезы укажите время из Aspire в минутах."
                    }))
                    .child(label(
                        "Для материала заказчика отметьте соответствующий флажок.",
                    )),
            )
    }

    fn cost_details(&self, order: &Order, report: &Report, cx: &mut Context<Self>) -> Div {
        let q = report.current();
        use rust_decimal::prelude::ToPrimitive;
        let mut segments = Vec::new();
        let bar = div()
            .flex()
            .w_full()
            .h(px(9.))
            .rounded_sm()
            .overflow_hidden();
        let mut rows = Vec::new();
        let mut part = |color, title: String, amount: D| {
            let share = amount.checked_div(q.cost).unwrap_or_default();
            if share > D::ZERO {
                segments.push(
                    div()
                        .h_full()
                        .w(relative(share.to_f32().unwrap_or_default()))
                        .bg(rgb(color)),
                );
            }
            row()
                .gap(px(4.))
                .child(
                    div()
                        .size(px(8.))
                        .flex_none()
                        .rounded_full()
                        .bg(rgb(if amount.is_zero() { LINE } else { color })),
                )
                .child(metric(&title, money(amount)).flex_1().min_w_0())
                .child(
                    row()
                        .gap(px(4.))
                        .flex_none()
                        .text_color(rgb(MUTED))
                        .child(div().size(px(3.)).rounded_full().bg(rgb(MUTED)))
                        .child(label(format!("{:.1}%", share * D::from(100)))),
                )
        };
        if order.customer_material {
            rows.push(metric(
                "Материал заказчика",
                format!("({})", money(report.material)),
            ));
        } else {
            rows.push(part(
                BLUE,
                format!("Материал · {:.1}% листа", q.percent),
                report.material,
            ));
        }
        if let Some(c) = &report.cut {
            rows.push(part(
                MINT,
                format!(
                    "Рез {} мм · {} м × {} ₽/м",
                    c.depth.normalize(),
                    c.length.normalize(),
                    c.rate.normalize()
                ),
                c.cost,
            ));
        } else {
            rows.push(part(
                MINT,
                format!("Станок · {} мин", q.minutes.round_dp(2).normalize()),
                report.machine,
            ));
            rows.push(
                div().child(
                    part(
                        0xf4bd74,
                        format!("{} Износ фрез", if self.wear_open { "⌄" } else { "›" }),
                        report.wear,
                    )
                    .id("wear-toggle")
                    .cursor_pointer()
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.wear_open = !s.wear_open;
                        cx.notify();
                    })),
                ),
            );
            for (i, tool) in report.tools.iter().enumerate().filter(|_| self.wear_open) {
                let fields = &order.tools[i];
                rows.push(
                    col()
                        .pl_4()
                        .gap_0()
                        .child(metric(
                            &format!("{}. {}", i + 1, fields["name"]),
                            money(tool.cost),
                        ))
                        .child(label(format!(
                            "{} мин · {}% ресурса · цена фрезы {} ₽",
                            tool.minutes.normalize(),
                            tool.percent.round_dp(2).normalize(),
                            fields["price"]
                        ))),
                );
            }
            if order.tool_changes() > 0 {
                rows.push(part(
                    0xb59af6,
                    format!(
                        "Смена фрезы · {} × {} ₽",
                        order.tool_changes(),
                        order.fields["tool_change"]
                    ),
                    report.change_cost,
                ));
            }
        }
        rows.push(part(
            0xf08992,
            "Подготовка и постобработка".into(),
            report.prep + report.finish,
        ));
        section()
            .child(heading("Себестоимость"))
            .child(bar.children(segments))
            .children(rows)
            .child(metric("Всего затрат", money(q.cost)))
            .when(q.minimum, |d| {
                d.child(label(format!(
                    "Применён минимум за работу · {} ₽",
                    order.fields["min"]
                )))
            })
            .child(metric(
                &format!("Налог · {}%", report.tax.normalize()),
                money(q.total * (report.tax / D::from(100))),
            ))
            .child(metric(
                &format!(
                    "{} · {}% от выручки",
                    if order.by_length {
                        "Расчётная прибыль"
                    } else {
                        "Чистая прибыль"
                    },
                    if q.total.is_zero() {
                        D::ZERO
                    } else {
                        (q.profit * D::from(100) / q.total).round_dp(2)
                    }
                    .normalize()
                ),
                money(q.profit),
            ))
    }

    fn quote_table(order: &Order, report: &Report, cx: &mut Context<Self>) -> impl IntoElement {
        let q = report.current();
        let mut table = section()
            .child(
                row()
                    .justify_between()
                    .child(heading("Цены по тиражам"))
                    .child(
                        Button::new("copy-tiers")
                            .ghost()
                            .small()
                            .h(px(26.))
                            .icon(
                                gpui_component::Icon::new(IconName::Copy)
                                    .relative()
                                    .top(px(1.)),
                            )
                            .label("Копировать")
                            .on_click({
                                let text = report
                                    .quotes
                                    .iter()
                                    .map(|t| {
                                        format!(
                                            "{} шт. × {} = {}",
                                            t.qty,
                                            money(t.unit),
                                            money(t.total)
                                        )
                                    })
                                    .collect::<Vec<_>>()
                                    .join("\n");
                                cx.listener(move |s, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                                    s.show_notice("Цены скопированы", cx)
                                })
                            }),
                    ),
            )
            .child(
                cells(&[
                    "Шт.",
                    "Коэф.",
                    "Лист",
                    if order.by_length {
                        "Рез, м"
                    } else {
                        "Мин"
                    },
                    "За шт.",
                    "Партия",
                ])
                .text_color(rgb(MUTED)),
            );
        for t in &report.quotes {
            table = table.child(
                cells(&[
                    &t.qty.to_string(),
                    &format!("×{}", t.mult),
                    &format!("{:.1}%", t.percent),
                    &report
                        .cut
                        .as_ref()
                        .map_or_else(
                            || t.minutes.round_dp(1),
                            |c| (c.length * D::from(t.qty) / D::from(report.qty)).round_dp(3),
                        )
                        .normalize()
                        .to_string(),
                    &money(t.unit),
                    &money(t.total),
                ])
                .when(t.qty == q.qty, |d| {
                    d.bg(rgb(0x243750)).text_color(rgb(BLUE))
                }),
            );
        }
        table = table.child(label(format!(
            "До {} шт. по площади листа · коэффициент к наценке",
            report.capacity
        )));
        div()
            .id("quote-table-scroll")
            .w_full()
            .overflow_x_scrollbar()
            .h_auto()
            .flex_none()
            .pb_2()
            .child(table.min_w(px(380.)))
    }
}
