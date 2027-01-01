use super::*;
impl Calc {
    pub(super) fn parameters(&self, global: bool, cx: &App) -> Div {
        let disabled = !global && self.use_global;
        let e = if global {
            &self.draft
        } else if disabled {
            &self.saved_inputs
        } else {
            &self.fields
        };
        let mut panel = col().w_full();
        for (title, keys) in [
            ("Резка", &["rate", "tool_change"][..]),
            (
                "Подготовка и постобработка",
                &["prep_rate", "setup_rate", "finish_rate"][..],
            ),
            ("Расчёт партии", &["markup", "tax", "min"][..]),
        ] {
            let mut group = section()
                .border_t_1()
                .border_color(palette(LINE))
                .child(heading(title));
            for &key in keys {
                let &(_, title, preset) = PARAMS.iter().find(|p| p.0 == key).unwrap();
                let input = if disabled {
                    div().child(Input::new(&e[key]).disabled(true).when(
                        preset.is_some(),
                        |input| {
                            input.suffix(
                                gpui_component::Icon::new(IconName::ChevronsUpDown)
                                    .xsmall()
                                    .text_color(palette(MUTED)),
                            )
                        },
                    ))
                } else if let Some((i, unit)) = preset {
                    div().child(preset_input(
                        key.into(),
                        &self.tables[i],
                        if i == MACHINES {
                            PresetField::Machine(e)
                        } else {
                            PresetField::Value(&e[key], unit)
                        },
                    ))
                } else {
                    field(e, key)
                };
                group = group.child(
                    row()
                        .justify_between()
                        .child(col().flex_1().min_w_0().gap_0().child(label(title)).when(
                            key == "rate",
                            |d| {
                                let name = e["machine_name"].read(cx).value().to_string();
                                d.child(div().text_size(px(12.)).truncate().child(
                                    if name.is_empty() {
                                        "Станок не выбран".to_owned()
                                    } else {
                                        let mode = if e["machine_source"].read(cx).value() == "cost"
                                        {
                                            "по себестоимости"
                                        } else {
                                            "вручную"
                                        };
                                        format!("{name} · {mode}")
                                    },
                                ))
                            },
                        ))
                        .child(div().flex_none().w(px(140.)).child(input)),
                );
            }
            panel = panel.child(group);
        }
        panel
    }

    fn cut_rate_input(&self, order: &Order) -> Div {
        let entries: Vec<_> = self.tables[0]
            .iter()
            .map(|material| {
                let mut probe = order.clone();
                probe
                    .fields
                    .insert("material".into(), material.name.clone());
                probe.fields.insert("meter_price".into(), String::new());
                let rate = probe
                    .cut_parameters()
                    .ok()
                    .map(|(_, rate)| format!("{} ₽/м", rate.normalize()))
                    .unwrap_or_else(|| "Нет ставки".into());
                (material.name.clone(), material.value.clone(), rate)
            })
            .collect();
        let material = self.fields["material"].clone();
        let life = self.fields["life"].clone();
        let manual = self.fields["meter_price"].clone();
        let trigger = Button::new("cut-rate-material")
            .ghost()
            .xsmall()
            .icon(gpui_component::Icon::new(IconName::ChevronsUpDown))
            .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                menu = menu.min_w(px(238.));
                for (name, resource, rate) in &entries {
                    let (name, resource, rate) = (name.clone(), resource.clone(), rate.clone());
                    let (material, life, manual) = (material.clone(), life.clone(), manual.clone());
                    let title = name.clone();
                    menu = menu.item(
                        PopupMenuItem::element(move |_, _| {
                            row()
                                .w_full()
                                .justify_between()
                                .text_size(px(13.))
                                .child(title.clone())
                                .child(label(rate.clone()))
                        })
                        .on_click(move |_, w, cx| {
                            set(&material, name.clone(), w, cx);
                            set(&life, resource.clone(), w, cx);
                            set(&manual, String::new(), w, cx);
                        }),
                    );
                }
                menu
            });
        let automatic = if order.fields["meter_price"].trim().is_empty() {
            order
                .cut_parameters()
                .ok()
                .map(|(_, rate)| rate.normalize().to_string())
        } else {
            None
        };
        let mut input = Input::new(&self.fields["meter_price"]);
        if let Some(rate) = automatic {
            input = input.prefix(label(rate));
        }
        col()
            .gap_0()
            .flex_1()
            .min_w_0()
            .child(label("Цена за метр реза, ₽/м"))
            .child(input.suffix(div().mr(px(-6.)).child(trigger)))
    }

    fn cutting(&self, _width: Pixels, cx: &mut Context<Self>) -> Div {
        let e = &self.fields;
        let modes = gpui_component::radio::RadioGroup::horizontal("calculation-mode")
            .gap_4()
            .selected_index(Some(usize::from(self.by_length)))
            .child(
                gpui_component::radio::Radio::new("time-mode")
                    .label("По времени (3D / сложный рез)"),
            )
            .child(
                gpui_component::radio::Radio::new("length-mode")
                    .label("По погонным метрам (2D раскрой)"),
            )
            .mb_1()
            .on_change(cx.listener(move |s, index: &usize, _, cx| {
                let by_length = *index == 1;
                s.by_length = by_length;
                cx.notify()
            }));
        col()
            .w_full()
            .gap(px(7.))
            .child(modes)
            .child(if self.by_length {
                let order = self.order(cx);
                let preview = order.cut_parameters();
                col()
                    .gap(px(7.))
                    .child(
                        row().child(
                            gpui_component::checkbox::Checkbox::new("through-cut")
                                .label("Сквозной рез")
                                .checked(!self.partial_cut)
                                .on_click(cx.listener(|s, checked: &bool, w, cx| {
                                    s.partial_cut = !*checked;
                                    if s.partial_cut {
                                        let thickness = s.fields["sz"].read(cx).value().to_string();
                                        set(&s.fields["cut_depth"], thickness, w, cx);
                                    }
                                    cx.notify();
                                })),
                        ),
                    )
                    .child(
                        row()
                            .child(named(e, "length", "Общая длина реза, м"))
                            .child(if self.partial_cut {
                                named(e, "cut_depth", "Глубина реза, мм")
                            } else {
                                col()
                                    .gap_0()
                                    .flex_1()
                                    .min_w_0()
                                    .child(label("Глубина реза, мм"))
                                    .child(
                                        div()
                                            .h(px(28.))
                                            .flex()
                                            .items_center()
                                            .px_2()
                                            .rounded_sm()
                                            .bg(palette(0x282b30))
                                            .text_color(palette(MUTED))
                                            .child(order.fields["sz"].clone()),
                                    )
                            })
                            .child(self.cut_rate_input(&order)),
                    )
                    .child(label(match preview {
                        Ok((depth, rate)) => format!(
                            "Глубина {} мм · {} ₽/м до наценки и налога",
                            depth.normalize(),
                            rate.normalize()
                        ),
                        Err(err) => err,
                    }))
            } else {
                col()
                    .gap(px(7.))
                    .child(
                        row().child(
                            col()
                                .gap_0()
                                .flex_1()
                                .min_w_0()
                                .child(label("Ресурс фрезы, ч"))
                                .child(preset_input(
                                    "material-life".into(),
                                    &self.tables[0],
                                    PresetField::ToolLife(e),
                                )),
                        ),
                    )
                    .child(label(format!(
                        "Смен на партию · {}",
                        self.tools.len().saturating_sub(1)
                    )))
                    .child(self.tool_table(cx))
            })
    }

    fn material(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let e = &self.fields;
        col()
            .w_full()
            .gap(px(7.))
            .child(
                row()
                    .gap_4()
                    .child(
                        gpui_component::checkbox::Checkbox::new("customer-material")
                            .label("Материал заказчика")
                            .checked(self.customer_material)
                            .on_click(cx.listener(|s, checked: &bool, _, cx| {
                                s.customer_material = *checked;
                                cx.notify()
                            })),
                    )
                    .child(
                        gpui_component::checkbox::Checkbox::new("whole-sheet")
                            .label("Списать весь лист на заказ")
                            .checked(self.whole_sheet)
                            .on_click(cx.listener(|s, checked: &bool, _, cx| {
                                s.whole_sheet = *checked;
                                cx.notify()
                            })),
                    ),
            )
            .when(self.whole_sheet, |d| {
                d.child(
                    label(if self.customer_material {
                        "Учитывается весь лист, материал предоставлен заказчиком."
                    } else {
                        "В стоимость заказа войдёт весь лист."
                    })
                    .text_color(palette(0xf1bd7b)),
                )
            })
            .child(row().pt_1().items_end().child(
                col().gap_1().flex_1().child(label("Материал")).child(
                    div().flex_1().min_w_0().child(preset_input(
                        "materials".into(),
                        &self.tables[0],
                        PresetField::Material(e),
                    )),
                ),
            ))
            .child(
                row()
                    .child(dimensions(e, "sx", "sy", "Размер листа, мм", window, cx))
                    .child(dimensions_enabled(
                        e,
                        "x",
                        "y",
                        "Размер листа на партию, мм",
                        !self.whole_sheet,
                        window,
                        cx,
                    )),
            )
            .child(row().child(named(e, "sz", "Толщина, мм")).child(named(
                e,
                "price",
                "Цена листа, ₽",
            )))
    }

    pub(super) fn form(
        &self,
        width: Pixels,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let e = &self.fields;
        let panel = col()
            .id(if self.preferences {
                "order-settings"
            } else {
                "form"
            })
            .overflow_y_scrollbar()
            .flex_1()
            .when(width >= px(850.), |d| d.max_w(px(700.)))
            .min_w_0()
            .h_full()
            .px_4()
            .pb_4()
            .gap_0()
            .bg(palette(PANEL))
            .child(
                row()
                    .py_2()
                    .justify_between()
                    .child(heading(if self.preferences {
                        "Настройки заказа"
                    } else {
                        "Заказ"
                    }))
                    .child(
                        div()
                            .relative()
                            .child(
                                Button::new("order-options")
                                    .link()
                                    .small()
                                    .icon(
                                        gpui_component::Icon::new(if self.preferences {
                                            IconName::ArrowLeft
                                        } else {
                                            IconName::Settings
                                        })
                                        .relative()
                                        .top(px(1.)),
                                    )
                                    .label(if self.preferences {
                                        "К расчёту"
                                    } else {
                                        "Настройки"
                                    })
                                    .on_click(cx.listener(|s, _, _, cx| {
                                        s.preferences = !s.preferences;
                                        cx.notify();
                                    })),
                            )
                            .when(!self.preferences && !self.use_global, |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .top_0()
                                        .right(px(-5.))
                                        .size(px(8.))
                                        .rounded_full()
                                        .bg(palette(0xff922b)),
                                )
                            }),
                    ),
            );
        if self.preferences {
            return panel.child(
                section()
                    .child(
                        gpui_component::checkbox::Checkbox::new("use-global")
                            .label("Использовать глобальные настройки")
                            .checked(self.use_global)
                            .on_click(cx.listener(|s, checked: &bool, w, cx| {
                                if !checked {
                                    for (k, v) in &s.defaults {
                                        s.fields[k].update(cx, |input, cx| {
                                            input.set_value(v.clone(), w, cx)
                                        });
                                    }
                                }
                                if *checked {
                                    s.saved_rates = None;
                                }
                                s.use_global = *checked;
                                cx.notify();
                            })),
                    )
                    .child(self.parameters(false, cx)),
            );
        }
        panel
            .child(
                section()
                    .child(
                        row()
                            .child(named(e, "title", "Название детали или проекта"))
                            .child(div().w(px(115.)).child(named(e, "qty", "Тираж, шт."))),
                    )
                    .when(
                        {
                            let title = e["title"].read(cx).value().trim().to_owned();
                            !title.is_empty()
                                && self.history.iter().any(|s| {
                                    s.order.fields.get("title").is_some_and(|t| {
                                        t.trim().to_lowercase() == title.to_lowercase()
                                    })
                                })
                        },
                        |d| {
                            d.child(
                                label("Заказ с таким названием будет перезаписан при сохранении")
                                    .text_color(palette(0xf1bd7b)),
                            )
                        },
                    ),
            )
            .child(div().w_full().border_t_1().border_color(palette(LINE)))
            .child(
                gpui_component::accordion::Accordion::new("order-sections")
                    .multiple(true)
                    .bordered(false)
                    .h_auto()
                    .flex_none()
                    .on_toggle_click(cx.listener(|s, indices: &[usize], _, cx| {
                        s.open_sections = indices.to_vec();
                        cx.notify();
                    }))
                    .item(|item| {
                        self.form_section(item, 0, "Материал и раскрой", self.material(window, cx))
                    })
                    .item(|item| self.form_section(item, 1, "Резка", self.cutting(width, cx)))
                    .item(|item| {
                        self.form_section(
                            item,
                            2,
                            "Подготовка и постобработка",
                            col()
                                .w_full()
                                .gap(px(7.))
                                .child(
                                    row()
                                        .child(named(
                                            e,
                                            "prep_minutes",
                                            "Подготовка УП, мин / заказ",
                                        ))
                                        .child(named(
                                            e,
                                            "setup_minutes",
                                            "Наладка станка, мин / заказ",
                                        )),
                                )
                                .child(named(e, "finish_minutes", "Постобработка, мин / шт.")),
                        )
                    }),
            )
    }

    fn form_section(
        &self,
        item: gpui_component::accordion::AccordionItem,
        index: usize,
        title: &'static str,
        content: Div,
    ) -> gpui_component::accordion::AccordionItem {
        item.open(self.open_sections.contains(&index))
            .title(heading(title))
            .title_style(StyleRefinement::default().px_0().py(px(10.)))
            .content_style(StyleRefinement::default().px_0().pb(px(10.)))
            .child(content)
    }
}
