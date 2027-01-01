use super::*;
fn feedback(icon: IconName, time: Option<std::time::Instant>) -> gpui_component::Icon {
    let t = time.map_or(0., |start| start.elapsed().as_secs_f32());
    let amount = (t.min(1.3 - t) / 0.18).clamp(0., 1.);
    gpui_component::Icon::new(if amount > 0.5 { IconName::Check } else { icon })
        .relative()
        .top(px(1.))
        .opacity((2. * amount - 1.).abs())
}
impl Calc {
    pub(super) fn compact_total(&self, cx: &mut Context<Self>) -> Div {
        let order = self.order(cx);
        let footer = col()
            .flex_none()
            .gap_1()
            .p_3()
            .bg(palette(BG))
            .border_t_1()
            .border_color(palette(LINE));
        match order.calculate() {
            Ok(report) => self.total_block(footer.gap_0(), &order, &report, true, cx),
            Err(err) => footer
                .child(heading("Расчёт партии"))
                .child(label(err))
                .child(
                    Self::details_button(cx)
                        .with_variant(gpui_component::button::ButtonVariant::Link)
                        .self_start()
                        .mt(px(4.)),
                ),
        }
    }

    fn details_button(cx: &mut Context<Self>) -> Button {
        Button::new("compact-details")
            .small()
            .h(px(26.))
            .label("Подробнее…")
            .on_click(cx.listener(|s, _, _, cx| {
                s.details = true;
                cx.notify();
            }))
    }

    fn save_current(&mut self, cx: &mut Context<Self>) {
        match storage::save_order(&storage::directory(), self.order(cx)) {
            Ok(entry) => {
                self.motion.saved = Some(std::time::Instant::now());
                self.history.retain(|saved| saved.path != entry.path);
                self.history.insert(0, entry);
                self.show_notice("Заказ сохранён в журнале", cx)
            }
            Err(e) => self.show_notice(e, cx),
        }
    }

    pub(super) fn total_block(
        &self,
        container: Div,
        order: &Order,
        report: &Report,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let q = report.current();
        let detail = report
            .cut
            .as_ref()
            .filter(|_| order.partial_cut)
            .map(|c| format!(", глубина реза {} мм", c.depth.normalize()))
            .unwrap_or_default();
        let offer = format!(
            "{} · {} {} мм{detail}. {} шт. × {}. Итого {}{}.",
            order.title(),
            order.fields["material"],
            order.fields["sz"],
            q.qty,
            money(q.unit),
            money(q.total),
            if order.customer_material || report.material.is_zero() {
                " без стоимости материала"
            } else {
                ""
            }
        );
        container
            .child(
                row()
                    .when(compact, |r| r.mt(px(2.)).mb(px(8.)))
                    .justify_between()
                    .child(heading("Итого за партию"))
                    .child(label(if !compact && q.minimum {
                        "Минимум за работу".to_owned()
                    } else {
                        format!("{} шт.", q.qty)
                    })),
            )
            .child(
                row()
                    .when(compact, |r| r.mt(px(2.)).mb(px(8.)))
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(26.))
                            .when(!compact, |d| d.font_weight(FontWeight::SEMIBOLD))
                            .text_color(palette(MINT))
                            .child(money(q.total)),
                    )
                    .child(
                        div()
                            .text_color(palette(BLUE))
                            .child(format!("{} / шт.", money(q.unit))),
                    ),
            )
            .child(
                row()
                    .child(
                        Button::new("save")
                            .small()
                            .h(px(26.))
                            .primary()
                            .when(!compact || self.motion.saved.is_some(), |b| {
                                b.icon(feedback(IconName::Folder, self.motion.saved))
                            })
                            .label(if compact && self.motion.saved.is_some() {
                                "Сохранено"
                            } else {
                                "Сохранить заказ"
                            })
                            .on_click(cx.listener(|s, _, _, cx| s.save_current(cx))),
                    )
                    .child(
                        Button::new("copy")
                            .small()
                            .h(px(26.))
                            .when(!compact || self.motion.copied.is_some(), |b| {
                                b.icon(feedback(IconName::Copy, self.motion.copied))
                            })
                            .label(if compact && self.motion.copied.is_some() {
                                "Готово"
                            } else {
                                "Для клиента"
                            })
                            .on_click(cx.listener(move |s, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(offer.clone()));
                                s.motion.copied = Some(std::time::Instant::now());
                                s.show_notice("Расчёт скопирован", cx)
                            })),
                    )
                    .when(compact, |row| row.child(Self::details_button(cx).ghost())),
            )
    }
}
