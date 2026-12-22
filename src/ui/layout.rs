use super::*;
impl Render for Calc {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = window.viewport_size().width;
        let compact = width < px(850.);
        let header = self.header(width, compact, cx);
        let content = match self.page {
            Page::Order if compact => {
                if self.details {
                    col()
                        .size_full()
                        .gap_0()
                        .child(
                            div().px_4().pt_4().pb_2().flex().justify_start().child(
                                Button::new("back-to-form")
                                    .small()
                                    .h(px(26.))
                                    .icon(
                                        gpui_component::Icon::new(IconName::ArrowLeft)
                                            .relative()
                                            .top(px(1.)),
                                    )
                                    .label("Назад к калькулятору")
                                    .on_click(cx.listener(|s, _, _, cx| {
                                        s.details = false;
                                        cx.notify();
                                    })),
                            ),
                        )
                        .child(div().flex_1().min_h_0().child(self.summary(compact, cx)))
                        .into_any_element()
                } else {
                    col()
                        .size_full()
                        .gap_0()
                        .child(div().flex_1().min_h_0().child(self.form(width, window, cx)))
                        .child(self.compact_total(cx))
                        .into_any_element()
                }
            }
            Page::Order => row()
                .items_start()
                .size_full()
                .gap_0()
                .child(self.form(width, window, cx))
                .child(
                    row()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .justify_center()
                        .child(self.summary(compact, cx)),
                )
                .into_any_element(),
            Page::Settings => self.settings(compact, width, cx).into_any_element(),
            Page::History => self.journal(width, cx).into_any_element(),
        };
        col()
            .size_full()
            .gap_0()
            .bg(rgb(BG))
            .text_color(rgb(0xd8d8d3))
            .font_family("Segoe UI")
            .text_size(px(13.))
            .child(header)
            .when(!self.warning.is_empty(), |el| {
                el.child(
                    div()
                        .px_4()
                        .text_color(rgb(0xf1bd7b))
                        .child(self.warning.clone()),
                )
            })
            .child(div().flex_1().min_h_0().child(content))
            .when(self.delete_order.is_some(), |d| {
                let path = self.delete_order.clone().unwrap();
                let title = self
                    .history
                    .iter()
                    .find(|s| s.path == path)
                    .map(|s| s.order.title())
                    .unwrap_or_default();
                d.child(
                    div()
                        .id("delete-order-dialog")
                        .occlude()
                        .absolute()
                        .inset_0()
                        .bg(rgba(0x000000aa))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            col()
                                .w(px(380.))
                                .p_4()
                                .gap_3()
                                .bg(rgb(PANEL))
                                .border_1()
                                .border_color(rgb(LINE))
                                .rounded_md()
                                .child(heading("Удалить заказ?"))
                                .child(label(format!("Вы точно хотите удалить «{}»?", title)))
                                .child(
                                    row()
                                        .justify_end()
                                        .child(
                                            Button::new("cancel-delete").label("Отмена").on_click(
                                                cx.listener(|s, _, _, cx| {
                                                    s.delete_order = None;
                                                    cx.notify()
                                                }),
                                            ),
                                        )
                                        .child(
                                            Button::new("confirm-delete")
                                                .label("Удалить")
                                                .with_variant(
                                                    gpui_component::button::ButtonVariant::Danger,
                                                )
                                                .on_click(cx.listener(move |s, _, _, cx| {
                                                    match std::fs::remove_file(&path) {
                                                        Ok(()) => {
                                                            s.history
                                                                .retain(|entry| entry.path != path);
                                                            s.show_notice("Заказ удалён", cx);
                                                        }
                                                        Err(e) => s.show_notice(
                                                            format!(
                                                                "Не удалось удалить заказ: {e}"
                                                            ),
                                                            cx,
                                                        ),
                                                    }
                                                    s.delete_order = None;
                                                    cx.notify();
                                                })),
                                        ),
                                ),
                        ),
                )
            })
            .when(self.create_rate_dialog, |d| {
                d.child(div().id("create-rate-dialog").occlude().absolute().inset_0()
                    .bg(rgba(0x000000aa)).flex().items_center().justify_center()
                    .child(col().w(px(380.)).max_w(relative(0.9)).p_4().gap_3()
                        .bg(rgb(PANEL)).border_1().border_color(rgb(LINE)).rounded_md()
                        .child(heading("Добавить таблицу ставок"))
                        .child(col().gap_1().child(label("Название материала"))
                            .child(Input::new(&self.rate_table_input)))
                        .when(!self.create_rate_error.is_empty(), |d| d.child(label(self.create_rate_error.clone()).text_color(rgb(0xf1bd7b))))
                        .child(row().justify_end()
                            .child(Button::new("cancel-create-rate").small().h(px(26.)).label("Отмена").on_click(cx.listener(|s, _, _, cx| {
                                s.create_rate_dialog = false; cx.notify();
                            })))
                            .child(Button::new("confirm-create-rate").small().h(px(26.)).label("Добавить").on_click(cx.listener(|s, _, w, cx| {
                                let name = s.rate_table_input.read(cx).value().trim().to_owned();
                                let exists = s.rate_table_names.iter().chain(s.tables[0].iter().map(|m| &m.name))
                                    .any(|n| n.trim().to_lowercase() == name.to_lowercase())
                                    || s.edit[7].iter().any(|r| r["name"].read(cx).value().trim().to_lowercase() == name.to_lowercase());
                                if name.is_empty() || exists {
                                    s.create_rate_error = if name.is_empty() { "Укажите название таблицы" } else { "Таблица с таким названием уже существует" }.into();
                                    cx.notify(); return;
                                }
                                let mut names = s.rate_table_names.clone(); names.push(name);
                                match storage::save_rate_table_names(&storage::directory(), &names) {
                                    Ok(()) => { s.rate_table_names = names; s.create_rate_dialog = false; set(&s.rate_table_input, String::new(), w, cx); }
                                    Err(e) => s.create_rate_error = format!("Не удалось сохранить таблицу · {e}"),
                                }
                                cx.notify();
                            }))))))
            })
            .when(self.rate_dialog.is_some(), |d| {
                let (name, active) = self.rate_dialog.clone().unwrap();
                let target = name.clone();
                d.child(div().id("rate-table-dialog").occlude().absolute().inset_0()
                    .bg(rgba(0x000000aa)).flex().items_center().justify_center()
                    .child(col().w(px(380.)).max_w(relative(0.9)).p_4().gap_3()
                        .bg(rgb(PANEL)).border_1().border_color(rgb(LINE)).rounded_md()
                        .child(heading(if active { "Нельзя удалить таблицу" } else { "Удалить таблицу?" }))
                        .child(label(if active {
                            format!("Таблица «{}» связана с существующим материалом. Сначала удалите материал из справочника.", name)
                        } else { format!("Удалить таблицу «{}» и все её ставки?", name) }))
                        .child(row().justify_end()
                            .child(Button::new("cancel-rate-delete").label(if active { "Понятно" } else { "Отмена" }).on_click(cx.listener(|s, _, _, cx| { s.rate_dialog = None; cx.notify(); })))
                            .when(!active, |d| d.child(Button::new("confirm-rate-delete").label("Удалить")
                                .with_variant(gpui_component::button::ButtonVariant::Danger)
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    let key = target.trim().to_lowercase();
                                    if s.tables[0].iter().any(|m| m.name.trim().to_lowercase() == key) {
                                        s.rate_dialog = Some((target.clone(), true)); cx.notify(); return;
                                    }
                                    let rows: Rows = s.edit[7].iter().map(|r| Preset {
                                        name: r["name"].read(cx).value().trim().to_owned(),
                                        depth: r["depth"].read(cx).value().trim().to_owned(),
                                        value: r["value"].read(cx).value().trim().to_owned(),
                                    }).filter(|r| r.name.trim().to_lowercase() != key).collect();
                                    let names: Vec<_> = s.rate_table_names.iter().filter(|n| n.trim().to_lowercase() != key).cloned().collect();
                                    match storage::save_catalog(&storage::directory(), 7, rows.clone()) {
                                        Ok(()) => {
                                            s.edit[7].retain(|r| r["name"].read(cx).value().trim().to_lowercase() != key);
                                            s.tables[7] = rows.clone(); s.cut_prices = rows;
                                            match storage::save_rate_table_names(&storage::directory(), &names) {
                                                Ok(()) => { s.rate_table_names = names; s.show_notice("Таблица удалена", cx); }
                                                Err(e) => s.show_notice(format!("Ставки удалены, но не удалось удалить название таблицы · {e}"), cx),
                                            }
                                            s.rate_dialog = None;
                                        }
                                        Err(e) => s.show_notice(format!("Не удалось удалить таблицу · {e}"), cx),
                                    }
                                    cx.notify();
                                })))))))
            })
            .when(!self.notice.is_empty(), |d| {
                d.child(
                    div()
                        .absolute()
                        .bottom(px(24.))
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .child(
                            label(self.notice.clone())
                                .px_3()
                                .py_2()
                                .rounded_md()
                                .border_1()
                                .border_color(rgb(LINE))
                                .bg(rgb(0x303238))
                                .text_color(rgb(0xd8d8d3))
                                .with_animation(
                                    "notice-toast",
                                    Animation::new(Duration::from_millis(220))
                                        .with_easing(|t| t * t * (3. - 2. * t)),
                                    |el, t| el.opacity(t).bottom(px((1. - t) * (-8.))),
                                ),
                        ),
                )
            })
    }
}

impl Calc {
    fn header(&self, width: Pixels, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let mut nav = row()
            .when(width < px(520.), |nav| {
                nav.child(img("app/icon.svg").size(px(20.)))
            })
            .when(width >= px(520.), |nav| {
                nav.child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .mr_4()
                        .child("CNC Расчет"),
                )
            });
        if compact {
            let entity = cx.entity().downgrade();
            let current = match self.page {
                Page::Order => "Заказ",
                Page::History => "Журнал",
                Page::Settings => "Справочники",
            };
            nav = nav.child(
                Button::new("navigation")
                    .small()
                    .h(px(26.))
                    .label(current)
                    .icon(gpui_component::Icon::new(IconName::ChevronsUpDown))
                    .dropdown_menu(move |mut menu, _, _| {
                        for (page, title) in [
                            (Page::Order, "Заказ"),
                            (Page::History, "Журнал"),
                            (Page::Settings, "Справочники"),
                        ] {
                            let entity = entity.clone();
                            menu =
                                menu.item(PopupMenuItem::new(title).on_click(move |_, _, cx| {
                                    let _ = entity.update(cx, |s, cx| {
                                        s.page = page;
                                        s.details = false;
                                        s.notice.clear();
                                        cx.notify();
                                    });
                                }));
                        }
                        menu
                    }),
            );
        } else {
            for (id, page, title, icon) in [
                ("order", Page::Order, "Заказ", IconName::FileText),
                ("log", Page::History, "Журнал", IconName::FolderOpen),
                ("config", Page::Settings, "Справочники", IconName::Settings),
            ] {
                nav = nav.child(
                    Button::new(id)
                        .small()
                        .h(px(26.))
                        .label(title)
                        .when(page == Page::History, |b| {
                            b.child(
                                div()
                                    .text_color(rgb(BLUE))
                                    .child(self.history.len().to_string()),
                            )
                        })
                        .icon(gpui_component::Icon::new(icon).relative().top(px(1.)))
                        .when(self.page != page, |b| b.ghost().outline())
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.page = page;
                            s.notice.clear();
                            cx.notify()
                        })),
                );
            }
        }
        let icon_only = width < px(520.);
        let new_order = Button::new("new")
            .small()
            .ghost()
            .icon(
                gpui_component::Icon::new(IconName::Plus)
                    .when(!icon_only, |icon| icon.relative().top(px(1.))),
            )
            .when(icon_only, |b| b.size(px(26.)).p_0())
            .when(!icon_only, |b| b.h(px(26.)).label("Новый заказ"))
            .tooltip("Новый заказ")
            .on_click(cx.listener(|s, _, w, cx| {
                s.open(
                    Order::blank(
                        [s.tables[5].clone(), s.tables[6].clone()],
                        s.tables[7].clone(),
                    ),
                    w,
                    cx,
                )
            }));
        #[cfg(target_os = "windows")]
        let header = gpui_component::TitleBar::new()
            .bg(rgb(0x303236))
            .when(icon_only, |bar| bar.pl(px(7.)))
            .child(
                nav.pl_0()
                    .when(icon_only, |nav| nav.gap(px(7.)))
                    .when(!icon_only, |nav| nav.pt_0p5().gap_1())
                    .occlude(),
            )
            .child(
                div()
                    .mr_3()
                    .when(!icon_only, |d| d.pt_0p5())
                    .occlude()
                    .child(new_order),
            );
        #[cfg(not(target_os = "windows"))]
        let header = row()
            .h(px(34.))
            .px_2()
            .bg(rgb(0x303236))
            .justify_between()
            .child(nav)
            .child(new_order);
        header.into_any_element()
    }
}
