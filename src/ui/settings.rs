use super::*;
impl Calc {
    pub(super) fn autosave(&mut self, i: usize, cx: &App) {
        let rows: Rows = self.edit[i]
            .iter()
            .map(|r| Preset {
                depth: r["depth"].read(cx).value().trim().to_owned(),
                name: r["name"].read(cx).value().trim().to_owned(),
                value: r["value"].read(cx).value().trim().to_owned(),
            })
            .collect();
        self.errors[i].clear();
        if self.tables[i] == rows {
            return;
        }
        if i == 0 {
            let mut names = self.rate_table_names.clone();
            for material in &self.tables[0] {
                if !names
                    .iter()
                    .any(|name| name.trim().eq_ignore_ascii_case(material.name.trim()))
                {
                    names.push(material.name.clone());
                }
            }
            if let Err(e) = storage::save_rate_table_names(&storage::directory(), &names) {
                self.errors[i] = format!("Не удалось сохранить таблицы ставок · {e}");
                return;
            }
            self.rate_table_names = names;
        }
        match storage::save_catalog(&storage::directory(), i, rows.clone()) {
            Ok(()) => {
                if i == 7 {
                    self.cut_prices = rows.clone()
                } else if i >= 5 {
                    self.tiers[i - 5] = rows.clone()
                }
                self.tables[i] = rows;
            }
            Err(e) => self.errors[i] = format!("Изменения не сохранены · {e}"),
        }
    }

    pub(super) fn settings(
        &self,
        compact: bool,
        width: Pixels,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let i = self.group;
        let mut groups = GROUPS.to_vec();
        groups.push(("", "Настройки расчёта", ""));
        let mut nav = col().gap_0p5().w(px(194.)).h_full().p_2().bg(rgb(PANEL));
        for (idx, (_, title, _)) in groups.iter().enumerate() {
            nav = nav.child(
                row()
                    .id(("group", idx))
                    .cursor_pointer()
                    .px_2()
                    .h(px(27.))
                    .rounded_sm()
                    .hover(|d| d.bg(rgb(0x303238)))
                    .when(idx == i, |d| d.bg(rgb(0x34363b)))
                    .child(*title)
                    .when(
                        !self
                            .errors
                            .get(idx)
                            .unwrap_or(&self.defaults_error)
                            .is_empty(),
                        |el| el.child(div().text_color(rgb(0xf1bd7b)).child("•")),
                    )
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.group = idx;

                        s.notice.clear();
                        cx.notify()
                    })),
            );
        }
        let max_width = if i == GROUPS.len() {
            px(582.)
        } else {
            px(1000.)
        };
        let body = if i == GROUPS.len() {
            col()
                .id("global-settings")
                .overflow_y_scrollbar()
                .flex_1()
                .h_full()
                .p_4()
                .gap_4()
                .child(heading("Глобальные настройки расчёта"))
                .child(self.parameters(true))
                .child(
                    row().child(
                        Button::new("save-defaults")
                            .primary()
                            .label("Сохранить")
                            .on_click(cx.listener(|s, _, w, cx| {
                                let fields = values(&s.draft, cx);
                                let result = storage::save_defaults(&storage::directory(), &fields);
                                match result {
                                    Ok(()) => {
                                        s.saved_inputs = editors(fields.clone(), w, cx);
                                        s.defaults = fields;
                                        s.defaults_error.clear();
                                        s.show_notice("Настройки сохранены", cx);
                                    }
                                    Err(e) => {
                                        s.defaults_error = format!("Настройки не сохранены · {e}");
                                        cx.notify();
                                    }
                                }
                            })),
                    ),
                )
                .child(label(self.defaults_error.clone()).text_color(rgb(0xf1bd7b)))
                .into_any_element()
        } else if i == 7 {
            let content_width = width - if compact { px(0.) } else { px(202.) };
            let available = content_width.min(max_width) - px(40.);
            self.rate_tables(available, cx).into_any_element()
        } else {
            self.standard_catalog(i, cx).into_any_element()
        };
        let body = div()
            .flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .justify_center()
            .child(div().flex().size_full().max_w(max_width).child(body));
        if compact {
            let entity = cx.entity().downgrade();
            let selector = Button::new("settings-group")
                .small()
                .h(px(26.))
                .ghost()
                .label(groups[i].1)
                .icon(
                    gpui_component::Icon::new(IconName::ChevronsUpDown)
                        .relative()
                        .top(px(1.)),
                )
                .dropdown_menu(move |mut menu, _, _| {
                    for (idx, (_, title, _)) in groups.iter().enumerate() {
                        let entity = entity.clone();
                        menu = menu.item(PopupMenuItem::new(*title).on_click(move |_, _, cx| {
                            let _ = entity.update(cx, |s, cx| {
                                s.group = idx;
                                cx.notify();
                            });
                        }));
                    }
                    menu
                });
            col()
                .size_full()
                .gap_0()
                .child(
                    div()
                        .p_2()
                        .bg(rgb(PANEL))
                        .child(div().flex().justify_start().child(selector)),
                )
                .child(body)
                .into_any_element()
        } else {
            row().size_full().child(nav).child(body).into_any_element()
        }
    }

    fn standard_catalog(&self, i: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = col()
            .id("settings")
            .overflow_y_scrollbar()
            .flex_1()
            .h_full()
            .p_5()
            .gap_1p5()
            .child(
                row().justify_between().child(heading(GROUPS[i].1)).child(
                    row().child(
                        Button::new("add")
                            .small()
                            .h(px(26.))
                            .icon(
                                gpui_component::Icon::new(IconName::Plus)
                                    .relative()
                                    .top(px(1.)),
                            )
                            .label("Добавить")
                            .on_click(cx.listener(|s, _, w, cx| {
                                s.edit[s.group].push(catalog_editor(
                                    s.group,
                                    &Preset::default(),
                                    w,
                                    cx,
                                ));
                                s.autosave(s.group, cx);
                                cx.notify()
                            })),
                    ),
                ),
            )
            .child(self.catalog_hint(i));
        let mut grid = col()
            .gap_0()
            .flex_none()
            .border_1()
            .border_color(rgb(LINE))
            .rounded_sm()
            .child(
                row()
                    .gap_0()
                    .h(px(28.))
                    .bg(rgb(PANEL))
                    .child(label("№").w(px(38.)).text_center())
                    .child(
                        label(if i >= 5 {
                            if i == 5 {
                                "От, мин"
                            } else {
                                "От, м контура"
                            }
                        } else {
                            "Название"
                        })
                        .flex_1()
                        .pl_2(),
                    )
                    .child(label(GROUPS[i].2).w(px(190.)).pl_2())
                    .child(div().w(px(34.))),
            );
        for (j, r) in self.edit[i].iter().enumerate() {
            let cell = |k: &str| {
                div()
                    .min_w_0()
                    .border_l_1()
                    .border_color(rgb(LINE))
                    .child(Input::new(&r[k]).appearance(false))
            };
            grid = grid.child(
                row()
                    .gap_0()
                    .border_t_1()
                    .border_color(rgb(LINE))
                    .bg(rgb(if j % 2 == 0 { 0x15181e } else { 0x181b21 }))
                    .hover(|d| d.bg(rgb(0x252930)))
                    .child(label((j + 1).to_string()).text_center().w(px(38.)))
                    .child(cell("name").flex_1())
                    .child(cell("value").w(px(190.)))
                    .child(
                        div()
                            .w(px(34.))
                            .flex()
                            .justify_end()
                            .pr(px(4.))
                            .py(px(4.))
                            .child(
                                Button::new(("delete", j))
                                    .small()
                                    .size(px(20.))
                                    .ghost()
                                    .icon(
                                        gpui_component::Icon::new(IconName::Close)
                                            .relative()
                                            .top(px(1.)),
                                    )
                                    .on_click(cx.listener(move |s, _, _, cx| {
                                        s.edit[i].remove(j);
                                        s.autosave(i, cx);
                                        cx.notify()
                                    })),
                            ),
                    ),
            );
        }
        let directory = storage::directory();
        let link = label(directory.display().to_string())
            .id("catalog-directory")
            .self_start()
            .text_color(rgb(BLUE))
            .cursor_pointer()
            .hover(|style| style.underline())
            .on_click(cx.listener(move |s, _, _, cx| {
                if directory.is_dir() {
                    cx.open_with_system(&directory);
                } else {
                    s.notice = "Папка справочников недоступна".into();
                    cx.notify();
                }
            }));
        body = body
            .child(
                div()
                    .id("settings-grid-scroll")
                    .w_full()
                    .overflow_x_scrollbar()
                    .h_auto()
                    .flex_none()
                    .pb_2()
                    .child(grid.min_w(px(420.))),
            )
            .child(link);
        body
    }
    pub(super) fn catalog_hint(&self, i: usize) -> Div {
        if !self.errors[i].is_empty() {
            return label(self.errors[i].clone()).text_color(rgb(0xf1bd7b));
        }
        label(match i {
            0 => {
                "Для каждого материала автоматически создаётся таблица в разделе «Ставки по глубине»."
            }
            7 => "До указанной глубины включительно. Цена за метр контура до наценки и налога.",
            6 => "Скидка зависит от длины контура всей партии. Первый порог — 0.",
            5 => {
                "Минуты всех фрез за партию. Первый порог — 0. Например, 0,8 превращает наценку 30% в 24%."
            }
            _ => "Изменения сохраняются автоматически.",
        })
    }
}
