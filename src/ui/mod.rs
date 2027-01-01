use crate::model::*;
use crate::pricing::Report;
use crate::storage::{self, Saved};
use gpui::{prelude::*, *};
use gpui_component::scroll::ScrollableElement;
use gpui_component::{
    IconName, Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
    menu::{DropdownMenu, PopupMenuItem},
};
use rust_decimal::Decimal as D;
use std::collections::BTreeMap;
use std::time::Duration;
mod components;
mod hourly;
mod extensions;
use extensions::*;
mod journal;
mod layout;
mod order;
mod rates;
mod settings;
mod summary;
pub(crate) mod theme;
mod tools;
mod total;
mod viewer;
use components::*;
use theme::palette;

pub(crate) const BG: u32 = 0x0d1016;
pub(crate) const PANEL: u32 = 0x202228;
pub(crate) const LINE: u32 = 0x303238;
const MUTED: u32 = 0xa2a6ae;
pub(crate) const BLUE: u32 = 0x67b7ee;
const MINT: u32 = 0x7adabe;
type Editor = BTreeMap<String, Entity<InputState>>;
#[derive(PartialEq, Clone, Copy)]
enum Page {
    Order,
    History,
    Settings,
    Extension(usize),
}
#[derive(Default)]
struct Motion {
    extension: Option<(usize, std::time::Instant)>,
    saved: Option<std::time::Instant>,
    copied: Option<std::time::Instant>,
    chart: std::rc::Rc<std::cell::RefCell<summary::Chart>>,
}
pub(crate) struct Calc {
    page: Page,
    appearance: theme::Appearance,
    machine_row: Option<usize>,
    cost_page: bool,
    cost_folded: u8,
    hidden: Vec<String>,
    codes: Codes,
    viewer: viewer::Viewer,
    motion: Motion,
    details: bool,
    open_sections: Vec<usize>,
    wear_open: bool,
    fields: Editor,
    defaults: Fields,
    saved_inputs: Editor,
    draft: Editor,
    defaults_error: String,
    use_global: bool,
    preferences: bool,
    tools: Vec<Editor>,
    customer_material: bool,
    whole_sheet: bool,
    partial_cut: bool,
    by_length: bool,
    saved_rates: Option<([Rows; 2], Rows)>,
    rate_table_names: Vec<String>,
    rate_table_input: Entity<InputState>,
    rate_dialog: Option<(String, bool)>,
    create_rate_dialog: bool,
    create_rate_error: String,
    expanded_rates: std::collections::BTreeSet<String>,
    tables: Vec<Rows>,
    history: Vec<Saved>,
    history_search: Entity<InputState>,
    group: usize,
    edit: Vec<Vec<Editor>>,
    errors: Vec<String>,
    notice: String,
    delete_order: Option<std::path::PathBuf>,
    notice_id: u64,
    warning: String,
}

fn with_machine(mut fields: Fields, machines: &Rows) -> Fields {
    if !fields.contains_key("machine_name") {
        let rate = number(&fields["rate"], "Ставка").ok();
        let mut matches = machines
            .iter()
            .filter(|r| rate.is_some() && number(&r.value, "Ставка").ok() == rate);
        let name = match (matches.next(), matches.next()) {
            (Some(machine), None) => machine.name.clone(),
            _ => String::new(),
        };
        fields.insert("machine_name".into(), name);
    }
    fields
}

#[core::prelude::v1::test]
fn legacy_machine_selection() {
    let mut machines = vec![Preset {
        name: "Первый".into(),
        value: "900,00".into(),
        ..Default::default()
    }];
    let fields = calculator_defaults();
    assert_eq!(
        with_machine(fields.clone(), &machines)["machine_name"],
        "Первый"
    );
    machines.push(Preset {
        name: "Второй".into(),
        value: "900".into(),
        ..Default::default()
    });
    let mut ambiguous = with_machine(fields, &machines);
    assert!(ambiguous["machine_name"].is_empty());
    ambiguous.insert("machine_name".into(), "Второй".into());
    assert_eq!(with_machine(ambiguous, &machines)["machine_name"], "Второй");
}

impl Calc {
    fn show_notice(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        self.notice_id = self.notice_id.wrapping_add(1);
        let notice_id = self.notice_id;
        self.notice = message.into();
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(5)).await;
            let _ = this.update(cx, |this, cx| {
                if this.notice_id == notice_id {
                    this.notice.clear();
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

impl Calc {
    pub(crate) fn new(w: &mut Window, cx: &mut Context<Self>) -> Self {
        let (tables, history, mut errors) = storage::load(&storage::directory());
        let hidden = storage::hidden_extensions(&storage::directory()).unwrap_or_else(|e| {
            errors.push(format!("Расширения · {e}"));
            vec![]
        });
        let o = Order::blank([tables[5].clone(), tables[6].clone()], tables[7].clone());
        let defaults = storage::load_defaults(&storage::directory()).unwrap_or_else(|e| {
            errors.push(format!("Настройки расчёта · {e}"));
            calculator_defaults()
        });
        let mut defaults = with_machine(defaults, &tables[MACHINES]);
        hourly::resolve_machine(&mut defaults, &tables[MACHINES]);
        let (rate_table_names, rate_names_error) =
            match storage::load_rate_table_names(&storage::directory()) {
                Ok(names) => (names, String::new()),
                Err(e) => (vec![], format!("Не удалось загрузить таблицы ставок · {e}")),
            };
        let rate_table_input = cx.new(|cx| InputState::new(w, cx));
        let history_search =
            cx.new(|cx| InputState::new(w, cx).placeholder("Поиск по названию или материалу"));
        cx.subscribe(&history_search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        let draft = editors(defaults.clone(), w, cx);
        for input in draft.values() {
            cx.subscribe_in(input, w, |this, _, event: &InputEvent, w, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                let fields = values(&this.draft, cx);
                this.defaults_error.clear();
                if fields != this.defaults {
                    match storage::save_defaults(&storage::directory(), &fields) {
                        Ok(()) => {
                            this.saved_inputs = editors(fields.clone(), w, cx);
                            this.defaults = fields;
                        }
                        Err(e) => this.defaults_error = format!("Настройки не сохранены · {e}"),
                    }
                }
                cx.notify();
            })
            .detach();
        }
        Self {
            hidden,
            machine_row: None,
            cost_page: false,
            cost_folded: 0,
            viewer: Default::default(),
            motion: Default::default(),
            codes: Codes::new(w, cx),
            appearance: Default::default(),
            page: if history.is_empty() {
                Page::Order
            } else {
                Page::History
            },
            details: false,
            open_sections: vec![0, 1],
            wear_open: false,
            saved_inputs: editors(defaults.clone(), w, cx),
            draft,
            defaults,
            defaults_error: String::new(),
            use_global: true,
            preferences: false,
            fields: editors(with_machine(o.fields, &tables[MACHINES]), w, cx),
            saved_rates: None,
            rate_table_names,
            rate_table_input,
            rate_dialog: None,
            create_rate_dialog: false,
            create_rate_error: String::new(),
            expanded_rates: Default::default(),
            tools: vec![],
            customer_material: false,
            whole_sheet: false,
            partial_cut: false,
            by_length: false,
            group: 0,
            edit: tables
                .iter()
                .enumerate()
                .map(|(i, rows)| rows.iter().map(|r| catalog_editor(i, r, w, cx)).collect())
                .collect(),
            errors: vec![String::new(); tables.len()],
            tables,
            history,
            history_search,
            notice: String::new(),
            delete_order: None,
            notice_id: 0,
            warning: [errors.join(" · "), rate_names_error]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" · "),
        }
    }

    fn order(&self, cx: &App) -> Order {
        let mut fields = values(&self.fields, cx);
        if self.use_global {
            fields.extend(self.defaults.clone());
        }
        let (tiers, cut_prices) = self
            .saved_rates
            .clone()
            .unwrap_or_else(|| Order::catalog_rates(&self.tables));
        Order {
            use_global: self.use_global,
            fields,
            tools: self.tools.iter().map(|e| values(e, cx)).collect(),
            tiers,
            cut_prices,
            customer_material: self.customer_material,
            whole_sheet: self.whole_sheet,
            partial_cut: self.partial_cut,
            by_length: self.by_length,
        }
    }

    fn open(&mut self, order: Order, w: &mut Window, cx: &mut Context<Self>) {
        self.customer_material = order.customer_material;
        self.whole_sheet = order.whole_sheet;
        self.partial_cut = order.partial_cut;
        self.by_length = order.by_length;
        self.preferences = false;
        self.use_global = order.use_global;
        self.fields = editors(with_machine(order.fields, &self.tables[MACHINES]), w, cx);
        self.tools = order.tools.into_iter().map(|t| editors(t, w, cx)).collect();
        self.saved_rates = (!order.use_global).then_some((order.tiers, order.cut_prices));
        self.page = Page::Order;
        self.details = false;
        self.notice.clear();
        cx.notify()
    }
}
