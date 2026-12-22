use super::*;

const RATES: usize = 7;

impl Calc {
    pub(super) fn rate_tables(
        &self,
        available: Pixels,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        // Пустые таблицы берём из материалов, сохранённые ставки остаются после удаления материала.
        let mut groups = BTreeMap::new();
        for material in &self.tables[0] {
            groups.insert(
                material.name.trim().to_lowercase(),
                (material.name.clone(), true, Vec::new()),
            );
        }
        for name in &self.rate_table_names {
            groups
                .entry(name.trim().to_lowercase())
                .or_insert_with(|| (name.clone(), false, Vec::new()));
        }
        for (index, editor) in self.edit[RATES].iter().enumerate() {
            let name = editor["name"].read(cx).value().trim().to_owned();
            groups
                .entry(name.to_lowercase())
                .or_insert_with(|| (name, false, Vec::new()))
                .2
                .push(index);
        }
        let count = ((f32::from(available) + 14.) / 236.).floor().clamp(1., 5.) as usize;
        let mut columns: Vec<_> = (0..count)
            .map(|_| col().flex_1().min_w_0().gap_4())
            .collect();
        let mut heights = vec![0; count];
        for (id, (name, active, indices)) in groups.into_values().enumerate() {
            let column = heights
                .iter()
                .enumerate()
                .min_by_key(|(_, height)| **height)
                .unwrap()
                .0;
            heights[column] += indices.len().min(6) + 2;
            let table = self.rate_table(id, name, active, indices, cx);
            let previous = std::mem::replace(&mut columns[column], div());
            columns[column] = previous.child(table);
        }
        col()
            .id("depth-rates")
            .overflow_y_scrollbar()
            .flex_1()
            .min_w_0()
            .h_full()
            .p_4()
            .gap_2()
            .child(
                row()
                    .justify_between()
                    .child(heading(GROUPS[RATES].1))
                    .child(
                        Button::new("create-rate-table")
                            .small()
                            .h(px(26.))
                            .icon(
                                gpui_component::Icon::new(IconName::Plus)
                                    .relative()
                                    .top(px(1.)),
                            )
                            .label("Добавить таблицу")
                            .on_click(cx.listener(|s, _, w, cx| {
                                set(&s.rate_table_input, String::new(), w, cx);
                                s.create_rate_error.clear();
                                s.create_rate_dialog = true;
                                s.rate_table_input.read(cx).focus_handle(cx).focus(w, cx);
                                cx.notify();
                            })),
                    ),
            )
            .child(self.catalog_hint(RATES))
            .child(row().items_start().gap_3().flex_none().children(columns))
    }

    fn rate_table(
        &self,
        id: usize,
        name: String,
        active: bool,
        indices: Vec<usize>,
        cx: &mut Context<Self>,
    ) -> Div {
        let key = name.trim().to_lowercase();
        let expanded = self.expanded_rates.contains(&key);
        let add_key = key.clone();
        let delete_name = name.clone();
        let mut table = col()
            .gap_0()
            .flex_none()
            .child(
                row()
                    .justify_between()
                    .mb_1()
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(name.clone()),
                    )
                    .child(
                        row()
                            .gap_0()
                            .child(
                                Button::new(("delete-rate-table", id))
                                    .small()
                                    .ghost()
                                    .size(px(26.))
                                    .icon(IconName::Close)
                                    .tooltip("Удалить таблицу")
                                    .on_click(cx.listener(move |s, _, _, cx| {
                                        s.rate_dialog = Some((delete_name.clone(), active));
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new(("add-rate", id))
                                    .small()
                                    .ghost()
                                    .size(px(26.))
                                    .icon(IconName::Plus)
                                    .tooltip("Добавить ставку")
                                    .on_click(cx.listener(move |s, _, w, cx| {
                                        let editor = catalog_editor(
                                            RATES,
                                            &Preset {
                                                name: name.clone(),
                                                ..Default::default()
                                            },
                                            w,
                                            cx,
                                        );
                                        s.expanded_rates.insert(add_key.clone());
                                        s.edit[RATES].push(editor);
                                        s.autosave(RATES, cx);
                                        cx.notify()
                                    })),
                            ),
                    ),
            )
            .when(!active, |d| d.child(label("Нет связанного материала")));
        let mut grid = col()
            .gap_0()
            .border_1()
            .border_color(palette(LINE))
            .rounded_sm()
            .overflow_hidden()
            .child(
                row()
                    .bg(palette(PANEL))
                    .gap_0()
                    .h(px(28.))
                    .child(label("До, мм").flex_1().pl_2())
                    .child(label("₽/м").flex_1().pl_2())
                    .child(div().w(px(34.))),
            );
        if indices.is_empty() {
            grid = grid.child(label("Нет ставок").p_2());
        }
        let total = indices.len();
        for index in indices.into_iter().take(if expanded { total } else { 5 }) {
            let editor = &self.edit[RATES][index];
            let cell = |key: &str| {
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(&editor[key]).appearance(false))
            };
            grid = grid.child(
                row()
                    .gap_0()
                    .bg(palette(0x15181e))
                    .border_b_1()
                    .border_color(palette(LINE))
                    .child(cell("depth"))
                    .child(cell("value").border_l_1().border_color(palette(LINE)))
                    .child(
                        div()
                            .w(px(34.))
                            .flex()
                            .justify_end()
                            .pr(px(4.))
                            .py(px(4.))
                            .child(
                                Button::new(("remove-rate", index))
                                    .small()
                                    .ghost()
                                    .size(px(20.))
                                    .icon(
                                        gpui_component::Icon::new(IconName::Close)
                                            .relative()
                                            .top(px(1.)),
                                    )
                                    .tooltip("Удалить ставку")
                                    .on_click(cx.listener(move |s, _, _, cx| {
                                        s.edit[RATES].remove(index);
                                        s.autosave(RATES, cx);
                                        cx.notify()
                                    })),
                            ),
                    ),
            );
        }
        table = table.child(grid);
        table.when(total > 5, |d| {
            d.child(
                Button::new(("expand-prices", id))
                    .small()
                    .ghost()
                    .with_variant(gpui_component::button::ButtonVariant::Link)
                    .h(px(26.))
                    .label(if expanded {
                        "Свернуть".to_string()
                    } else {
                        format!("Все ставки ({total})")
                    })
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if !s.expanded_rates.remove(&key) {
                            s.expanded_rates.insert(key.clone());
                        }
                        cx.notify()
                    })),
            )
        })
    }
}
