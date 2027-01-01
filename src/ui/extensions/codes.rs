use super::*;
#[derive(Clone, Copy, PartialEq)]
enum Controller {
    Grbl,
    Linux,
    RichAuto,
    Mach3,
}
use Controller::*;
const CONTROLLERS: [(Controller, &str); 4] = [
    (Grbl, "Grbl 1.1"),
    (Linux, "LinuxCNC"),
    (RichAuto, "RichAuto A11"),
    (Mach3, "Mach3"),
];
fn entries(controller: Controller) -> Vec<&'static str> {
    let mut rows: Vec<_> = include_str!("codes.txt")
        .lines()
        .filter(|line| {
            let code = line.split('|').next().unwrap();
            match controller {
                Grbl => true,
                Linux | Mach3 => !code.starts_with("error:"),
                RichAuto => matches!(
                    code,
                    "G00"
                        | "G01"
                        | "G02"
                        | "G03"
                        | "G17"
                        | "G18"
                        | "G19"
                        | "G20"
                        | "G21"
                        | "G54"
                        | "G90"
                        | "G91"
                        | "M03"
                        | "M04"
                        | "M05"
                        | "M08"
                        | "M09"
                        | "M30"
                ),
            }
        })
        .collect();
    if matches!(controller, RichAuto | Mach3) {
        rows.extend(include_str!("mill-common.txt").lines());
        rows.extend(
            if controller == RichAuto {
                include_str!("richauto-a11.txt")
            } else {
                include_str!("mach3.txt")
            }
            .lines(),
        );
        rows.sort_by_key(|line| {
            let code = line.split('|').next().unwrap();
            let (prefix, n) = code.split_at_checked(1).unwrap_or(("Z", ""));
            (
                prefix,
                n.split('.')
                    .next()
                    .unwrap()
                    .parse::<u16>()
                    .unwrap_or_default(),
            )
        });
    }
    rows
}
const FILTERS: [&str; 4] = ["Все", "G-коды", "M-коды", "Ошибки"];
const LINUX: &str = "https://www.linuxcnc.org/docs/stable/html/ru/gcode.html";
const GRBL: &str = "https://github.com/gnea/grbl/wiki/Grbl-v1.1-Commands";
const ERRORS: &str = "https://github.com/gnea/grbl/blob/master/doc/csv/error_codes_en_US.csv";

pub(in crate::ui) struct Codes {
    input: Entity<InputState>,
    controller: usize,
    filter: usize,
    selected: Option<usize>,
}
impl Codes {
    pub(in crate::ui) fn new(w: &mut Window, cx: &mut Context<Calc>) -> Self {
        let input =
            cx.new(|cx| InputState::new(w, cx).placeholder("Код, название команды или ошибки"));
        cx.subscribe(&input, |s, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                s.codes.selected = None;
                cx.notify()
            }
        })
        .detach();
        Self {
            input,
            controller: 0,
            filter: 0,
            selected: None,
        }
    }
}
fn matches_query(code: &str, title: &str, description: &str, query: &str) -> bool {
    let text = format!("{code} {title} {description}")
        .to_lowercase()
        .replace('ё', "е");
    let query = query.to_lowercase().replace('ё', "е");
    if query.bytes().all(|b| b.is_ascii_digit()) && !query.is_empty() {
        return code.strip_prefix("error:") == Some(&query);
    }
    query.split_whitespace().all(|word| {
        let normalized = if word.len() == 2
            && word.starts_with(['g', 'm'])
            && word.as_bytes()[1].is_ascii_digit()
        {
            format!("{}0{}", &word[..1], &word[1..])
        } else {
            word.to_owned()
        };
        text.contains(&normalized)
    })
}

pub(super) fn render(s: &Calc, width: Pixels, cx: &mut Context<Calc>) -> AnyElement {
    let state = &s.codes;
    let controller = CONTROLLERS[state.controller].0;
    let query = state.input.read(cx).value().trim().to_owned();
    let entity = cx.entity().downgrade();
    let selector = Button::new("controller")
        .small()
        .label(CONTROLLERS[state.controller].1)
        .icon(IconName::ChevronsUpDown)
        .dropdown_menu(move |mut menu, _, _| {
            for (i, (_, name)) in CONTROLLERS.iter().enumerate() {
                let entity = entity.clone();
                menu = menu.item(PopupMenuItem::new(*name).on_click(move |_, _, cx| {
                    let _ = entity.update(cx, |s, cx| {
                        s.codes.controller = i;
                        s.codes.selected = None;
                        cx.notify()
                    });
                }));
            }
            menu
        });
    let mut filters = row().gap_1().flex_wrap();
    for (i, name) in FILTERS.iter().enumerate() {
        filters = filters.child(
            Button::new(("code-filter", i))
                .small()
                .label(*name)
                .when(state.filter != i, |b| b.ghost().outline())
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.codes.filter = i;
                    s.codes.selected = None;
                    cx.notify()
                })),
        );
    }
    let mut list = col()
        .id("code-list")
        .size_full()
        .overflow_y_scrollbar()
        .pr(px(14.))
        .gap_0();
    let mut count = 0;
    for (i, line) in entries(controller).into_iter().enumerate() {
        let mut parts = line.split('|');
        let (Some(code), Some(title), Some(desc)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let kind = match code.as_bytes()[0] {
            b'G' => 1,
            b'M' => 2,
            _ => 3,
        };
        if (state.filter != 0 && state.filter != kind) || !matches_query(code, title, desc, &query)
        {
            continue;
        }
        count += 1;
        let open = state.selected == Some(i);
        list = list.child(
            row()
                .id(("code", i))
                .flex_none()
                .px_3()
                .py_2()
                .cursor_pointer()
                .border_b_1()
                .border_color(palette(LINE))
                .bg(palette(if open {
                    PANEL
                } else if count % 2 == 1 {
                    0x15181e
                } else {
                    0x181b21
                }))
                .hover(|d| d.bg(palette(0x252930)))
                .child(div().w(px(66.)).text_color(palette(BLUE)).child(code))
                .child(div().flex_1().child(title))
                .child(label(if open { "−" } else { "+" }))
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.codes.selected = (!open).then_some(i);
                    cx.notify()
                })),
        );
        if open {
            let url = match controller {
                Linux => LINUX,
                Grbl if kind == 3 => ERRORS,
                Grbl => GRBL,
                RichAuto => {
                    "https://www.scribd.com/document/442145600/A1X-Motion-Control-System-A11-A12-A15-A18-Manual-pdf"
                }
                Mach3 => {
                    "https://www.machsupport.com/wp-content/uploads/2013/02/Mach3Mill_1.84.pdf"
                }
            };
            list = list.child(
                col()
                    .flex_none()
                    .p_3()
                    .bg(palette(PANEL))
                    .child(desc)
                    .when_some(parts.next(), |d, example| {
                        d.child(label(format!("Пример · {example}")))
                    })
                    .when_some(parts.next(), |d, note| d.child(label(note)))
                    .child(
                        label("Документация ↗")
                            .id("code-source")
                            .text_color(palette(BLUE))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| cx.open_url(url)),
                    ),
            );
        }
    }
    if count == 0 {
        list = list.child(
            label(if controller == Linux && state.filter == 3 {
                "Ошибки LinuxCNC пока не добавлены"
            } else {
                "Совпадений нет"
            })
            .p_3(),
        )
    }
    let toolbar = col()
        .flex_none()
        .child(
            row()
                .justify_between()
                .flex_wrap()
                .child(heading("G/M-коды и ошибки"))
                .child(
                    row()
                        .when(width > px(490.), |d| d.child(label("Контроллер")))
                        .child(selector),
                ),
        )
        .child(Input::new(&state.input).cleanable(true))
        .when(controller == RichAuto, |d| {
            d.child(label(
                "Серия A1X · Доступность команд зависит от прошивки и комплектации.",
            ))
        })
        .when(controller == Mach3, |d| {
            d.child(label("Mach3Mill · Фрезерный профиль"))
        })
        .child(filters);
    div()
        .flex()
        .size_full()
        .overflow_hidden()
        .justify_center()
        .child(
            col()
                .size_full()
                .max_w(px(900.))
                .p_4()
                .child(toolbar)
                .child(div().flex_1().min_h_0().overflow_hidden().child(list)),
        )
        .into_any_element()
}
#[core::prelude::v1::test]
fn lookup() {
    assert!(matches_query("G01", "Линейное перемещение", "", "ЛИНЕЙН"));
    assert!(matches_query("G01", "", "", "g1"));
    assert!(matches_query("error:22", "Не задана подача", "", "подач"));
    assert!(matches_query("error:22", "", "", "22"));
    assert!(!matches_query("error:22", "", "", "2"));
}
#[core::prelude::v1::test]
fn controller_entries() {
    for (controller, own, other, query) in [
        (RichAuto, "M215", "M98", "assertion"),
        (Mach3, "M98", "M215", "повторов"),
    ] {
        let rows = entries(controller);
        let mut seen = std::collections::BTreeSet::new();
        for line in &rows {
            let p: Vec<_> = line.split('|').collect();
            assert!(p.len() >= 3 && !p[..3].contains(&""));
            assert!(p[0] == "Ошибка" || seen.insert(p[0]), "{}", p[0]);
            assert!(!p[0].starts_with("error:"));
        }
        assert!(seen.contains(own) && !seen.contains(other));
        assert!(rows.iter().any(|line| matches_query("", "", line, query)));
    }
}
