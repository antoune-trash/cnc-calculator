use super::*;
use rust_decimal::prelude::ToPrimitive;

pub(super) fn resolve_machine(fields: &mut Fields, machines: &Rows) {
    let key = name_key(&fields["machine_name"]);
    let Some(machine) = machines.iter().find(|r| name_key(&r.name) == key) else {
        return;
    };
    let (rate, source) = machine.rate_and_source();
    fields.insert("rate".into(), rate);
    fields.insert("machine_source".into(), source.into());
}

fn costs(r: &Editor, cx: &App) -> Result<HourCost, String> {
    let fields = COST_FIELDS
        .iter()
        .filter_map(|&(key, _)| {
            let s = r[key].read(cx).value();
            (!s.trim().is_empty()).then(|| (key.to_owned(), s.trim().to_owned()))
        })
        .collect();
    hour_cost(&fields)
}

pub(super) fn active_rate(r: &Editor, cx: &App) -> Option<D> {
    if r["rate_mode"].read(cx).value().is_empty() {
        return None;
    }
    costs(r, cx).ok().map(|c| c.total)
}

const COLORS: [u32; 5] = [0x24baff, 0x43df70, 0xffd028, 0xb06aff, 0xff584e];

fn ring(parts: [D; 5]) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let total = parts.iter().sum::<D>();
            let mut angle = -std::f32::consts::FRAC_PI_2;
            for (part, color) in parts.into_iter().zip(COLORS) {
                if part.is_zero() {
                    continue;
                }
                let arc = (part / total).to_f32().unwrap_or_default() * std::f32::consts::TAU;
                let steps = (arc * 25.).ceil().max(1.) as usize;
                let points: Vec<_> = (0..=steps)
                    .map(|i| {
                        let a = angle + arc * i as f32 / steps as f32;
                        (a.cos() * 48., a.sin() * 48.)
                    })
                    .collect();
                draw_path(window, b.center(), 1., &points, color, 13.);
                angle += arc;
            }
        },
    )
    .size(px(118.))
    .flex_none()
}

fn breakdown(r: &Editor, cx: &App) -> Div {
    let mut panel = col()
        .flex_none()
        .bg(palette(PANEL))
        .rounded_md()
        .p_3()
        .gap_3()
        .child(heading("Себестоимость машино-часа"));
    let cost = match costs(r, cx) {
        Ok(c) => c,
        Err(err) => {
            let manual = r["value"].read(cx).value();
            return panel
                .child(label(err).text_color(palette(0xf1bd7b)))
                .when(number(&manual, "Ставка").is_ok(), |d| {
                    d.child(label(format!("Ручная ставка · {manual} ₽/ч")))
                });
        }
    };
    panel = panel
        .child(row().justify_center().child(ring(cost.parts)))
        .child(
            div()
                .text_center()
                .text_color(palette(BLUE))
                .text_size(px(21.))
                .child(format!("{}/ч", money(cost.total))),
        )
        .child(metric(
            "Работа, ч/мес.",
            cost.hours.round_dp(2).normalize().to_string(),
        ));
    for ((title, part), color) in [
        "Амортизация",
        "Электричество",
        "Обслуживание",
        "Постоянные расходы",
        "Оператор",
    ]
    .into_iter()
    .zip(cost.parts)
    .zip(COLORS)
    {
        panel = panel.child(
            row()
                .child(
                    div()
                        .flex_none()
                        .size(px(8.))
                        .rounded_full()
                        .bg(palette(color)),
                )
                .child(
                    metric(title, format!("{}/ч", money(part)))
                        .flex_1()
                        .min_w_0(),
                ),
        );
    }
    panel.child(label(
        "За час работы станка, без наценки, налога и износа фрез.",
    ))
}

impl Calc {
    pub(super) fn refresh_machine(&mut self, old: &Rows, w: &mut Window, cx: &mut Context<Self>) {
        let machines = &self.tables[MACHINES];
        let resolve = |fields: &mut Fields| {
            let key = name_key(&fields["machine_name"]);
            if old.len() == machines.len()
                && let Some(i) = old.iter().position(|m| name_key(&m.name) == key)
            {
                fields.insert("machine_name".into(), machines[i].name.clone());
            }
            resolve_machine(fields, machines);
        };
        let update = |e: &Editor, next: &Fields, w: &mut Window, cx: &mut App| {
            for key in ["rate", "machine_source", "machine_name"] {
                if let Some(value) = next.get(key)
                    && e[key].read(cx).value().as_ref() != value.as_str()
                {
                    e[key].update(cx, |v, cx| v.set_value(value.clone(), w, cx));
                }
            }
        };
        if !self.use_global && self.saved_rates.is_none() {
            let mut local = values(&self.fields, cx);
            resolve(&mut local);
            update(&self.fields, &local, w, cx);
        }
        let mut next = self.defaults.clone();
        resolve(&mut next);
        if next == self.defaults {
            return;
        }
        for e in [&self.draft, &self.saved_inputs] {
            if e["machine_name"].read(cx).value().as_ref() == self.defaults["machine_name"].as_str()
            {
                update(e, &next, w, cx);
            }
        }
        self.defaults = next;
        if let Err(e) = storage::save_defaults(&storage::directory(), &self.defaults) {
            self.defaults_error = format!("Настройки не сохранены · {e}");
        }
    }

    pub(super) fn hourly_controls(&self, r: &Editor, cx: &mut Context<Self>) -> Div {
        let auto = !r["rate_mode"].read(cx).value().is_empty();
        let rate = active_rate(r, cx);
        let mut buttons = row().flex_wrap().gap_1();
        for (on, title) in [(false, "Вручную"), (true, "По себестоимости")] {
            let mode = r["rate_mode"].clone();
            buttons = buttons.child(
                Button::new(title)
                    .small()
                    .label(title)
                    .when(auto != on, |b| b.ghost())
                    .on_click(move |_, w, cx| {
                        set(&mode, if on { "cost" } else { "" }.into(), w, cx);
                    }),
            );
        }
        let mut panel = col()
            .flex_none()
            .child(heading("Машино-час"))
            .child(buttons);
        if auto {
            let manual = r["value"].read(cx).value();
            let has_manual = number(&manual, "Ставка").is_ok();
            panel = panel.child(
                row()
                    .flex_wrap()
                    .child(if let Some(n) = rate {
                        format!("{}/ч", money(n))
                    } else {
                        if has_manual {
                            format!("{manual} ₽/ч")
                        } else {
                            "—".to_owned()
                        }
                    })
                    .child(label(if rate.is_some() {
                        "Рассчитано автоматически"
                    } else if !has_manual {
                        "Заполните данные для расчёта"
                    } else {
                        "Пока действует ручная ставка"
                    }))
                    .child(
                        Button::new("setup-cost")
                            .link()
                            .small()
                            .icon(IconName::Settings)
                            .label("Настроить")
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.cost_page = true;
                                cx.notify()
                            })),
                    ),
            );
        } else {
            panel = panel.child(named(r, "value", "Ставка, ₽/ч").flex_none().max_w(px(280.)))
        }
        panel
    }

    pub(super) fn hourly_page(&self, r: &Editor, width: Pixels, cx: &mut Context<Self>) -> Div {
        let mut form = col().flex_none().gap_3();
        for (i, (title, keys)) in [
            ("Загрузка станка", &["days", "shift", "load"][..]),
            ("Оборудование", &["purchase", "extras", "years"][..]),
            ("Электроэнергия", &["consumption", "tariff"][..]),
            ("Обслуживание", &["service"][..]),
            (
                "Постоянные расходы, ₽/мес.",
                &["rent", "heat", "light", "software", "other"][..],
            ),
            ("Оператор", &[][..]),
        ]
        .into_iter()
        .enumerate()
        {
            let open = self.cost_folded & (1 << i) == 0;
            form = form.child(
                row()
                    .id(("cost-section", i))
                    .cursor_pointer()
                    .border_t_1()
                    .border_color(palette(LINE))
                    .pt_2()
                    .child(label(if open { "▾" } else { "▸" }))
                    .child(heading(title))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.cost_folded ^= 1 << i;
                        cx.notify()
                    })),
            );
            if !open {
                continue;
            }
            let mut keys = keys;
            if keys.is_empty() {
                let mode = r["operator_mode"].read(cx).value();
                let mut choices = row().flex_wrap().gap_1();
                for (key, title) in [
                    ("", "Не учитывать"),
                    ("share", "По участию"),
                    ("fixed", "Вся зарплата"),
                ] {
                    let target = r["operator_mode"].clone();
                    choices = choices.child(
                        Button::new(title)
                            .small()
                            .label(title)
                            .when(mode.as_ref() != key, |b| b.ghost())
                            .on_click(move |_, w, cx| set(&target, key.into(), w, cx)),
                    );
                }
                form = form.child(choices);
                keys = match mode.as_ref() {
                    "share" => {
                        form = form
                            .child(label("Часовая оплата по графику × доля участия оператора."));
                        &["salary", "involvement"]
                    }
                    "fixed" => {
                        form =
                            form.child(label("Вся месячная оплата делится на часы работы станка."));
                        &["salary"]
                    }
                    _ => &[],
                };
            }
            for pair in keys.chunks(if width < px(420.) { 1 } else { 2 }) {
                form =
                    form.child(row().children(
                        pair.iter().map(|&k| {
                            named(r, k, COST_FIELDS.iter().find(|f| f.0 == k).unwrap().1)
                        }),
                    ));
            }
            if i == 4 {
                form = form.child(label(
                    "Только доля этого станка. Общую сумму можно внести в «Прочие расходы».",
                ))
            }
        }
        let result = breakdown(r, cx);
        let wide = width >= px(740.);
        let scroll = col()
            .id("cost-scroll")
            .overflow_y_scrollbar()
            .h_full()
            .min_w_0()
            .flex_1()
            .pr_5()
            .child(form);
        let content = if wide {
            row().items_start().child(scroll).child(
                col()
                    .id("cost-summary")
                    .overflow_y_scrollbar()
                    .h_full()
                    .w(px(308.))
                    .pr_3()
                    .child(result),
            )
        } else {
            col().child(scroll.child(result.w_full()))
        };
        col()
            .size_full()
            .p_4()
            .child(
                row()
                    .flex_none()
                    .flex_wrap()
                    .justify_between()
                    .child(heading("Себестоимость машино-часа"))
                    .child(
                        Button::new("back-machine")
                            .link()
                            .small()
                            .icon(IconName::ArrowLeft)
                            .label("К настройкам станка")
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.cost_page = false;
                                cx.notify()
                            })),
                    ),
            )
            .child(
                div()
                    .truncate()
                    .flex_none()
                    .text_color(palette(BLUE))
                    .child(if r["name"].read(cx).value().trim().is_empty() {
                        "Новый станок".to_owned()
                    } else {
                        r["name"].read(cx).value().to_string()
                    }),
            )
            .child(self.catalog_hint(MACHINES).flex_none())
            .child(content.flex_1().min_h_0())
    }
}
