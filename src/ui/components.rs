use super::*;
pub(super) fn draw_path(
    win: &mut Window,
    c: Point<Pixels>,
    scale: f32,
    points: &[(f32, f32)],
    color: u32,
    stroke: f32,
) {
    let mut p = if stroke == 0. {
        PathBuilder::fill()
    } else {
        PathBuilder::stroke(px(stroke))
    };
    for (i, &(x, y)) in points.iter().enumerate() {
        let at = point(c.x + px(x * scale), c.y + px(y * scale));
        if i == 0 { p.move_to(at) } else { p.line_to(at) }
    }
    if stroke == 0. {
        p.close()
    }
    if let Ok(p) = p.build() {
        win.paint_path(p, palette(color))
    }
}
pub(super) fn row() -> Div {
    div().flex().flex_row().items_center().gap_2()
}

pub(super) fn col() -> Div {
    div().flex().flex_col().gap_2()
}

pub(super) fn label(text: impl Into<SharedString>) -> Div {
    div()
        .text_color(palette(MUTED))
        .text_size(px(12.))
        .child(text.into())
}

pub(super) fn heading(text: &'static str) -> Div {
    div()
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(14.))
        .child(text)
}

pub(super) fn money(n: D) -> String {
    let s = n.round_dp(2).normalize().to_string();
    let (whole, frac) = s.split_once('.').unwrap_or((&s, ""));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push(' ')
        }
        out.push(c)
    }
    if !frac.is_empty() {
        out.push(',');
        out.push_str(frac)
    }
    format!("{out} ₽")
}

pub(super) fn dimensions(
    e: &Editor,
    x: &str,
    y: &str,
    title: &'static str,
    window: &Window,
    cx: &App,
) -> Div {
    dimensions_enabled(e, x, y, title, true, window, cx)
}

pub(super) fn dimensions_enabled(
    e: &Editor,
    x: &str,
    y: &str,
    title: &'static str,
    enabled: bool,
    window: &Window,
    cx: &App,
) -> Div {
    let focused = enabled
        && [x, y]
            .iter()
            .any(|key| e[*key].read(cx).focus_handle(cx).is_focused(window));
    let side = |key: &str| {
        div()
            .flex_1()
            .min_w_0()
            .child(Input::new(&e[key]).appearance(false).disabled(!enabled))
    };
    col().gap_0().flex_1().min_w_0().child(label(title)).child(
        row()
            .gap_0()
            .bg(palette(0x2a2d34))
            .border_1()
            .border_color(palette(if focused { BLUE } else { 0x40434b }))
            .rounded_sm()
            .child(side(x))
            .child("×")
            .child(side(y)),
    )
}

pub(super) fn field(e: &Editor, k: &str) -> Div {
    div().flex_1().min_w_0().child(Input::new(&e[k]))
}

pub(super) fn named(e: &Editor, k: &str, title: &str) -> Div {
    col()
        .flex_1()
        .min_w_0()
        .gap_0()
        .child(label(title.to_owned()))
        .child(field(e, k))
}

pub(super) fn values(e: &Editor, cx: &App) -> Fields {
    e.iter()
        .map(|(k, v)| (k.clone(), v.read(cx).value().to_string()))
        .collect()
}

pub(super) fn editors(mut fields: Fields, w: &mut Window, cx: &mut Context<Calc>) -> Editor {
    if fields.contains_key("machine_name") {
        fields.entry("machine_source".to_owned()).or_default();
    }
    let inputs = field_editors(fields, None, w, cx);
    if let Some(name) = inputs.get("machine_name").cloned() {
        let source = inputs["machine_source"].clone();
        cx.subscribe_in(
            &inputs["rate"],
            w,
            move |_, _, event: &InputEvent, w, cx| {
                if matches!(event, InputEvent::Change) {
                    name.update(cx, |v, cx| v.set_value(String::new(), w, cx));
                    source.update(cx, |v, cx| v.set_value(String::new(), w, cx));
                }
            },
        )
        .detach();
    }
    inputs
}

fn field_editors(
    fields: Fields,
    catalog: Option<usize>,
    w: &mut Window,
    cx: &mut Context<Calc>,
) -> Editor {
    fields
        .into_iter()
        .map(|(key, value)| {
            let input = cx.new(|cx| {
                InputState::new(w, cx)
                    .placeholder(match key.as_str() {
                        "x" | "sx" => "Длина, мм",
                        "y" | "sy" => "Ширина, мм",
                        _ => "",
                    })
                    .default_value(value)
            });
            cx.subscribe_in(&input, w, move |this, _, ev: &InputEvent, w, cx| {
                if matches!(ev, InputEvent::Focus | InputEvent::Blur) {
                    cx.notify();
                }
                if matches!(ev, InputEvent::Change) {
                    this.notice_id = this.notice_id.wrapping_add(1);
                    this.notice.clear();
                    if let Some(i) = catalog {
                        let previous = (i == MACHINES).then(|| this.tables[i].clone());
                        this.autosave(i, cx);
                        if let Some(old) = previous
                            && this.errors[i].is_empty()
                        {
                            this.refresh_machine(&old, w, cx);
                        }
                    }
                    cx.notify()
                }
            })
            .detach();
            (key, input)
        })
        .collect()
}

pub(super) fn catalog_editor(
    group: usize,
    r: &Preset,
    w: &mut Window,
    cx: &mut Context<Calc>,
) -> Editor {
    let mut fields = Fields::from([
        ("name".into(), r.name.clone()),
        ("value".into(), r.value.clone()),
        ("depth".into(), r.depth.clone()),
    ]);
    if group == MACHINES {
        for &(key, _) in MACHINE_FIELDS.iter().chain(COST_FIELDS) {
            fields.insert(key.into(), r.machine.get(key).cloned().unwrap_or_default());
        }
    }
    field_editors(fields, Some(group), w, cx)
}

pub(super) fn set(e: &Entity<InputState>, s: String, w: &mut Window, cx: &mut App) {
    e.update(cx, |v, cx| {
        v.set_value(s, w, cx);
        cx.emit(InputEvent::Change);
    });
}
pub(super) enum PresetField<'a> {
    Value(&'a Entity<InputState>, &'static str),
    Machine(&'a Editor),
    Tool(&'a Editor),
    Material(&'a Editor),
    ToolLife(&'a Editor),
}

pub(super) fn preset_input(id: String, rows: &Rows, field: PresetField<'_>) -> impl IntoElement {
    use PresetField::*;
    let (name, value, unit) = match field {
        Machine(e) => (Some(&e["machine_name"]), &e["rate"], "₽/ч"),
        Value(input, unit) => (None, input, unit),
        Tool(tool) => (Some(&tool["name"]), &tool["price"], "₽"),
        Material(e) | ToolLife(e) => (Some(&e["material"]), &e["life"], "ч"),
    };
    // Выбор материала и ресурса связан с одной записью справочника.
    let extra = match field {
        Material(e) | ToolLife(e) => Some(e["meter_price"].clone()),
        _ => None,
    };
    let source = match field {
        Machine(e) => Some(e["machine_source"].clone()),
        _ => None,
    };
    let show_value = !matches!(field, Material(_));
    let input = Input::new(match field {
        Material(e) => &e["material"],
        Tool(tool) => &tool["name"],
        _ => value,
    })
    .appearance(!matches!(field, Tool(_)));
    let rows = rows.clone();
    let name = name.cloned();
    let value = value.clone();
    let trigger = Button::new(SharedString::from(id))
        .ghost()
        .xsmall()
        .icon(gpui_component::Icon::new(IconName::ChevronsUpDown))
        .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
            menu = menu.min_w(px(238.));
            for r in &rows {
                let extra = extra.clone();
                let target = value.clone();
                let title = name.clone();
                let mut r = r.clone();
                let selection = source.clone().map(|input| {
                    let (rate, mode) = r.rate_and_source();
                    r.value = rate;
                    (input, mode)
                });
                let item = r.clone();
                menu = menu.item(
                    PopupMenuItem::element(move |_, _| {
                        row()
                            .w_full()
                            .justify_between()
                            .text_size(px(13.))
                            .child(item.name.clone())
                            .when(show_value, |d| {
                                d.child(label(format!("{} {}", item.value, unit)))
                            })
                    })
                    .on_click(move |_, w, cx| {
                        if let Some((source, mode)) = &selection {
                            source.update(cx, |input, cx| input.set_value(*mode, w, cx));
                            // Notify once via the name field, after both values have changed.
                            target.update(cx, |input, cx| input.set_value(r.value.clone(), w, cx));
                        } else {
                            set(&target, r.value.clone(), w, cx);
                        }
                        if let Some(manual) = &extra {
                            set(manual, String::new(), w, cx);
                        }
                        if let Some(t) = &title {
                            set(t, r.name.clone(), w, cx)
                        }
                    }),
                );
            }
            menu
        });
    input.suffix(div().mr(px(-6.)).child(trigger))
}

pub(super) fn metric(k: &str, v: String) -> Div {
    row()
        .child(label(k.to_string()).min_w_0())
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .mx(px(6.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_color(palette(0x343b46))
                .child("· ".repeat(200)),
        )
        .child(div().flex_shrink_0().child(v))
}

pub(super) fn section() -> Div {
    col().gap(px(7.)).py(px(10.)).flex_none()
}

pub(super) fn cells(data: &[&str; 6]) -> Div {
    let mut line = row().gap_1().px_2().py_1().rounded_sm().text_size(px(12.));
    for (i, val) in data.iter().enumerate() {
        line = line.child(
            div()
                .flex_1()
                .when(i >= 4, |c| c.flex_grow(1.5).min_w(px(84.)).text_right())
                .child(val.to_string()),
        );
    }
    line
}
