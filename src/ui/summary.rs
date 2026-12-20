use super::*;
impl Calc {
    pub(super) fn summary(&self, compact: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let order = self.order(cx);
        let panel = col()
            .id("summary")
            .overflow_y_scrollbar()
            .flex_1()
            .when(!compact, |d| d.max_w(px(540.)))
            .min_w_0()
            .h_full()
            .px_4()
            .pb_4()
            .gap_0();
        let report = match order.calculate() {
            Ok(r) => r,
            Err(err) => {
                return panel.child(Self::incomplete_order(&order, err));
            }
        };
        panel
            .child(self.total_block(section(), &order, &report, false, cx))
            .child(Self::cost_details(&order, &report))
            .child(Self::quote_table(&order, &report, cx))
    }

    fn incomplete_order(order: &Order, err: String) -> Div {
        let mut preview = section()
            .child(heading(if order.by_length {
                "Пороги по метрам всех проходов"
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
                    if order.by_length { "Σ м" } else { "Мин" },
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

    fn cost_details(order: &Order, report: &Report) -> Div {
        let q = report.current();
        section()
            .child(heading("Себестоимость"))
            .child(metric(
                &format!("Материал · {:.1}% листа", q.percent),
                if order.customer_material {
                    format!("({})", money(report.material))
                } else {
                    money(report.material)
                },
            ))
            .map(|d| {
                if let Some(c) = &report.cut {
                    if let (Some(rate), Some(minutes)) = (c.tariff, c.estimated_minutes) {
                        return d
                            .child(metric(
                                &format!("Рез и износ · ≈ {} мин", minutes.round_dp(1).normalize()),
                                money(c.cost),
                            ))
                            .child(label(format!(
                                "Тариф {} ₽/м · база до наценки {} {}",
                                rate,
                                money((rate * c.length).max(c.cost)),
                                if rate * c.length > c.cost {
                                    "по тарифу"
                                } else {
                                    "по затратам"
                                }
                            )));
                    }
                    d.child(metric(
                        &format!(
                            "Рез · {} м × {} прох. × {} ₽/м",
                            c.length.normalize(),
                            c.passes.normalize(),
                            order.fields["cut_rate"]
                        ),
                        money(c.cost),
                    ))
                } else {
                    d.child(metric(
                        &format!("Станок · {} мин", q.minutes.round_dp(2).normalize()),
                        money(report.machine),
                    ))
                    .child(metric("Износ фрез", money(report.wear)))
                }
            })
            .child(metric(
                "Подготовка и постобработка",
                money(report.prep + report.finish),
            ))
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
                    "Чистая прибыль · {}% от выручки",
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
                    if order.by_length { "Σ м" } else { "Мин" },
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
                            |c| {
                                (c.length * c.passes * D::from(t.qty) / D::from(report.qty))
                                    .round_dp(3)
                            },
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
