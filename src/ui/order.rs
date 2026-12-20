use super::*;
impl Calc {
    fn combo(&self, key: &str, title: &str, i: usize, unit: &'static str) -> Div {
        col()
            .gap_0()
            .flex_1()
            .min_w_0()
            .child(label(title.to_string()))
            .child(div().flex_1().min_w_0().child(preset_input(
                key.into(),
                &self.tables[i],
                PresetField::Value(&self.fields[key], unit),
            )))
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
            .on_change(cx.listener(move |s, index: &usize, w, cx| {
                let by_length = *index == 1;
                if by_length && !s.by_length {
                    let name = s.fields["material"].read(cx).value().trim().to_lowercase();
                    if let Some(p) = s.tables[0]
                        .iter()
                        .find(|p| p.name.trim().to_lowercase() == name)
                    {
                        for (key, value) in [("cut_rate", &p.cut_rate), ("depth", &p.depth)] {
                            if s.fields[key].read(cx).value().trim().is_empty() {
                                set(&s.fields[key], value.clone(), w, cx);
                            }
                        }
                    }
                }
                s.by_length = by_length;
                cx.notify()
            }));
        col()
            .w_full()
            .gap(px(7.))
            .child(modes)
            .child(if self.by_length && is_plywood(e["material"].read(cx).value().as_ref()){
col().gap(px(7.))
.child(row().child(named(e,"length","Контур партии, м")).child(named(e,"depth","Проход, мм")).child(named(e,"speed","Средняя, м/мин")))
.child(row().child(self.combo("rate","Станок, ₽/ч",2,"₽/ч")).child(named(e,"tool_price","Фреза, ₽")).child(named(e,"life","Ресурс, ч")))
.child(label("Фанера · Укажите среднюю скорость с учётом замедлений. База цены — большее из тарифа по толщине и затрат на рез."))
}else if self.by_length {
                col()
                    .gap(px(7.))
                    .child(
                        row()
                            .child(named(e, "length", "Длина на партию, м"))
                            .child(named(e, "cut_rate", "₽/м за проход"))
                            .child(named(e, "depth", "Проход, мм")),
                    )
                    .child(label(
                        "Длина контура без повторов. Тариф включает станок и износ фрезы.",
                    ))
            } else {
                col()
                    .gap(px(7.))
                    .child(
                        row()
                            .child(self.combo("rate", "Станок, ₽/ч", 2, "₽/ч"))
                            .child(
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
                    .child(self.tool_table(cx))
            })
    }

    fn material(&self, cx: &mut Context<Self>) -> Div {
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
                    .text_color(rgb(0xf1bd7b)),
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
                    .child(dimensions(e, "sx", "sy", "Размер листа, мм"))
                    .child(dimensions_enabled(
                        e,
                        "x",
                        "y",
                        "Кусок на партию, мм",
                        !self.whole_sheet,
                    )),
            )
            .child(row().child(named(e, "sz", "Толщина, мм")).child(named(
                e,
                "price",
                "Цена листа, ₽",
            )))
    }

    pub(super) fn form(&self, width: Pixels, cx: &mut Context<Self>) -> impl IntoElement {
        let e = &self.fields;
        col()
            .id("form")
            .overflow_y_scrollbar()
            .flex_1()
            .when(width >= px(850.), |d| d.max_w(px(540.)))
            .min_w_0()
            .h_full()
            .px_4()
            .pb_4()
            .gap_0()
            .bg(rgb(PANEL))
            .child(
                section()
                    .child(heading("Заказ"))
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
                                    .text_color(rgb(0xf1bd7b)),
                            )
                        },
                    ),
            )
            .child(div().w_full().border_t_1().border_color(rgb(LINE)))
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
                        self.form_section(item, 0, "Материал и раскрой", self.material(cx))
                    })
                    .item(|item| self.form_section(item, 1, "Резка", self.cutting(width, cx)))
                    .item(|item| {
                        self.form_section(
                            item,
                            2,
                            "Подготовка и постобработка",
                            col().w_full().gap(px(7.)).child(
                                row()
                                    .child(named(e, "prep", "Подготовка, ₽ / заказ"))
                                    .child(named(e, "finish", "Постобработка, ₽ / шт.")),
                            ),
                        )
                    })
                    .item(|item| {
                        self.form_section(
                            item,
                            3,
                            "Условия заказа",
                            col().w_full().gap(px(7.)).child(
                                row()
                                    .child(self.combo("markup", "Наценка, %", 3, "%"))
                                    .child(self.combo("tax", "Налог, %", 4, "%"))
                                    .child(named(e, "min", "Мин. работ, ₽")),
                            ),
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
